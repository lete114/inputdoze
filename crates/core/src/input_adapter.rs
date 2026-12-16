//! Input adapter contract (spec §3.1 `input`).
//!
//! The core crate defines the abstraction so product business logic depends on
//! it rather than on any concrete implementation. Concrete platform adapters
//! (and the phase-2 `MockInputAdapter` in the `input` crate) implement this
//! trait; core never depends on the `input` crate.

use crate::device::DeviceKind;
use crate::state_machine::DeviceResult;

/// Errors reported by an [`InputAdapter`]. This is the core-facing contract
/// the app controller can expect from any adapter; concrete adapters translate
/// their platform errors into it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum InputAdapterError {
    /// Permission required before the control can start.
    PermissionRequired,
    /// The platform reports the device kind as unsupported.
    UnsupportedDevice,
    /// Starting the control session failed.
    StartFailed(String),
    /// Restoring input during/after a session failed.
    RestoreFailed(String),
}

impl std::fmt::Display for InputAdapterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InputAdapterError::PermissionRequired => write!(f, "permission required"),
            InputAdapterError::UnsupportedDevice => write!(f, "device is unsupported"),
            InputAdapterError::StartFailed(msg) => write!(f, "input start failed: {msg}"),
            InputAdapterError::RestoreFailed(msg) => write!(f, "input restore failed: {msg}"),
        }
    }
}

impl std::error::Error for InputAdapterError {}

/// Contract for starting and stopping input control over a set of devices.
///
/// Adapters must be `Send` so the controller can run device work off the UI
/// thread. Implementations are expected to sleep/block for the duration of the
/// device work and return one [`DeviceResult`] per requested device.
pub trait InputAdapter: Send {
    /// Start input control for the given devices.
    ///
    /// Returns a per-device result; a device may report
    /// [`crate::device::DeviceStatus::Failed`] even when the overall call
    /// succeeds. Device failures are reported as data, transport/setup
    /// failures as [`Err`].
    fn start(&mut self, devices: &[DeviceKind]) -> Result<Vec<DeviceResult>, InputAdapterError>;

    /// Stop input control for the given devices, restoring normal input.
    fn stop(&mut self, devices: &[DeviceKind]) -> Result<Vec<DeviceResult>, InputAdapterError>;

    /// Elapsed wall-clock time since the user began holding the emergency
    /// unlock shortcut (long-press ESC), or `None` when no hold is in
    /// progress. The Doze View renders this as a thin progress indicator
    /// while the key is held. Adapters without an emergency-shortcut hold
    /// (e.g. the phase-2 mock) keep the default `None`.
    fn esc_hold_elapsed(&self) -> Option<std::time::Duration> {
        None
    }

    /// Called by the UI layer once the platform event loop and window exist,
    /// before any session or observation starts.
    ///
    /// Adapters whose platform setup interacts with the UI toolkit's own
    /// initialization can do that setup here instead of at construction time.
    /// The default keeps adapters that need no UI-dependent setup unchanged.
    fn on_ui_ready(&mut self) {}

    /// Enable observe-only ESC monitoring for the pending-start delay: watch
    /// for the emergency-shortcut hold without intercepting any input.
    /// Adapters without an observation mode keep the default no-op.
    fn begin_esc_observation(&mut self) {}

    /// Stop observe-only ESC monitoring started by `begin_esc_observation`.
    fn end_esc_observation(&mut self) {}
}
