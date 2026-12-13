//! Read-only snapshot of core state shared by the UI views (controller ruling
//! R11).
//!
//! [`AppState`] lives in the `ui` crate so the Dashboard, Settings, and Doze
//! views all read one type. The app layer (Task 7) fills it each frame from
//! the `AppController`; the dashboard treats it as immutable input and never
//! owns a copy that outlives the frame.

use inputdoze_core::controller::SessionConfig;
use inputdoze_core::state_machine::{DeviceResult, SessionState};
use std::time::Duration;

/// A snapshot of the core's state rendered into one UI frame.
#[derive(Debug, Clone)]
pub struct AppState {
    /// Lifecycle state of the session state machine.
    pub state: SessionState,
    /// Per-device execution results (empty until a doze activates devices).
    pub devices: Vec<DeviceResult>,
    /// The active product configuration; the dashboard's draft selectors
    /// initialize from it each frame (R12).
    pub config: SessionConfig,
    /// Countdown remaining while `state == Locked`, otherwise `None`.
    pub remaining: Option<Duration>,
    /// Time left on a pending start's delay (app-layer start delay), or
    /// `None` when no delayed start is running. While `Some`, the Dashboard
    /// shows the countdown and holds its controls.
    pub pending_start_remaining: Option<Duration>,
    /// Whether global input control is clear to use as far as permissions go.
    /// `true` on platforms that do not gate it (Windows); on macOS, once the
    /// Accessibility grant is in place. While `false`, the Dashboard shows
    /// the permission guide and Start is disabled.
    pub permissions_granted: bool,
    /// Whether the platform gates input interception on a system permission.
    /// `false` on platforms with no permission (Windows and other
    /// low-level-hook platforms), where the Settings permissions section
    /// explains that no grant is needed instead of showing a status.
    pub permissions_required: bool,
    /// Progress of the emergency unlock hold (long-press ESC) as a 0.0–1.0
    /// fraction, or `None` when the shortcut is not being held. The Doze View
    /// renders this as a thin bar under the hint while the key is pressed;
    /// the app layer fills it from the adapter's elapsed-hold readout.
    pub esc_hold_frac: Option<f32>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            state: SessionState::Ready,
            devices: Vec::new(),
            config: SessionConfig::default(),
            remaining: None,
            pending_start_remaining: None,
            permissions_granted: false,
            permissions_required: false,
            esc_hold_frac: None,
        }
    }
}
