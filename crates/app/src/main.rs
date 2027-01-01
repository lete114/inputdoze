//! Application shell (spec §3.1 `app`).
//!
//! Owns the application lifecycle: builds the `AppController` around the
//! platform raw-input adapter (tests inject a mock), loads/saves user
//! preferences, opens the main window (Dashboard + Settings sheet) and the
//! Doze View window, drives the countdown timer and auto-recovery, and
//! simulates the emergency hotkey (F12) since global registration lands later.
//!
//! # Window opening happens in `ui`, not `update`
//!
//! CPUI only calls [`App::update`] on an `Event::Wake`, `Event::Reopen`, resume,
//! or window close — **not** after an ordinary widget interaction. A click runs
//! [`App::ui`], which must therefore express window changes with
//! [`Ui::open_window`] / [`Ui::close_window`] (frame requests the runner applies
//! right after the frame). Opening windows from `update` on a click would never
//! run, so the Doze View would never appear.
//!
//! # Countdown driver
//!
//! The countdown must advance even with no user input. While locked, `ui` starts
//! one background ticker thread that holds the app waker (`Ui::waker`, which
//! sends `Event::Wake` → `App::update`). Every second it wakes the app, `update`
//! drains one `Tick{now}`, and the controller auto-recovers at zero. The thread
//! stops (`Arc<AtomicBool>`) as soon as the session leaves `Locked`.

// A GUI application: without this, Windows allocates a console for the process
// and shows a terminal window alongside the app.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

use cpui::{App, AppControl, Bitmap, Key, Options, Ui, Waker, Window};
use inputdoze_core::controller::{AppController, ProductCommand, SessionConfig};
use inputdoze_core::input_adapter::InputAdapter;
use inputdoze_core::session::LockView;
use inputdoze_core::state_machine::SessionState;
use inputdoze_platform::{Platform, PlatformCapabilities};
use inputdoze_storage::io;
use inputdoze_storage::preferences::{LanguagePreference, Preferences, ThemePreference};
use inputdoze_ui::app_state::AppState;
use inputdoze_ui::theme;
use inputdoze_ui::translations;

mod logging;

/// The main window is a fixed 600 × 540 (spec §11): not resizable, and sized
/// so the Dashboard content — status/permission slot, devices, the stacked
/// Duration and Lock view rows, and the Start action — fits without slack.
const WINDOW: (f32, f32) = (600.0, 540.0);
/// How often the countdown is stepped while locked.
const TICK_INTERVAL: Duration = Duration::from_secs(1);

/// Returns the Doze View window handle (`Window::named("doze")`).
fn doze_window() -> Window {
    Window::named("doze")
}

/// Whether to show the first-run permission dialog. It appears only when the
/// OS gate is closed, the user has not answered it before, and it has not
/// already been shown this launch (Esc/scrim dismissal does not mark it done).
pub fn onboarding_needed(granted: bool, done: bool, shown_this_launch: bool) -> bool {
    !granted && !done && !shown_this_launch
}

/// Maps the adapter's elapsed emergency-hold time to a 0.0–1.0 progress
/// fraction against the fixed 3s hold duration, clamped so an overrun (or a
/// stale readout) still reads as full. `None` while no hold is in progress.
pub fn esc_hold_frac(elapsed: Option<Duration>, hold: Duration) -> Option<f32> {
    let elapsed = elapsed?;
    Some((elapsed.as_secs_f32() / hold.as_secs_f32()).min(1.0))
}

/// Builds the CPUI [`Options`] for the main window: a fixed size, dual theme.
pub fn options() -> Options {
    Options::new("InputDoze")
        .size(WINDOW.0, WINDOW.1)
        .min_size(WINDOW.0, WINDOW.1)
        .resizable(false)
        .themes(theme::light_theme(), theme::dark_theme())
        .icon(taskbar_icon())
}

/// Window/taskbar icon for Windows and Linux; macOS instead reads the
/// bundle's icns assembled by `scripts/bundle-macos.sh`. `assets/icon.svg`
/// is the visual source; the committed PNGs are rendered from it offline.
/// Decoded once (pinned by `embedded_taskbar_icon_decodes`).
fn taskbar_icon() -> Bitmap {
    static ICON: OnceLock<Bitmap> = OnceLock::new();
    ICON.get_or_init(|| {
        const PNG: &[u8] = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/icon-taskbar.png"
        ));
        Bitmap::from_png(PNG).expect("assets/icon-taskbar.png is a valid PNG")
    })
    .clone()
}

/// Options for the Doze View window, chosen by the lock presentation.
fn doze_options(lock_view: LockView) -> Options {
    let mut opts = Options::new("InputDoze").resizable(false);
    if lock_view == LockView::Fullscreen {
        opts = opts
            .fullscreen(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .decorations(false);
    } else {
        opts = opts.size(420.0, 360.0).icon(taskbar_icon());
    }
    opts
}

/// Maps a stored theme preference to CPUI's appearance mode.
fn appearance_for(pref: ThemePreference) -> cpui::Appearance {
    match pref {
        ThemePreference::System => cpui::Appearance::System,
        ThemePreference::Light => cpui::Appearance::Light,
        ThemePreference::Dark => cpui::Appearance::Dark,
    }
}

/// Maps a stored language preference to the CPUI i18n tag. `FollowSystem`
/// leaves the app's startup resolution untouched.
fn language_tag(pref: LanguagePreference) -> Option<&'static str> {
    match pref {
        LanguagePreference::English => Some("en-US"),
        LanguagePreference::SimplifiedChinese => Some("zh-CN"),
        LanguagePreference::FollowSystem => None,
    }
}

/// A StartDoze waiting out its configured start delay (app-layer delay). The
/// controller never sees this state; the shell holds the session here until
/// the deadline, then starts it for real.
struct PendingStart {
    /// Instant the delayed doze begins.
    deadline: Instant,
    /// Devices captured when Start was pressed.
    devices: Vec<inputdoze_core::device::DeviceKind>,
}

/// The application: owns the controller, preferences, window bookkeeping, and
/// the background ticker's stop flag.
pub struct InputDoze {
    controller: AppController,
    prefs: Preferences,
    /// Whether the app has told the input adapter that the UI event loop and
    /// window exist. Set on the first frame so the core starts after the UI
    /// toolkit's own platform initialization.
    input_ready: bool,
    /// A Start press waiting out its start delay; `None` when no delay runs.
    pending_start: Option<PendingStart>,
    /// Set when a pending start is cancelled and the Doze window must close;
    /// consumed in `App::update` where `AppControl` can close windows.
    close_doze: bool,
    /// Whether the main window had focus on the previous frame. The moment it
    /// regains focus the OS permission grant is re-read, so returning from
    /// System Settings updates the badge without a "check" button.
    main_was_focused: bool,
    /// Whether the user has answered the first-run permission dialog (whether
    /// they granted or skipped). Esc dismissal leaves it false.
    permission_onboarding_done: bool,
    /// Whether the first-run dialog was already opened this launch.
    onboarding_shown: bool,
    /// Custom duration unit + last value, kept across frames.
    custom_duration: inputdoze_ui::dashboard::CustomDurationState,
    /// Which device inputs the Dashboard's switches select, kept across frames.
    device_selection: inputdoze_ui::dashboard::DeviceSelection,
    /// The background ticker's stop flag; `Some` while the ticker runs.
    ticker: Option<Arc<AtomicBool>>,
    /// When we last stepped the countdown (throttles Ticks to ~1/s).
    last_tick: Option<Instant>,
    /// OS capability backend. On macOS it reports the Accessibility trust the
    /// active event tap needs; platforms without a permission gate report
    /// global input control as never blocked.
    platform: Platform,
    /// Whether global input control's OS permissions were granted as of the
    /// last poll.
    permissions_granted: bool,
    /// Whether this platform gates input control behind an OS permission at
    /// all (fixed for the process; avoids a TCC query every frame).
    permissions_required: bool,
    /// Last session state written to the log, so transitions log once.
    last_state: Option<SessionState>,
    /// Set when a quit has been requested; consumed in `App::update`.
    should_quit: bool,
    /// Unlock requests posted from the raw-input ESC Listen callback.
    unlock_queue: Arc<Mutex<Vec<ProductCommand>>>,
    /// CPUI waker handed to the ESC callback so it can wake the event loop.
    waker_cell: Arc<Mutex<Option<Waker>>>,
}

impl Default for InputDoze {
    fn default() -> Self {
        Self::new()
    }
}

impl InputDoze {
    /// Assembles the app: loads preferences, installs the raw-input unlock
    /// hook, and builds the controller on the platform adapter.
    pub fn new() -> Self {
        let prefs = io::load_from(&Preferences::default_path());
        let unlock_queue: Arc<Mutex<Vec<ProductCommand>>> = Arc::new(Mutex::new(Vec::new()));
        let waker_cell: Arc<Mutex<Option<Waker>>> = Arc::new(Mutex::new(None));
        let mut adapter = inputdoze_input::raw_input::RawInputAdapter::new();
        {
            let q = unlock_queue.clone();
            let w = waker_cell.clone();
            adapter.set_unlock_hook(Arc::new(move || {
                q.lock().unwrap().push(ProductCommand::RequestUnlock);
                if let Some(waker) = w.lock().unwrap().clone() {
                    waker.wake();
                }
            }));
        }
        // The input core starts on the first UI frame, after CPUI has set up
        // the event loop and window. CPUI turns off winit's Raw Input device
        // events when it builds the event loop; starting raw-input's core
        // after that lets its own mouse Raw Input registration take effect;
        // see `RawInputAdapter::on_ui_ready`.
        Self::build(Box::new(adapter), prefs, unlock_queue, waker_cell)
    }

    /// Builds the shell around `adapter`. Tests inject a mock so no real input
    /// hook is installed.
    pub fn with_adapter(adapter: Box<dyn InputAdapter>, prefs: Preferences) -> Self {
        Self::build(
            adapter,
            prefs,
            Arc::new(Mutex::new(Vec::new())),
            Arc::new(Mutex::new(None)),
        )
    }

    fn build(
        adapter: Box<dyn InputAdapter>,
        prefs: Preferences,
        unlock_queue: Arc<Mutex<Vec<ProductCommand>>>,
        waker_cell: Arc<Mutex<Option<Waker>>>,
    ) -> Self {
        let config = prefs.to_session_config();
        let custom_duration =
            inputdoze_ui::dashboard::CustomDurationState::from_prefs(prefs.duration);
        let platform = Platform;
        let permissions_granted = platform.input_permissions_granted();
        let permissions_required =
            platform.permission_gate() != inputdoze_platform::PermissionGate::NotRequired;
        let permission_onboarding_done = prefs.permission_onboarding_done;

        Self {
            controller: AppController::new(adapter, config),
            prefs,
            input_ready: false,
            pending_start: None,
            close_doze: false,
            main_was_focused: true,
            permission_onboarding_done,
            onboarding_shown: false,
            custom_duration,
            device_selection: inputdoze_ui::dashboard::DeviceSelection::default(),
            ticker: None,
            last_tick: None,
            platform,
            permissions_granted,
            permissions_required,
            last_state: None,
            should_quit: false,
            unlock_queue,
            waker_cell,
        }
    }

    /// Remember that the user answered the first-run permission dialog, so it
    /// is not shown again.
    fn mark_onboarding_done(&mut self) {
        self.permission_onboarding_done = true;
        self.prefs.permission_onboarding_done = true;
        save_prefs(&self.prefs);
    }

    /// Re-reads the OS permission and logs the first transition, so a grant or
    /// revocation shows up in the log without any manual check step.
    fn refresh_permissions(&mut self) {
        let granted = self.platform.input_permissions_granted();
        if granted != self.permissions_granted {
            log::info!("permissions: granted={granted}");
            self.permissions_granted = granted;
        }
    }

    /// Rebuild the per-frame state snapshot the views read.
    fn snapshot(&self) -> AppState {
        AppState {
            state: self.controller.state(),
            devices: self.controller.devices().to_vec(),
            config: self.controller.config().clone(),
            remaining: self.controller.remaining(Instant::now()),
            pending_start_remaining: self
                .pending_start
                .as_ref()
                .map(|p| p.deadline.saturating_duration_since(Instant::now())),
            permissions_granted: self.permissions_granted,
            permissions_required: self.permissions_required,
            esc_hold_frac: esc_hold_frac(
                self.controller.esc_hold_elapsed(),
                inputdoze_input::raw_input::ESC_HOLD_DURATION,
            ),
        }
    }

    /// Persist a session-configuration change (General/Unlock sections) by
    /// editing the current store in place, then write to disk.
    fn apply_session_config(&mut self, config: &SessionConfig) {
        self.prefs.apply_session_config(config);
        save_prefs(&self.prefs);
    }

    /// Persist a full preferences write (Appearance section) and apply it live.
    fn apply_prefs(&mut self, prefs: Preferences) {
        self.prefs = prefs;
        save_prefs(&self.prefs);
        apply_language(&self.prefs.language);
    }

    /// Cancel a pending start: stop ESC observation, drop the deadline, and
    /// request the Doze window close (consumed in `App::update`, where
    /// `AppControl` can close windows).
    fn cancel_pending_start(&mut self) {
        if self.pending_start.take().is_some() {
            self.controller.end_esc_observation();
            self.close_doze = true;
        }
    }

    /// Drain one product command, mapping value side effects (persistence,
    /// recovery) onto the shell. Window changes are handled in `ui` instead.
    fn handle_command(&mut self, cmd: ProductCommand) {
        match cmd {
            ProductCommand::UpdatePreferences(config) => {
                let _ = self
                    .controller
                    .handle(ProductCommand::UpdatePreferences(config.clone()));
                self.apply_session_config(&config);
            }
            ProductCommand::RequestQuit => {
                // Recovery runs inside the controller before the quit flag is set.
                let _ = self.controller.handle(ProductCommand::RequestQuit);
                self.should_quit = true;
            }
            other => {
                let _ = self.controller.handle(other);
            }
        }
    }

    /// Start the one-second ticker (once per lock). The thread wakes the app
    /// through `waker` (→ `Event::Wake` → `App::update`) until the stop flag is
    /// cleared via [`Self::stop_ticker`].
    fn start_ticker(&mut self, waker: Waker) {
        if self.ticker.is_some() {
            return;
        }
        let flag = Arc::new(AtomicBool::new(true));
        let thread_flag = flag.clone();
        let interval = TICK_INTERVAL;
        std::thread::spawn(move || {
            while thread_flag.load(Ordering::Relaxed) {
                std::thread::sleep(interval);
                if thread_flag.load(Ordering::Relaxed) {
                    waker.wake();
                }
            }
        });
        self.ticker = Some(flag);
    }

    /// Stop the ticker thread (best-effort; the thread checks the flag each
    /// second and exits on its own).
    fn stop_ticker(&mut self) {
        if let Some(flag) = self.ticker.take() {
            flag.store(false, Ordering::Relaxed);
        }
    }
}

/// Best-effort write of the preferences store.
fn save_prefs(prefs: &Preferences) {
    if let Err(err) = io::save_to(prefs, &Preferences::default_path()) {
        log::error!("failed to save preferences: {err}");
    }
}

/// Applies the stored language to CPUI's i18n catalog. `FollowSystem`
/// resolves to the first system preference naming an installed language,
/// falling back to English (the source language).
fn apply_language(language: &LanguagePreference) {
    let tag = match language_tag(*language) {
        Some(tag) => tag.to_owned(),
        None => {
            let preferred = cpui::preferred_languages();
            let installed = cpui::i18n::languages();
            preferred_system_language(&preferred, &installed).unwrap_or_else(|| "en-US".to_owned())
        }
    };
    cpui::i18n::set_language(&tag);
}

/// The first installed language matching the first system preference by
/// primary language subtag, so a `zh-Hans-CN` preference matches `zh-CN`.
fn preferred_system_language(preferred: &[String], installed: &[String]) -> Option<String> {
    preferred.iter().find_map(|pref| {
        let pref = primary_subtag(pref)?;
        installed
            .iter()
            .find(|tag| primary_subtag(tag).is_some_and(|tag| tag.eq_ignore_ascii_case(pref)))
            .cloned()
    })
}

fn primary_subtag(tag: &str) -> Option<&str> {
    tag.split(['-', '_']).next().filter(|s| !s.is_empty())
}

impl App for InputDoze {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        // Hand the CPUI waker to the Advanced ESC callback on the first frame.
        if self.waker_cell.lock().unwrap().is_none() {
            *self.waker_cell.lock().unwrap() = Some(ui.waker());
        }

        // The event loop and window now exist (CPUI has finished its platform
        // setup), so let the input adapter initialize its core.
        if !self.input_ready {
            self.input_ready = true;
            self.controller.on_ui_ready();
        }

        // Appearance is a global, applied every frame to keep in step with the
        // persisted preference.
        ui.set_appearance(appearance_for(self.prefs.theme));

        // The main window regaining focus is the moment the user comes back
        // from System Settings: re-read the OS grant so the badge and the
        // Start gate follow without any manual "check" step.
        if ui.window() == Window::MAIN {
            let focused = ui.window_focused();
            if focused && !self.main_was_focused {
                self.refresh_permissions();
                if self.permissions_granted {
                    self.mark_onboarding_done();
                }
            }
            self.main_was_focused = focused;
        }

        // First launch with the OS gate closed: ask for permissions once.
        // Esc/scrim dismissal does not persist anything, so the dialog comes
        // back on the next launch, while granting or skipping sets the flag.
        if onboarding_needed(
            self.permissions_granted,
            self.permission_onboarding_done,
            self.onboarding_shown,
        ) {
            ui.open_dialog("onboarding");
            self.onboarding_shown = true;
        }

        // The views call back into this frame; commands are collected here and
        // drained after every `&self` borrow through the closures is released.
        let mut queued = Vec::<ProductCommand>::new();
        let mut open_settings = false;
        let mut open_permission = false;
        let mut skip_onboarding = false;
        let mut prefs_change: Option<Preferences> = None;
        let mut open_url: Option<&'static str> = None;

        {
            let state = self.snapshot();
            let mut on_cmd = |cmd: ProductCommand| queued.push(cmd);
            let mut on_settings = || open_settings = true;
            let mut on_permission = || open_permission = true;
            let mut on_skip_onboarding = || skip_onboarding = true;
            let mut on_prefs = |prefs: Preferences| prefs_change = Some(prefs);
            let mut on_open_url = |url: &'static str| open_url = Some(url);

            // Emergency hotkey simulation (global registration lands later):
            // the F12 chord requests an unlock; heard on any open window so the
            // shell still works when the Dashboard is closed.
            if ui.key_pressed(Key::F12) {
                on_cmd(ProductCommand::RequestUnlock);
            }

            inputdoze_ui::views::view(
                ui,
                ui.window(),
                &state,
                &self.prefs,
                &mut self.custom_duration,
                &mut self.device_selection,
                &mut on_cmd,
                &mut on_settings,
                &mut on_permission,
                &mut on_skip_onboarding,
                &mut on_prefs,
                &mut on_open_url,
            );
        }

        // Drain the frame's commands now that all `&self` borrows are released.
        // Window changes go through `ui` so they take effect after this frame.
        for cmd in queued {
            match cmd {
                ProductCommand::StartDoze { devices } => {
                    let delay = self.controller.config().start_delay;
                    if self.controller.state() == SessionState::Ready && !delay.is_zero() {
                        // App-layer start delay: hold the session until the
                        // deadline, then start it for real. The Doze View
                        // appears immediately with the delay countdown.
                        self.pending_start = Some(PendingStart {
                            deadline: Instant::now() + delay,
                            devices,
                        });
                        // Observe ESC without intercepting: a 3s hold cancels
                        // the pending start (same gesture as unlock).
                        self.controller.begin_esc_observation();
                        ui.open_window(doze_window(), doze_options(self.controller.lock_view()));
                        // Drive the per-second countdown refresh.
                        self.start_ticker(ui.waker());
                    } else {
                        let _ = self
                            .controller
                            .handle(ProductCommand::StartDoze { devices });
                        if self.controller.state() == SessionState::Locked {
                            ui.open_window(
                                doze_window(),
                                doze_options(self.controller.lock_view()),
                            );
                        }
                    }
                }
                ProductCommand::CancelPendingStart => {
                    self.cancel_pending_start();
                }
                other => {
                    // A requested unlock during the pending delay cancels the
                    // pending start instead (the controller would ignore it
                    // while Ready): F12 and any other unlock request land here.
                    if matches!(other, ProductCommand::RequestUnlock)
                        && self.pending_start.is_some()
                    {
                        self.cancel_pending_start();
                    } else {
                        self.handle_command(other);
                    }
                }
            }
        }
        if self.close_doze {
            // A cancelled pending start closes the Doze window; App::update
            // owns window closing, so wake it to consume the request now.
            ui.waker().wake();
        }
        if open_settings {
            ui.open_dialog("settings");
        }
        if open_permission {
            // Ask the OS for the grant (macOS shows its own dialog), then open
            // the settings pane the user still has to flip, and re-read the
            // state so the badge updates once they do.
            self.platform.request_permissions();
            self.platform.open_permission_settings();
            self.refresh_permissions();
            // Asking counts as answering the onboarding: do not nag again.
            self.mark_onboarding_done();
        }
        if skip_onboarding {
            self.mark_onboarding_done();
        }
        if let Some(url) = open_url {
            // About-section project links: hand the URL to the platform opener
            // (the system browser on every supported platform).
            self.platform.open_url(url);
        }
        if let Some(prefs) = prefs_change {
            self.apply_prefs(prefs);
        }

        // Countdown driver: once locked, start the waker thread. It sends
        // `Event::Wake`, which is what actually calls `App::update` on a timer.
        if self.controller.state() == SessionState::Locked && self.ticker.is_none() {
            self.start_ticker(ui.waker());
        }
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        // A cancelled pending start requests the Doze window close; this is
        // the only place AppControl is available to close it.
        if self.close_doze {
            self.close_doze = false;
            if app.windows().contains(&doze_window()) {
                app.close_window(doze_window());
            }
        }
        if self.should_quit {
            app.quit();
        }

        // The raw-input ESC watchdog posts RequestUnlock from its callback
        // thread; drain it here through the same recovery funnel. During a
        // pending start delay the 3s hold cancels the pending start instead
        // (the controller would ignore an unlock request while Ready).
        let pending: Vec<_> = std::mem::take(&mut *self.unlock_queue.lock().unwrap());
        for cmd in pending {
            if matches!(cmd, ProductCommand::RequestUnlock) && self.pending_start.is_some() {
                self.cancel_pending_start();
            } else {
                self.handle_command(cmd);
            }
        }

        // -- 0. Pending start delay: fire once the deadline passes ---------
        // The delayed StartDoze runs through the controller like any other,
        // opening the Doze View when the session locks.
        let due = self
            .pending_start
            .as_ref()
            .is_some_and(|p| Instant::now() >= p.deadline);
        if due {
            let pending = self.pending_start.take().expect("checked above");
            // Hand the ESC listener back: the session's adapter owns it from
            // here on (it re-subscribes inside its own start).
            self.controller.end_esc_observation();
            let _ = self.controller.handle(ProductCommand::StartDoze {
                devices: pending.devices,
            });
            if self.controller.state() == SessionState::Locked
                && !app.windows().contains(&doze_window())
            {
                // Normally already open from the pending phase; reopens only
                // if the user closed it meanwhile (small-window lock view).
                app.open_window(doze_window(), doze_options(self.controller.lock_view()));
            }
            if self.controller.state() != SessionState::Locked
                && app.windows().contains(&doze_window())
            {
                // Start failed after the delay (adapter/tap error): do not
                // leave the Doze View hanging over the Dashboard's recovery
                // card.
                app.close_window(doze_window());
            }
        }

        // -- 1. Countdown tick (driven by the ticker's `Event::Wake`) --------
        if self.controller.state() == SessionState::Locked {
            let now = Instant::now();
            let due = self
                .last_tick
                .is_none_or(|last| now.duration_since(last) >= TICK_INTERVAL);
            if due {
                self.last_tick = Some(now);
                let _ = self.controller.handle(ProductCommand::Tick { now });
            }
        }

        // -- 2. Finalize recovery: Restored -> Ready ------------------------
        // Covers the auto timeout (tick above). The controller only accepts
        // this from `Restored`, so it is a no-op otherwise.
        if self.controller.state() == SessionState::Restored {
            let _ = self.controller.handle(ProductCommand::SessionFinished);
        }

        // -- 3. Stop the ticker once the session leaves `Locked` and no
        // start delay is pending ------------------------------------------
        if self.controller.state() != SessionState::Locked && self.pending_start.is_none() {
            self.last_tick = None;
            self.stop_ticker();
        }

        // -- 4. Dismiss the Doze View when back to Ready --------------------
        // A pending start delay also sits in Ready, but its Doze View must
        // stay open showing the delay countdown; only recovery back to Ready
        // dismisses the window.
        if self.controller.state() == SessionState::Ready
            && self.pending_start.is_none()
            && app.windows().contains(&doze_window())
        {
            app.close_window(doze_window());
        }

        // -- 5. App exit ----------------------------------------------------
        // CPUI's default `update` quits when every window is closed; mirror it
        // explicitly so the controller can settle recovery before exit.
        if app.windows().is_empty() {
            let _ = self.controller.handle(ProductCommand::RequestQuit);
            self.stop_ticker();
            app.quit();
        }

        let state = self.controller.state();
        if self.last_state != Some(state) {
            log::info!("session: {:?} -> {state:?}", self.last_state);
            self.last_state = Some(state);
        }
    }

    fn close_requested(&mut self, window: Window) -> bool {
        // A locked doze is the enforcement surface; letting the OS close it
        // would bypass the unified recovery flow. The main window closes for
        // real, and with every window gone the app quits (no tray residency).
        !(window == doze_window()
            && matches!(
                self.controller.state(),
                SessionState::Locked | SessionState::Unlocking
            ))
    }
}

fn main() -> Result<(), cpui::Error> {
    logging::init();
    log::info!(
        "InputDoze {} starting on {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS
    );
    translations::install();
    let prefs = io::load_from(&Preferences::default_path());
    apply_language(&prefs.language);
    cpui::run(options(), InputDoze::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use inputdoze_core::device::DeviceKind;
    use inputdoze_input::adapter::MockInputAdapter;
    use inputdoze_storage::preferences::ThemePreference as T;

    /// The embedded taskbar icon must be a decodable PNG of the expected
    /// size — a corrupted or stale asset fails here instead of silently
    /// showing nothing on Windows/Linux.
    #[test]
    fn embedded_taskbar_icon_decodes() {
        let bitmap = taskbar_icon();
        assert_eq!(bitmap.size(), (64, 64));
    }

    /// A StartDoze over all devices, for the shell tests that don't care which
    /// devices are selected.
    fn start() -> ProductCommand {
        ProductCommand::StartDoze {
            devices: DeviceKind::ALL.to_vec(),
        }
    }

    /// A shell around a zero-latency mock adapter. Never installs raw-input.
    fn test_app() -> InputDoze {
        InputDoze::with_adapter(
            Box::new(MockInputAdapter::default()),
            Preferences::default(),
        )
    }

    // --- First-run permission onboarding -----------------------------------

    #[test]
    fn onboarding_needed_only_on_first_launch_missing_grant() {
        assert!(onboarding_needed(false, false, false));
        assert!(!onboarding_needed(false, false, true)); // shown once already
        assert!(!onboarding_needed(false, true, false)); // user deferred/granted before
        assert!(!onboarding_needed(true, false, false)); // gate open
    }

    #[test]
    fn escape_dismissal_does_not_mark_onboarding_done() {
        // CPUI closes a dialog on Escape/scrim without invoking a button
        // callback, so the persisted flag stays false and the next launch asks
        // again.
        let prefs = Preferences::default();
        assert!(!prefs.permission_onboarding_done);
        assert!(onboarding_needed(
            false,
            prefs.permission_onboarding_done,
            false
        ));
    }

    // --- Emergency-hold progress readout -----------------------------------

    #[test]
    fn esc_hold_frac_maps_elapsed_to_progress() {
        let hold = Duration::from_secs(3);
        assert_eq!(esc_hold_frac(None, hold), None);
        let half = esc_hold_frac(Some(Duration::from_millis(1500)), hold).unwrap();
        assert!((half - 0.5).abs() < 1e-6, "1.5s of 3s is half");
        assert_eq!(esc_hold_frac(Some(Duration::from_secs(3)), hold), Some(1.0));
        // An overrun (stale readout, clock skew) still reads as full.
        assert_eq!(
            esc_hold_frac(Some(Duration::from_secs(10)), hold),
            Some(1.0)
        );
    }

    #[test]
    fn snapshot_reports_no_esc_hold_for_mock_adapter() {
        // Mock adapters keep the trait default, so the Doze View's hold bar
        // stays hidden in tests and on non-macOS platforms.
        let app = test_app();
        assert_eq!(app.snapshot().esc_hold_frac, None);
    }

    #[test]
    fn not_required_gate_skips_onboarding() {
        assert!(!onboarding_needed(true, false, false));
    }

    #[test]
    fn theme_preference_maps_to_appearance() {
        assert_eq!(appearance_for(T::System), cpui::Appearance::System);
        assert_eq!(appearance_for(T::Light), cpui::Appearance::Light);
        assert_eq!(appearance_for(T::Dark), cpui::Appearance::Dark);
    }

    #[test]
    fn system_language_matches_first_preference_against_installed() {
        let installed = ["en-US", "zh-CN"].map(String::from);
        // A Chinese system (region-qualified preference) resolves to zh-CN.
        assert_eq!(
            preferred_system_language(&["zh-Hans-CN", "en"].map(String::from), &installed),
            Some("zh-CN".to_string())
        );
        // An English-first system resolves to en-US even though zh is installed.
        assert_eq!(
            preferred_system_language(&["en-GB"].map(String::from), &installed),
            Some("en-US".to_string())
        );
        // No installed language matches: nothing chosen; the caller falls back.
        assert_eq!(
            preferred_system_language(&["ja"].map(String::from), &installed),
            None
        );
    }

    #[test]
    fn language_preference_maps_to_tag() {
        assert_eq!(language_tag(LanguagePreference::English), Some("en-US"));
        assert_eq!(
            language_tag(LanguagePreference::SimplifiedChinese),
            Some("zh-CN")
        );
        assert_eq!(language_tag(LanguagePreference::FollowSystem), None);
    }

    #[test]
    fn preferences_session_config_roundtrip() {
        let mut prefs = Preferences {
            duration: Duration::from_secs(300),
            lock_view: LockView::Window,
            auto_unlock: false,
            ..Preferences::default()
        };
        let config = prefs.to_session_config();
        assert_eq!(config.duration, prefs.duration);
        assert_eq!(config.lock_view, prefs.lock_view);
        // Auto unlock is fixed on regardless of the stored preference.
        assert!(config.auto_unlock);
        prefs.apply_session_config(&config);
        assert_eq!(prefs.duration, config.duration);
        assert_eq!(prefs.lock_view, config.lock_view);
        assert!(!prefs.permission_onboarding_done);
        // UI-only fields survive the roundtrip untouched (R23).
        assert_eq!(prefs.theme, Preferences::default().theme);
        assert_eq!(prefs.language, Preferences::default().language);
    }

    #[test]
    fn doze_window_options_vary_by_lock_view() {
        let full = doze_options(LockView::Fullscreen);
        assert!(full.fullscreen);
        assert!(full.always_on_top);
        assert!(full.skip_taskbar);
        let regular = doze_options(LockView::Window);
        assert!(!regular.fullscreen);
        assert!(!regular.resizable);
    }

    /// Headless end-to-end glue test: drives the real `InputDoze::update` loop
    /// through Start → Locked → auto-recovery → Restored → Ready, exercising the
    /// Tick driver, the controller's auto timeout, and the `SessionFinished`
    /// bridge — none of which is covered by the per-crate unit tests.
    ///
    /// Uses a zero-latency mock adapter and a 100 ms session so it runs in well
    /// under a second. `cpui::doctest::update` supplies a real `AppControl`
    /// (main window open) without needing a display.
    #[test]
    fn update_loop_auto_recovers_to_ready() {
        let prefs = Preferences {
            duration: Duration::from_millis(100),
            ..Preferences::default()
        };
        let adapter = MockInputAdapter {
            start_delay: Duration::ZERO,
            stop_delay: Duration::ZERO,
            ..Default::default()
        };
        let mut app = InputDoze::with_adapter(Box::new(adapter), prefs);

        // Start: the app routes StartDoze through the controller, landing Locked.
        app.handle_command(start());
        assert_eq!(app.controller.state(), SessionState::Locked);

        // Let the session expire, then drive one update: the Tick fires, the
        // controller auto-recovers (Restored), and the shell bridges
        // SessionFinished back to Ready.
        std::thread::sleep(Duration::from_millis(500));
        cpui::doctest::update(|control| app.update(control));
        assert_eq!(
            app.controller.state(),
            SessionState::Ready,
            "auto-recovery must return the flow to Ready"
        );
    }

    #[test]
    fn locked_doze_view_refuses_close() {
        let mut doze = test_app();
        doze.handle_command(start());
        assert_eq!(doze.controller.state(), SessionState::Locked);
        assert!(!doze.close_requested(doze_window()));
        assert!(doze.close_requested(Window::MAIN));
    }

    #[test]
    fn quit_while_locked_restores_before_quitting() {
        let mut app = test_app();
        app.handle_command(start());
        assert_eq!(app.controller.state(), SessionState::Locked);
        app.handle_command(ProductCommand::RequestQuit);
        assert_eq!(app.controller.state(), SessionState::Restored);
        assert!(app.should_quit);
        assert!(
            app.controller
                .devices()
                .iter()
                .all(|d| d.status == inputdoze_core::device::DeviceStatus::Restored)
        );
    }
}
