//! App controller: product command/event dispatch and unified recovery (spec
//! §4.3, §4.5).
//!
//! The [`AppController`] is the product's single coordination center. It
//!
//! - holds the authoritative [`SessionMachine`] and feeds it
//!   [`SessionEvent`]s translated from [`ProductCommand`]s (R2),
//! - runs adapter work (`start`/`stop`) itself,
//! - computes timeouts itself (the reducer's `Tick` is a placeholder, F2),
//! - funnels every recovery entry point (auto-unlock, hotkey, quit) into
//!   a single unified recovery flow,
//! - emits [`ProductEvent`]s for the UI/subscriber layer.
//!
//! core deliberately holds no storage `Preferences` (R6): dependencies point
//! storage → core, so the controller uses the core-owned [`SessionConfig`] and
//! the app layer maps storage preferences into it.

use crate::device::DeviceKind;
use crate::device::DeviceStatus;
use crate::input_adapter::InputAdapter;
use crate::session::LockView;
use crate::state_machine::DeviceResult;
use crate::state_machine::PendingSession;
use crate::state_machine::SessionEvent;
use crate::state_machine::SessionMachine;
use crate::state_machine::SessionReducer;
use crate::state_machine::SessionState;
use std::time::Duration;
use std::time::Instant;

/// Core-owned copy of the adjustable product configuration (R6).
///
/// The `storage` crate owns the persisted `Preferences` and depends on core, so
/// core cannot hold that type without a dependency cycle. [`SessionConfig`] is
/// the configuration surface core exposes; the app layer maps storage
/// preferences onto it. Defaults follow spec §8.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionConfig {
    /// Planned doze duration.
    pub duration: Duration,
    /// How the lock is presented.
    pub lock_view: LockView,
    /// Automatically recover when the countdown reaches zero.
    pub auto_unlock: bool,
    /// Wait this long after Start is pressed before the doze actually begins
    /// (app-layer delay; `Duration::ZERO` starts immediately).
    pub start_delay: Duration,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            // Product default: 3 minutes — not a preset, so the dashboard's
            // duration selector opens on Custom with 3 minutes.
            duration: Duration::from_secs(180),
            lock_view: LockView::Fullscreen,
            auto_unlock: true,
            start_delay: Duration::from_secs(3),
        }
    }
}

/// Commands issued by the UI/app layer (spec §6, R2/R6/R7).
#[derive(Debug, Clone)]
pub enum ProductCommand {
    /// Start a new doze session over the selected devices.
    StartDoze { devices: Vec<DeviceKind> },
    /// The user asked to unlock (hotkey, UI).
    RequestUnlock,
    /// Wall-clock tick carrying the current instant; the controller uses it to
    /// compute timeouts (F2).
    Tick { now: Instant },
    /// Replace the product configuration.
    UpdatePreferences(SessionConfig),
    /// Abort a session that is still being prepared.
    CancelPreparation,
    /// Abort a pending start that is waiting out its app-layer start delay.
    /// The controller never sees sessions in this state; the app shell handles
    /// it and this arm exists only to keep the command set exhaustive.
    CancelPendingStart,
    /// Re-detect platform capabilities (phase-2 placeholder, R8).
    RefreshCapabilities,
    /// The app wants to quit; input must be restored first (unified recovery).
    RequestQuit,
    /// The session is confirmed finished; resets `Restored -> Ready` (R7).
    SessionFinished,
    /// Acknowledge a terminal Error/RecoveryFailed state and return to Ready
    /// so the user can retry (R9).
    Reset,
}

/// Notifications produced by the controller for the UI/subscriber layer (spec
/// §6). Independent from the internal [`SessionEvent`]s (R2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProductEvent {
    /// A doze session is being prepared.
    DozePreparing,
    /// The doze session started; input is now locked.
    DozeStarted,
    /// Per-device results changed.
    DeviceActivationChanged,
    /// Countdown updated with remaining seconds.
    CountdownUpdated(u64),
    /// An unlock was requested.
    UnlockRequested,
    /// Recovery has started.
    RecoveryStarted,
    /// Recovery finished successfully.
    RecoveryCompleted,
    /// Recovery failed; the session stays in a failed state.
    RecoveryFailed,
    /// Platform capabilities changed (phase-2 placeholder).
    CapabilityChanged,
}

/// The product-level controller: command dispatch, adapter work, timing, and
/// unified recovery coordination.
pub struct AppController {
    /// Authoritative session state machine.
    machine: SessionMachine,
    /// Mirrored authoritative state, kept in sync after every reducer apply.
    state: SessionState,
    /// The active session (present from `Locked` until the session ends).
    session: Option<PendingSession>,
    /// Per-device execution results from the last adapter call.
    devices: Vec<DeviceResult>,
    /// Active product configuration.
    config: SessionConfig,
    /// The single input adapter used by every session.
    adapter: Box<dyn InputAdapter>,
    /// Instant the current session became `Locked` (drives the countdown).
    started_at: Option<Instant>,
}

impl AppController {
    /// Create a controller with the one input adapter injected by the app.
    pub fn new(adapter: Box<dyn InputAdapter>, config: SessionConfig) -> Self {
        Self {
            machine: SessionMachine::new(),
            state: SessionState::Ready,
            session: None,
            devices: Vec::new(),
            config,
            adapter,
            started_at: None,
        }
    }

    /// Current session state.
    pub fn state(&self) -> SessionState {
        self.state
    }

    /// Active session, or the session currently being prepared.
    pub fn session(&self) -> Option<&PendingSession> {
        self.session.as_ref()
    }

    /// Per-device execution results from the most recent adapter call.
    pub fn devices(&self) -> &[DeviceResult] {
        &self.devices
    }

    /// Current product configuration.
    pub fn config(&self) -> &SessionConfig {
        &self.config
    }

    /// Lock presentation of the active session (falls back to the configured
    /// default when no session is active).
    pub fn lock_view(&self) -> LockView {
        self.session
            .as_ref()
            .map(|session| session.lock_view)
            .unwrap_or(self.config.lock_view)
    }

    /// Time remaining in the current `Locked` session at `now`, or `None` when
    /// not locked. Uses the duration captured when the session started, so a
    /// mid-session `UpdatePreferences` does not change the active countdown
    /// (F2).
    pub fn remaining(&self, now: Instant) -> Option<Duration> {
        if self.state != SessionState::Locked {
            return None;
        }
        let started_at = self.started_at?;
        let duration = self.session.as_ref()?.duration;
        let elapsed = now.saturating_duration_since(started_at);
        Some(duration.saturating_sub(elapsed))
    }

    /// Elapsed wall-clock time since the user began holding the emergency
    /// unlock shortcut, if the adapter reports one (mock adapters report
    /// `None`). The app layer turns this into a progress fraction for the
    /// Doze View.
    pub fn esc_hold_elapsed(&self) -> Option<Duration> {
        self.adapter.esc_hold_elapsed()
    }

    /// Let the adapter initialize its platform setup now that the UI event
    /// loop and window exist. Safe to call once per app launch.
    pub fn on_ui_ready(&mut self) {
        self.adapter.on_ui_ready();
    }

    /// Turn on observe-only ESC monitoring (pending-start delay). The adapter
    /// watches for the emergency-shortcut hold without intercepting input.
    pub fn begin_esc_observation(&mut self) {
        self.adapter.begin_esc_observation();
    }

    /// Turn off observe-only ESC monitoring.
    pub fn end_esc_observation(&mut self) {
        self.adapter.end_esc_observation();
    }

    /// Dispatch a product command and return the events it produced.
    pub fn handle(&mut self, cmd: ProductCommand) -> Vec<ProductEvent> {
        match cmd {
            ProductCommand::StartDoze { devices } => self.start_doze(devices),
            ProductCommand::RequestUnlock => self.request_unlock(),
            ProductCommand::Tick { now } => self.tick(now),
            ProductCommand::UpdatePreferences(config) => self.update_preferences(config),
            ProductCommand::CancelPreparation => self.cancel_preparation(),
            // Handled by the app shell (pending start delay never reaches the
            // controller); nothing to undo here.
            ProductCommand::CancelPendingStart => Vec::new(),
            ProductCommand::RefreshCapabilities => Self::refresh_capabilities(),
            ProductCommand::RequestQuit => self.request_quit(),
            ProductCommand::SessionFinished => self.session_finished(),
            ProductCommand::Reset => {
                self.reset();
                Vec::new()
            }
        }
    }

    /// Hard-reset the controller to `Ready`, discarding any session (R9). Used
    /// by the UI after an error has been shown (the reducer's `Error` and
    /// `RecoveryFailed` states are terminal).
    pub fn reset(&mut self) {
        self.machine = SessionMachine::new();
        self.state = SessionState::Ready;
        self.session = None;
        self.devices = Vec::new();
        self.started_at = None;
    }

    /// Apply an event to the reducer and re-mirror the authoritative state.
    fn reduce(&mut self, event: &SessionEvent) {
        let before = self.machine.state();
        // F4: surface controller bugs in debug builds instead of silently
        // swallowing inapplicable events. A few ignores are legitimate: the
        // reducer's `Tick` is a placeholder, a repeated recovery entry while
        // already `Unlocking` is idempotent, and `SessionFinished` from
        // `RecoveryFailed` is deliberately rejected (R7).
        let legit_ignored = matches!(event, SessionEvent::Tick)
            || (before == SessionState::Unlocking
                && matches!(event, SessionEvent::UnlockRequested | SessionEvent::Timeout))
            || (before == SessionState::RecoveryFailed
                && matches!(event, SessionEvent::SessionFinished));
        self.machine.apply(event);
        debug_assert!(
            self.machine.state() != before || legit_ignored,
            "reducer silently ignored {event:?} in state {before:?}"
        );
        self.state = self.machine.state();
    }

    /// Start a doze session from the current configuration.
    fn start_doze(&mut self, devices: Vec<DeviceKind>) -> Vec<ProductEvent> {
        if self.state != SessionState::Ready || devices.is_empty() {
            return Vec::new();
        }
        let pending = PendingSession {
            lock_view: self.config.lock_view,
            devices,
            duration: self.config.duration,
        };
        self.reduce(&SessionEvent::StartDoze {
            pending: pending.clone(),
        });
        let mut events = vec![ProductEvent::DozePreparing];
        self.session = Some(pending);
        events.extend(self.run_activation());
        events
    }

    /// Run device activation (adapter `start`) and evolve the session.
    fn run_activation(&mut self) -> Vec<ProductEvent> {
        let Some(pending) = self.session.as_ref() else {
            return Vec::new();
        };
        let devices = pending.devices.clone();
        match self.adapter.start(&devices) {
            Ok(results) => {
                self.devices = results;
                // R10: any device that failed on start cancels the session.
                let failed: Vec<DeviceResult> = self
                    .devices
                    .iter()
                    .filter(|result| result.status == DeviceStatus::Failed)
                    .copied()
                    .collect();
                if failed.is_empty() {
                    self.reduce(&SessionEvent::DozeStarted);
                    self.started_at = Some(Instant::now());
                    vec![
                        ProductEvent::DozeStarted,
                        ProductEvent::DeviceActivationChanged,
                    ]
                } else {
                    let successful: Vec<DeviceKind> = self
                        .devices
                        .iter()
                        .filter(|result| result.status != DeviceStatus::Failed)
                        .map(|result| result.device)
                        .collect();
                    // Best-effort rollback of the successful devices so none
                    // stays `Active`; the failed device keeps `Failed`. A
                    // rollback `stop` error (transport level) must neither emit
                    // `RecoveryFailed` nor block canceling the session: the
                    // session is over, so the successful devices are reported
                    // `Restored` either way. R10 keeps this path free of
                    // recovery events — `DozePreparing` +
                    // `DeviceActivationChanged` are the complete event stream.
                    if !successful.is_empty() {
                        match self.adapter.stop(&successful) {
                            Ok(rollback) => {
                                self.devices = self
                                    .devices
                                    .iter()
                                    .map(|result| {
                                        if result.status == DeviceStatus::Failed {
                                            *result
                                        } else {
                                            DeviceResult {
                                                device: result.device,
                                                status: rollback
                                                    .iter()
                                                    .find(|r| r.device == result.device)
                                                    .map(|r| r.status)
                                                    .unwrap_or(DeviceStatus::Restored),
                                            }
                                        }
                                    })
                                    .collect();
                            }
                            Err(_) => {
                                // Rollback error: report the successful devices
                                // as `Restored` anyway (best effort, no events).
                                self.devices = self
                                    .devices
                                    .iter()
                                    .map(|result| {
                                        if result.status == DeviceStatus::Failed {
                                            *result
                                        } else {
                                            DeviceResult {
                                                device: result.device,
                                                status: DeviceStatus::Restored,
                                            }
                                        }
                                    })
                                    .collect();
                            }
                        }
                    }
                    // Move back to Ready via the reducer's CancelPreparation path (R10).
                    self.reduce(&SessionEvent::CancelPreparation);
                    self.clear_session();
                    vec![ProductEvent::DeviceActivationChanged]
                }
            }
            Err(err) => {
                // Surface the concrete adapter failure (e.g. which CoreError)
                // so a hook/permission failure is diagnosable from the log.
                log::error!("doze start failed: {err}");
                self.reduce(&SessionEvent::StartupFailed);
                self.clear_session();
                // `DozePreparing` was already emitted by `start_doze`; no further
                // activation events since nothing was activated.
                Vec::new()
            }
        }
    }

    /// User-requested unlock; funnels into the unified recovery flow.
    fn request_unlock(&mut self) -> Vec<ProductEvent> {
        match self.state {
            SessionState::Locked => {
                let mut events = vec![ProductEvent::UnlockRequested];
                events.extend(self.recover(SessionEvent::UnlockRequested));
                events
            }
            _ => Vec::new(),
        }
    }

    /// Unified recovery funnel (spec §4.5): every recovery entry point (auto
    /// timeout, hotkey, quit) ends here. Enters `Unlocking` via the entry
    /// event, stops input control, and settles in `Restored` or `RecoveryFailed`.
    fn recover(&mut self, entry: SessionEvent) -> Vec<ProductEvent> {
        // Locked -> Unlocking (no-op if already Unlocking).
        self.reduce(&entry);
        let Some(pending) = self.session.as_ref() else {
            return Vec::new();
        };
        let devices = pending.devices.clone();
        let mut events = vec![ProductEvent::RecoveryStarted];
        match self.adapter.stop(&devices) {
            Ok(results) => {
                self.devices = results;
                self.reduce(&SessionEvent::RecoveryCompleted);
                events.push(ProductEvent::RecoveryCompleted);
            }
            Err(_) => {
                self.reduce(&SessionEvent::RecoveryFailed);
                events.push(ProductEvent::RecoveryFailed);
            }
        }
        events
    }

    /// Countdown tick; computes the timeout on the controller side (F2).
    fn tick(&mut self, now: Instant) -> Vec<ProductEvent> {
        if self.state != SessionState::Locked {
            return Vec::new();
        }
        let mut events = Vec::new();
        let remaining = self.remaining(now).unwrap_or(Duration::ZERO);
        events.push(ProductEvent::CountdownUpdated(remaining.as_secs()));

        if remaining.is_zero() {
            // Auto-recover when enabled; otherwise stay in `Locked` and require
            // a manual unlock (hotkey).
            if self.config.auto_unlock {
                events.extend(self.recover(SessionEvent::Timeout));
            }
        }
        events
    }

    /// Replace the configuration; never touches session state.
    fn update_preferences(&mut self, config: SessionConfig) -> Vec<ProductEvent> {
        self.config = config;
        Vec::new()
    }

    /// Abort a session still being prepared.
    fn cancel_preparation(&mut self) -> Vec<ProductEvent> {
        if self.state == SessionState::Preparing {
            self.reduce(&SessionEvent::CancelPreparation);
            self.clear_session();
        }
        Vec::new()
    }

    /// Phase-2 placeholder for capability detection (R8).
    fn refresh_capabilities() -> Vec<ProductEvent> {
        // Phase 3 wires real platform capability detection here (R8).
        Vec::new()
    }

    /// Quit request: restore input before the app may exit (unified recovery).
    /// `recover` is synchronous, so by the time a caller sees the result the
    /// session is already `Restored`/`RecoveryFailed`; there is no `Unlocking`
    /// window to double-handle here.
    fn request_quit(&mut self) -> Vec<ProductEvent> {
        if self.state == SessionState::Locked {
            self.recover(SessionEvent::UnlockRequested)
        } else {
            Vec::new()
        }
    }

    /// Confirm the session finished; `Restored -> Ready` (R7). Only reduced
    /// when `Restored`: a stray `SessionFinished` from any other state (e.g.
    /// `Locked`/`Unlocking`) is a no-op, so a future UI issuing it
    /// prematurely cannot trip the reducer's debug-build inapplicable-event
    /// assertion. The reducer hard-rejects `SessionFinished` from
    /// `RecoveryFailed` regardless.
    fn session_finished(&mut self) -> Vec<ProductEvent> {
        if self.state == SessionState::Restored {
            self.reduce(&SessionEvent::SessionFinished);
            self.clear_session();
        }
        Vec::new()
    }

    /// Clear session bookkeeping (called when the controller returns to `Ready`).
    fn clear_session(&mut self) {
        if self.state == SessionState::Ready || self.state == SessionState::Error {
            self.session = None;
            self.started_at = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input_adapter::InputAdapterError;
    use std::sync::{Arc, Mutex};

    /// Adapter that records which one was called, to prove mode selection.
    struct RecordingAdapter {
        label: &'static str,
        calls: Arc<Mutex<Vec<String>>>,
    }

    impl InputAdapter for RecordingAdapter {
        fn start(
            &mut self,
            devices: &[DeviceKind],
        ) -> Result<Vec<DeviceResult>, InputAdapterError> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("start:{}", self.label));
            Ok(devices
                .iter()
                .map(|device| DeviceResult {
                    device: *device,
                    status: DeviceStatus::Active,
                })
                .collect())
        }

        fn stop(&mut self, devices: &[DeviceKind]) -> Result<Vec<DeviceResult>, InputAdapterError> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("stop:{}", self.label));
            Ok(devices
                .iter()
                .map(|device| DeviceResult {
                    device: *device,
                    status: DeviceStatus::Restored,
                })
                .collect())
        }

        fn begin_esc_observation(&mut self) {
            self.calls
                .lock()
                .unwrap()
                .push(format!("begin:{}", self.label));
        }

        fn end_esc_observation(&mut self) {
            self.calls
                .lock()
                .unwrap()
                .push(format!("end:{}", self.label));
        }
    }
    /// A StartDoze over all devices, for tests that don't care about selection.
    fn start_all() -> ProductCommand {
        ProductCommand::StartDoze {
            devices: DeviceKind::ALL.to_vec(),
        }
    }

    /// Local mock mirroring the input crate's `MockInputAdapter` at zero
    /// latency. core cannot depend on the `input` crate (input depends on core),
    /// so the controller tests use this in-file stand-in (R1 dependency
    /// direction).
    #[derive(Default)]
    struct MockAdapter {
        fail_devices: Vec<DeviceKind>,
    }

    impl InputAdapter for MockAdapter {
        fn start(
            &mut self,
            devices: &[DeviceKind],
        ) -> Result<Vec<DeviceResult>, InputAdapterError> {
            Ok(devices
                .iter()
                .map(|device| DeviceResult {
                    device: *device,
                    status: if self.fail_devices.contains(device) {
                        DeviceStatus::Failed
                    } else {
                        DeviceStatus::Active
                    },
                })
                .collect())
        }

        fn stop(&mut self, devices: &[DeviceKind]) -> Result<Vec<DeviceResult>, InputAdapterError> {
            Ok(devices
                .iter()
                .map(|device| DeviceResult {
                    device: *device,
                    status: DeviceStatus::Restored,
                })
                .collect())
        }
    }

    /// Adapter whose `stop` always fails (injects recovery failure, R3/R7).
    struct FailingAdapter;

    impl InputAdapter for FailingAdapter {
        fn start(
            &mut self,
            devices: &[DeviceKind],
        ) -> Result<Vec<DeviceResult>, InputAdapterError> {
            // Start succeeds; only recovery fails.
            Ok(devices
                .iter()
                .map(|device| DeviceResult {
                    device: *device,
                    status: DeviceStatus::Active,
                })
                .collect())
        }

        fn stop(
            &mut self,
            _devices: &[DeviceKind],
        ) -> Result<Vec<DeviceResult>, InputAdapterError> {
            Err(InputAdapterError::RestoreFailed("injected".to_owned()))
        }
    }

    /// Adapter whose `start` always fails (injects startup failure, R10).
    struct FailingStartAdapter;

    impl InputAdapter for FailingStartAdapter {
        fn start(
            &mut self,
            _devices: &[DeviceKind],
        ) -> Result<Vec<DeviceResult>, InputAdapterError> {
            Err(InputAdapterError::StartFailed("injected".to_owned()))
        }

        fn stop(&mut self, devices: &[DeviceKind]) -> Result<Vec<DeviceResult>, InputAdapterError> {
            Ok(devices
                .iter()
                .map(|device| DeviceResult {
                    device: *device,
                    status: DeviceStatus::Restored,
                })
                .collect())
        }
    }

    /// Adapter whose `start` reports a `Failed` device (triggering the R10
    /// partial-failure branch) and whose `stop` then errors — exercising the
    /// best-effort rollback path.
    struct FailingRollbackAdapter;

    impl InputAdapter for FailingRollbackAdapter {
        fn start(
            &mut self,
            devices: &[DeviceKind],
        ) -> Result<Vec<DeviceResult>, InputAdapterError> {
            Ok(devices
                .iter()
                .map(|device| DeviceResult {
                    device: *device,
                    status: if *device == DeviceKind::Keyboard {
                        DeviceStatus::Failed
                    } else {
                        DeviceStatus::Active
                    },
                })
                .collect())
        }

        fn stop(
            &mut self,
            _devices: &[DeviceKind],
        ) -> Result<Vec<DeviceResult>, InputAdapterError> {
            Err(InputAdapterError::RestoreFailed("injected".to_owned()))
        }
    }

    #[test]
    fn single_adapter_is_used_for_start_and_stop_even_after_config_change() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let adapter = Box::new(RecordingAdapter {
            label: "input",
            calls: calls.clone(),
        });
        let mut c = AppController::new(adapter, SessionConfig::default());
        c.handle(start_all());
        assert_eq!(c.state(), SessionState::Locked);
        assert_eq!(*calls.lock().unwrap(), vec!["start:input".to_string()]);

        // A config change mid-session must not affect which adapter restores
        // the devices: there is only one.
        c.handle(ProductCommand::UpdatePreferences(SessionConfig {
            duration: Duration::from_secs(42),
            ..SessionConfig::default()
        }));
        c.handle(ProductCommand::RequestUnlock);
        assert_eq!(c.state(), SessionState::Restored);
        assert_eq!(
            *calls.lock().unwrap(),
            vec!["start:input".to_string(), "stop:input".to_string()]
        );
    }

    fn controller(adapter: Box<dyn InputAdapter>) -> AppController {
        AppController::new(adapter, SessionConfig::default())
    }

    // The pending-start delay watches ESC without intercepting: the
    // controller's observation calls must reach the adapter and leave the
    // Ready state untouched.
    #[test]
    fn esc_observation_passthrough_reaches_adapter_and_keeps_ready() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let adapter = RecordingAdapter {
            label: "obs",
            calls: calls.clone(),
        };
        let mut c = controller(Box::new(adapter));
        c.begin_esc_observation();
        c.end_esc_observation();
        assert_eq!(c.state(), SessionState::Ready);
        assert_eq!(
            *calls.lock().unwrap(),
            vec!["begin:obs".to_string(), "end:obs".to_string()]
        );
    }

    // The emergency-hold progress readout: adapters without a hold report
    // nothing (default `None`), and the controller passes through whatever
    // the adapter reports.
    #[test]
    fn esc_hold_elapsed_passes_through_adapter_or_defaults_to_none() {
        let c = controller(Box::<MockAdapter>::default());
        assert_eq!(c.esc_hold_elapsed(), None);

        struct HoldingAdapter;
        impl InputAdapter for HoldingAdapter {
            fn start(
                &mut self,
                devices: &[DeviceKind],
            ) -> Result<Vec<DeviceResult>, InputAdapterError> {
                Ok(devices
                    .iter()
                    .map(|d| DeviceResult {
                        device: *d,
                        status: DeviceStatus::Active,
                    })
                    .collect())
            }
            fn stop(
                &mut self,
                _devices: &[DeviceKind],
            ) -> Result<Vec<DeviceResult>, InputAdapterError> {
                Ok(vec![])
            }
            fn esc_hold_elapsed(&self) -> Option<Duration> {
                Some(Duration::from_millis(1500))
            }
        }
        let c = controller(Box::new(HoldingAdapter));
        assert_eq!(c.esc_hold_elapsed(), Some(Duration::from_millis(1500)));
    }

    // (a) StartDoze -> DozePreparing then DozeStarted; state Locked.
    #[test]
    fn start_doze_emits_preparing_then_started_and_locks() {
        let mut c = controller(Box::<MockAdapter>::default());
        let events = c.handle(start_all());

        assert_eq!(events[0], ProductEvent::DozePreparing);
        assert!(events.contains(&ProductEvent::DozeStarted));
        let preparing = events
            .iter()
            .position(|e| *e == ProductEvent::DozePreparing)
            .unwrap();
        let started = events
            .iter()
            .position(|e| *e == ProductEvent::DozeStarted)
            .unwrap();
        assert!(preparing < started);
        assert_eq!(c.state(), SessionState::Locked);
        // Devices all active.
        assert!(c.devices().iter().all(|d| d.status == DeviceStatus::Active));
    }

    // (b) Tick at timeout -> auto recovery -> Restored; SessionFinished -> Ready.
    #[test]
    fn tick_at_timeout_auto_recovers_to_restored_then_finish_returns_ready() {
        let mut c = controller(Box::<MockAdapter>::default());
        let start = Instant::now();
        c.handle(start_all());
        assert_eq!(c.state(), SessionState::Locked);

        let timeout_now = start + SessionConfig::default().duration + Duration::from_secs(1);
        let events = c.handle(ProductCommand::Tick { now: timeout_now });

        assert!(events.contains(&ProductEvent::RecoveryStarted));
        assert!(events.contains(&ProductEvent::RecoveryCompleted));
        assert_eq!(c.state(), SessionState::Restored);

        c.handle(ProductCommand::SessionFinished);
        assert_eq!(c.state(), SessionState::Ready);
    }

    // (c) RequestUnlock with failing stop -> RecoveryFailed, never Ready.
    #[test]
    fn request_unlock_with_failing_adapter_never_returns_to_ready() {
        let mut c = controller(Box::new(FailingAdapter));
        c.handle(start_all());
        assert_eq!(c.state(), SessionState::Locked);

        let events = c.handle(ProductCommand::RequestUnlock);

        assert!(events.contains(&ProductEvent::UnlockRequested));
        assert!(events.contains(&ProductEvent::RecoveryFailed));
        assert!(!events.contains(&ProductEvent::RecoveryCompleted));
        assert_eq!(c.state(), SessionState::RecoveryFailed);

        // Even SessionFinished must not smuggle a failed session back to Ready.
        c.handle(ProductCommand::SessionFinished);
        assert_eq!(c.state(), SessionState::RecoveryFailed);
    }

    // (d) Partial device failure cancels the session and rolls back.
    #[test]
    fn partial_device_failure_cancels_session_and_rolls_back() {
        let mock = MockAdapter {
            fail_devices: vec![DeviceKind::Keyboard],
        };
        let mut c = controller(Box::new(mock));

        let events = c.handle(start_all());

        // R10: exactly DozePreparing + DeviceActivationChanged, in order, and
        // nothing else — no recovery-style events on this path.
        assert_eq!(
            events,
            vec![
                ProductEvent::DozePreparing,
                ProductEvent::DeviceActivationChanged
            ]
        );
        assert_eq!(c.state(), SessionState::Ready);

        let keyboard = c
            .devices()
            .iter()
            .find(|r| r.device == DeviceKind::Keyboard)
            .unwrap();
        assert_eq!(keyboard.status, DeviceStatus::Failed);
        // Successful devices were rolled back to Restored; none left Active.
        assert!(
            c.devices()
                .iter()
                .filter(|r| r.device != DeviceKind::Keyboard)
                .all(|r| r.status == DeviceStatus::Restored)
        );
        assert!(c.devices().iter().all(|r| r.status != DeviceStatus::Active));
    }

    // (d2) Rollback stop error during partial failure: best-effort rollback,
    //      still cancels to Ready, never emits recovery events.
    #[test]
    fn partial_failure_with_rollback_error_still_returns_ready() {
        let mut c = controller(Box::new(FailingRollbackAdapter));

        let events = c.handle(start_all());

        // R10: exactly DozePreparing + DeviceActivationChanged, nothing else —
        // even though the rollback `stop` errored, no `RecoveryFailed` and no
        // locked session.
        assert_eq!(
            events,
            vec![
                ProductEvent::DozePreparing,
                ProductEvent::DeviceActivationChanged
            ]
        );
        assert_eq!(c.state(), SessionState::Ready);
        assert!(c.session().is_none());

        let keyboard = c
            .devices()
            .iter()
            .find(|r| r.device == DeviceKind::Keyboard)
            .unwrap();
        assert_eq!(keyboard.status, DeviceStatus::Failed);
        // Successful devices reported Restored (best effort); none left Active.
        assert!(
            c.devices()
                .iter()
                .filter(|r| r.device != DeviceKind::Keyboard)
                .all(|r| r.status == DeviceStatus::Restored)
        );
        assert!(c.devices().iter().all(|r| r.status != DeviceStatus::Active));
    }

    // (e) RefreshCapabilities is a phase-2 placeholder: no events.
    #[test]
    fn refresh_capabilities_is_a_placeholder() {
        let mut c = controller(Box::<MockAdapter>::default());
        let events = c.handle(ProductCommand::RefreshCapabilities);
        assert!(events.is_empty());
    }

    // (f) UpdatePreferences replaces config and leaves state untouched.
    #[test]
    fn update_preferences_replaces_config_without_state_change() {
        let mut c = controller(Box::<MockAdapter>::default());
        // Start a session so state is non-trivial.
        c.handle(start_all());
        assert_eq!(c.state(), SessionState::Locked);

        let custom = SessionConfig {
            duration: Duration::from_secs(5 * 60),
            auto_unlock: false,
            ..SessionConfig::default()
        };
        let events = c.handle(ProductCommand::UpdatePreferences(custom.clone()));

        assert!(events.is_empty());
        assert_eq!(c.config(), &custom);
        assert_eq!(c.state(), SessionState::Locked);
    }

    // (g) reset() returns to Ready from the terminal Error state (R9).
    #[test]
    fn reset_from_error_returns_to_ready() {
        let mut c = controller(Box::new(FailingStartAdapter));
        c.handle(start_all());
        assert_eq!(c.state(), SessionState::Error);

        c.reset();
        assert_eq!(c.state(), SessionState::Ready);
        assert!(c.session().is_none());
        assert!(c.devices().is_empty());
    }

    #[test]
    fn reset_command_returns_error_to_ready() {
        let mut c = controller(Box::new(FailingStartAdapter));
        c.handle(start_all());
        assert_eq!(c.state(), SessionState::Error);

        let events = c.handle(ProductCommand::Reset);
        assert!(events.is_empty());
        assert_eq!(c.state(), SessionState::Ready);
    }

    // (h) Startup failure enters Error (R10); no activation events since
    //     nothing was activated.
    #[test]
    fn start_failure_enters_error_state() {
        let mut c = controller(Box::new(FailingStartAdapter));
        let events = c.handle(start_all());
        assert_eq!(events, vec![ProductEvent::DozePreparing]);
        assert_eq!(c.state(), SessionState::Error);
    }

    // (i) Tick before timeout only updates the countdown; stays Locked.
    #[test]
    fn tick_before_timeout_stays_locked() {
        let mut c = controller(Box::<MockAdapter>::default());
        c.handle(start_all());

        let events = c.handle(ProductCommand::Tick {
            now: Instant::now(),
        });

        assert_eq!(c.state(), SessionState::Locked);
        assert!(
            events
                .iter()
                .any(|e| matches!(e, ProductEvent::CountdownUpdated(_)))
        );
        assert!(!events.contains(&ProductEvent::RecoveryStarted));
    }

    // (j) RequestQuit while Locked funnels into unified recovery (spec §4.5).
    #[test]
    fn request_quit_while_locked_runs_unified_recovery() {
        let mut c = controller(Box::<MockAdapter>::default());
        c.handle(start_all());

        let events = c.handle(ProductCommand::RequestQuit);

        assert!(events.contains(&ProductEvent::RecoveryStarted));
        assert!(events.contains(&ProductEvent::RecoveryCompleted));
        assert_eq!(c.state(), SessionState::Restored);
    }

    // (k) remaining() is only meaningful while Locked.
    #[test]
    fn remaining_is_none_outside_locked() {
        let c = controller(Box::<MockAdapter>::default());
        assert_eq!(c.remaining(Instant::now()), None);

        let mut c = c;
        c.handle(start_all());
        assert!(c.remaining(Instant::now()).is_some());
    }

    // Phase 3: the selected devices are the ones the session actually uses.
    #[test]
    fn start_doze_uses_the_devices_it_was_given() {
        let mut c = controller(Box::<MockAdapter>::default());
        let devices = vec![DeviceKind::Keyboard, DeviceKind::Mouse];
        let events = c.handle(ProductCommand::StartDoze {
            devices: devices.clone(),
        });
        assert!(events.contains(&ProductEvent::DozeStarted));
        assert_eq!(c.session().unwrap().devices, devices);
        assert_eq!(c.devices().len(), 2);
        assert!(c.devices().iter().all(|d| d.status == DeviceStatus::Active));
    }

    #[test]
    fn start_doze_with_no_devices_is_rejected() {
        let mut c = controller(Box::<MockAdapter>::default());
        let events = c.handle(ProductCommand::StartDoze {
            devices: Vec::new(),
        });
        assert!(events.is_empty());
        assert_eq!(c.state(), SessionState::Ready);
        assert!(c.devices().is_empty());
    }
}
