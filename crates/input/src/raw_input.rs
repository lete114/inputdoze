//! Input adapter backed by the local `raw-input` crate.
//!
//! raw-input is a global singleton: `Core::start()` owns the platform event
//! loop (blocking for the whole session), `Listen` observes events, `Grab`
//! drops them system-wide. This adapter starts/stops that machinery for a
//! doze and reports startup failures honestly.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use std::time::Instant;

use inputdoze_core::device::{DeviceKind, DeviceStatus};
use inputdoze_core::input_adapter::{InputAdapter, InputAdapterError};
use inputdoze_core::state_machine::DeviceResult;
use raw_input::{Core, CoreError, Event, Grab, Key, Listen, SubscriptionHandle};

/// Callback invoked when ESC has been held long enough to request unlock.
/// App-layer supplies it; input crate stays independent of CPUI/commands.
pub type CommandSink = Arc<dyn Fn() + Send + Sync>;

/// How long ESC must be held to request unlock. The app layer reads this to
/// turn the adapter's elapsed-hold readout into a progress fraction.
pub const ESC_HOLD_DURATION: Duration = Duration::from_secs(3);
/// Bounded window for an *early* Core error. Hook creation is synchronous;
/// a healthy core blocks in its run loop well within this window.
const START_PROBE: Duration = Duration::from_millis(300);
/// How long `stop_core` waits for the core thread to exit before detaching.
/// The normal path is microseconds; the bound only matters when `Core::stop`
/// lands before the thread registered its run loop, where an unbounded join
/// would freeze the UI thread.
const CORE_JOIN_TIMEOUT: Duration = Duration::from_secs(1);

/// Which event categories the current device selection grabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrabFlags {
    pub keyboard: bool,
    pub mouse_move: bool,
    pub mouse_button: bool,
    pub mouse_wheel: bool,
}

/// Map selected devices to raw-input grab categories.
fn grab_flags_for(devices: &[DeviceKind]) -> GrabFlags {
    let mut flags = GrabFlags {
        keyboard: false,
        mouse_move: false,
        mouse_button: false,
        mouse_wheel: false,
    };
    for device in devices {
        match device {
            DeviceKind::Keyboard => flags.keyboard = true,
            DeviceKind::Mouse => {
                flags.mouse_move = true;
                flags.mouse_button = true;
                flags.mouse_wheel = true;
            }
            DeviceKind::Touchpad | DeviceKind::Touchscreen => {}
        }
    }
    flags
}

/// Decision after probing Core startup. A healthy core blocks in its event
/// loop, so a timeout with the thread still running means READY — an error
/// arrives synchronously if the tap/hook could not be created.
#[derive(Debug, PartialEq, Eq)]
enum CoreStart {
    Ready,
    Failed(String),
}

fn core_start_outcome(
    received: Result<Result<(), CoreError>, RecvTimeoutError>,
    thread_finished: bool,
) -> CoreStart {
    match received {
        Ok(Ok(())) => CoreStart::Ready,
        Ok(Err(err)) => CoreStart::Failed(format!("failed to start input hook: {err:?}")),
        Err(RecvTimeoutError::Timeout) if !thread_finished => CoreStart::Ready,
        Err(RecvTimeoutError::Timeout) => {
            CoreStart::Failed("input hook thread exited without a result".into())
        }
        Err(RecvTimeoutError::Disconnected) => {
            CoreStart::Failed("input hook thread disconnected".into())
        }
    }
}

/// ESC hold state driven by a real watchdog timer, not by OS key repeat:
/// a single KeyDown arms a 3s deadline; release cancels it.
#[derive(Default)]
struct EscHoldState {
    pressed: bool,
    started: Option<Instant>,
    fired: bool,
}

impl EscHoldState {
    /// Returns true only on the fresh press that must arm a watchdog.
    fn press(&mut self, now: Instant) -> bool {
        let fresh = self.started.is_none();
        self.pressed = true;
        if fresh {
            self.started = Some(now);
            self.fired = false;
        }
        fresh
    }

    fn release(&mut self) {
        self.pressed = false;
        self.started = None;
        self.fired = false;
    }

    /// Called by the watchdog after 3s: fire exactly once if still held.
    ///
    /// `armed` is the instant the press recorded as `started`. A watchdog
    /// that wakes after the hold was released and re-armed (or released)
    /// sees a different — or absent — `started` and does nothing, so hold
    /// time always restarts from a fresh press and never accumulates
    /// across presses.
    fn fire_if_held(&mut self, armed: Instant, sink: &CommandSink) -> bool {
        if self.pressed && !self.fired && self.started == Some(armed) {
            self.fired = true;
            sink();
            true
        } else {
            false
        }
    }
}

/// Global input interception via raw-input's Core/Listen/Grab.
pub struct RawInputAdapter {
    core_started: bool,
    /// Whether a session currently owns the core/listener (between a
    /// successful `start` and `stop`). Pending-start observation must not run
    /// while a live session owns input.
    session_active: bool,
    /// The thread running `Core::start()`; joined when the core is torn down.
    core_thread: Option<JoinHandle<()>>,
    unlock_hook: Option<CommandSink>,
    esc_subscription: Option<SubscriptionHandle>,
    esc_state: Arc<Mutex<EscHoldState>>,
    /// Whether observe-only ESC monitoring (pending-start delay) is active.
    esc_observing: bool,
}

impl RawInputAdapter {
    pub fn new() -> Self {
        Self {
            core_started: false,
            session_active: false,
            core_thread: None,
            unlock_hook: None,
            esc_subscription: None,
            esc_state: Arc::new(Mutex::new(EscHoldState::default())),
            esc_observing: false,
        }
    }

    /// Start the raw-input core event loop if it is not already running.
    ///
    /// Called once at app startup so the hooks exist before any window does,
    /// and again from `start()` / `begin_esc_observation()` as a fallback
    /// (already running is a no-op). `Core::start()` blocks for its whole
    /// lifetime; probe for an early synchronous hook-creation error — a
    /// still-running thread after the probe is a healthy core. Never wait for
    /// its final Result here.
    /// Returns the failure reason when no healthy core could be started.
    pub fn start_core(&mut self) -> Result<(), String> {
        if self.core_started {
            return Ok(());
        }
        // A GUI toolkit (winit 0.30, used by CPUI) registers keyboard Raw
        // Input at event-loop creation. While our window is foreground that
        // registration suppresses the low-level keyboard hook, so release it
        // before installing raw-input's hooks. The core is started after the
        // toolkit's event loop exists, which also lets raw-input's own mouse
        // Raw Input registration take effect for MouseMove events.
        #[cfg(target_os = "windows")]
        if let Err(reason) = crate::windows_raw_input::release_keyboard_raw_input() {
            return Err(reason);
        }
        debug_assert!(
            self.core_thread.is_none(),
            "a previous core thread must be joined before starting a new core"
        );
        let (tx, rx) = mpsc::channel();
        let handle: JoinHandle<()> = thread::spawn(move || {
            let result = Core::start();
            let _ = tx.send(result);
        });
        let finished = handle.is_finished();
        let outcome = core_start_outcome(rx.recv_timeout(START_PROBE), finished);
        match outcome {
            CoreStart::Ready => {
                self.core_started = true;
                self.core_thread = Some(handle);
                log::info!("input core started");
                Ok(())
            }
            CoreStart::Failed(reason) => {
                // The library leaves its global "running" flag set on an
                // early failure; stop resets it so retries are honest.
                self.core_thread = Some(handle);
                self.stop_core();
                Err(reason)
            }
        }
    }

    /// Tear down the core and wait for its thread to finish.
    ///
    /// `Core::start` runs its own `Self::stop()` after the run loop exits, and
    /// raw-input keeps Listen/Grab state in process-wide statics. Waiting here
    /// guarantees that cleanup has completed before a new core starts, so the
    /// old core's teardown cannot reset the new session's Grab flags — the
    /// race that left the tap receiving events while blocking nothing.
    ///
    /// The wait is bounded: `Core::stop()` can land before the thread has
    /// registered its run loop, in which case the loop never exits and an
    /// unbounded join would freeze the UI thread. Callers release input
    /// (`Grab::stop`) before reaching here, so detaching is safe for the user.
    fn stop_core(&mut self) {
        Core::stop();
        let Some(handle) = self.core_thread.take() else {
            self.core_started = false;
            return;
        };
        let deadline = Instant::now() + CORE_JOIN_TIMEOUT;
        while !handle.is_finished() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        if handle.is_finished() {
            let _ = handle.join();
        } else {
            // Retry once, then detach rather than hang the event loop.
            Core::stop();
            log::warn!("input core thread did not stop in time; detaching");
        }
        self.core_started = false;
    }

    /// Register the callback fired when ESC is held long enough to unlock.
    pub fn set_unlock_hook(&mut self, sink: CommandSink) {
        self.unlock_hook = Some(sink);
    }

    fn subscribe_esc_hold(&mut self) {
        let Some(sink) = self.unlock_hook.clone() else {
            return;
        };
        let state = self.esc_state.clone();
        let handle = Listen::subscribe(move |event| match event {
            Event::KeyDown { key, .. } => {
                if key == Key::Escape {
                    let now = Instant::now();
                    if state.lock().unwrap().press(now) {
                        let s = state.clone();
                        let sink = sink.clone();
                        thread::spawn(move || {
                            thread::sleep(ESC_HOLD_DURATION);
                            // `now` identifies this press; a stale wake-up
                            // (released and re-pressed since) will not match.
                            if s.lock().unwrap().fire_if_held(now, &sink) {
                                log::info!("unlock: Esc held for 3s");
                            }
                        });
                    }
                }
            }
            Event::KeyUp {
                key: Key::Escape, ..
            } => state.lock().unwrap().release(),
            _ => {}
        });
        self.esc_subscription = Some(handle);
    }
}

impl Default for RawInputAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl InputAdapter for RawInputAdapter {
    /// Start the core after the UI event loop/window exists, so Windows Raw
    /// Input setup happens after the toolkit's own registration. A failure is
    /// not fatal here: the window still opens and `start` retries.
    fn on_ui_ready(&mut self) {
        if self.core_started {
            return;
        }
        if let Err(reason) = self.start_core() {
            log::warn!("input core unavailable at UI ready: {reason}");
        }
    }

    fn start(&mut self, devices: &[DeviceKind]) -> Result<Vec<DeviceResult>, InputAdapterError> {
        let flags = grab_flags_for(devices);
        if !flags.keyboard && !flags.mouse_move && !flags.mouse_button && !flags.mouse_wheel {
            return Err(InputAdapterError::StartFailed(
                "no interception category selected".into(),
            ));
        }

        // Core::start() blocks for the whole session. Probe for an early
        // synchronous hook-creation error; a still-running thread after the
        // probe is a healthy core. Never wait for its final Result here.
        if let Err(reason) = self.start_core() {
            return Err(InputAdapterError::StartFailed(reason));
        }

        Listen::start();
        self.subscribe_esc_hold();

        // Grab::start() sets GRAB_ALL; clear categories not selected.
        Grab::start();
        if !flags.keyboard {
            Grab::keyboard(false);
        }
        if !flags.mouse_move {
            Grab::mouse_move(false);
        }
        if !flags.mouse_button {
            Grab::mouse_button(false);
        }
        if !flags.mouse_wheel {
            Grab::mouse_wheel(false);
        }

        self.session_active = true;
        Ok(devices
            .iter()
            .map(|device| DeviceResult {
                device: *device,
                status: DeviceStatus::Active,
            })
            .collect())
    }

    fn stop(&mut self, devices: &[DeviceKind]) -> Result<Vec<DeviceResult>, InputAdapterError> {
        self.session_active = false;
        if let Some(handle) = self.esc_subscription.take() {
            handle.unsubscribe();
        }
        self.esc_state.lock().unwrap().release();
        Grab::stop();
        Listen::stop();
        self.stop_core();
        self.esc_observing = false;

        Ok(devices
            .iter()
            .map(|device| DeviceResult {
                device: *device,
                status: DeviceStatus::Restored,
            })
            .collect())
    }

    fn begin_esc_observation(&mut self) {
        // A live session owns the core and the listener; observation must not
        // take either over (that would tear the session's tap down while the
        // UI still reports Locked). A core pre-started by `on_ui_ready` is not
        // a session: it has no listener subscription yet, so observation
        // reuses it and starts listen-only monitoring.
        if self.esc_observing || self.session_active {
            return;
        }
        // Observation rides on the same core event tap as a session: without
        // a running core the Listen dispatcher receives nothing. Failure
        // degrades honestly — ESC-cancel is unavailable during the delay and
        // the delay still locks as scheduled.
        if let Err(reason) = self.start_core() {
            log::warn!("ESC observation unavailable: {reason}");
            return;
        }
        Listen::start();
        if self.esc_subscription.is_none() {
            self.subscribe_esc_hold();
        }
        self.esc_observing = true;
        log::debug!("ESC observation started");
    }

    fn end_esc_observation(&mut self) {
        if !self.esc_observing {
            return;
        }
        if let Some(handle) = self.esc_subscription.take() {
            handle.unsubscribe();
        }
        self.esc_state.lock().unwrap().release();
        // Keep the core running: a pending start becomes a session moments
        // later and reuses it. Tearing it down here started a second core whose
        // teardown ran `unsubscribe_all` on the shared dispatcher, wiping the
        // subscription the session had just made — input was blocked but Esc
        // never reached the unlock watcher. `stop()` owns the core for the
        // whole app lifetime once observation started it.
        self.esc_observing = false;
        log::debug!("ESC observation ended");
    }

    /// Elapsed time since the user began holding ESC, read from the same
    /// state the watchdog uses. `None` when no hold is in progress; a stale
    /// lock error also reads as `None` (the watchdog is unaffected).
    fn esc_hold_elapsed(&self) -> Option<Duration> {
        self.esc_state
            .lock()
            .ok()
            .and_then(|state| state.started.map(|started| started.elapsed()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grab_flags_enable_only_selected_devices() {
        let flags = grab_flags_for(&[DeviceKind::Keyboard]);
        assert!(flags.keyboard);
        assert!(!flags.mouse_move && !flags.mouse_button && !flags.mouse_wheel);
        let flags = grab_flags_for(&[DeviceKind::Mouse]);
        assert!(!flags.keyboard);
        assert!(flags.mouse_move && flags.mouse_button && flags.mouse_wheel);
        let flags = grab_flags_for(&[]);
        assert!(!flags.keyboard && !flags.mouse_move && !flags.mouse_button && !flags.mouse_wheel);
    }

    #[test]
    fn healthy_core_timeout_with_running_thread_is_ready() {
        // The probe passes `handle.is_finished()` (false while the core thread
        // blocks in its event loop). A timeout with a still-running thread is
        // a healthy core.
        assert_eq!(
            core_start_outcome(Err(RecvTimeoutError::Timeout), false),
            CoreStart::Ready
        );
    }

    #[test]
    fn early_core_error_is_failed_even_if_thread_finished() {
        let outcome = core_start_outcome(Ok(Err(CoreError::MacEventTapError)), true);
        assert!(matches!(outcome, CoreStart::Failed(_)));
    }

    #[test]
    fn timeout_with_finished_thread_is_failed() {
        assert!(matches!(
            core_start_outcome(Err(RecvTimeoutError::Timeout), true),
            CoreStart::Failed(_)
        ));
    }

    #[test]
    fn esc_hold_fires_once_after_three_seconds_without_repeat_events() {
        let base = Instant::now();
        let mut state = EscHoldState::default();
        assert!(state.press(base), "fresh press arms the watchdog");
        assert!(
            !state.press(base + Duration::from_millis(100)),
            "repeats do not re-arm"
        );

        // The watchdog sleeps 3s before calling fire_if_held; timing is the
        // timer's job, not the check's. On wake it fires exactly once.
        let fired = Arc::new(Mutex::new(0));
        let count = fired.clone();
        let sink: CommandSink = Arc::new(move || *count.lock().unwrap() += 1);
        assert!(state.fire_if_held(base, &sink));
        assert!(!state.fire_if_held(base, &sink), "fires exactly once");
        assert_eq!(*fired.lock().unwrap(), 1);
    }

    #[test]
    fn esc_release_cancels_a_pending_hold() {
        let now = Instant::now();
        let mut state = EscHoldState::default();
        state.press(now);
        state.release();
        let fired = Arc::new(Mutex::new(0));
        let count = fired.clone();
        let sink: CommandSink = Arc::new(move || *count.lock().unwrap() += 1);
        assert!(
            !state.fire_if_held(now, &sink),
            "released hold must not fire"
        );
        assert_eq!(*fired.lock().unwrap(), 0);
    }

    #[test]
    fn stale_watchdog_does_not_fire_after_release_and_repress() {
        // A watchdog armed by an earlier press must not fire into a later
        // hold: release, press again, then the *old* thread wakes mid-hold.
        // The hold time must restart from the fresh press, not continue.
        let t0 = Instant::now();
        let mut state = EscHoldState::default();
        assert!(state.press(t0));
        state.release();

        let t1 = t0 + Duration::from_secs(2);
        assert!(state.press(t1), "re-press after release re-arms");
        let fired = Arc::new(Mutex::new(0));
        let count = fired.clone();
        let sink: CommandSink = Arc::new(move || *count.lock().unwrap() += 1);

        // Old watchdog (armed at t0) wakes 1s into the second hold: stale.
        assert!(
            !state.fire_if_held(t0, &sink),
            "stale watchdog must not fire into the new hold"
        );
        assert_eq!(*fired.lock().unwrap(), 0);

        // The current watchdog still fires for the fresh hold.
        assert!(state.fire_if_held(t1, &sink));
        assert_eq!(*fired.lock().unwrap(), 1);
    }

    #[test]
    fn esc_hold_elapsed_is_none_without_a_hold() {
        // No CG event tap is needed to read the state: a fresh adapter has no
        // hold in progress, and the UI progress bar stays hidden.
        let adapter = RawInputAdapter::new();
        assert_eq!(adapter.esc_hold_elapsed(), None);
    }
}
