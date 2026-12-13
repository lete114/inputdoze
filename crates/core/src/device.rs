//! Input devices and per-device execution status (spec §4.2).

/// Device kinds surfaced in the Dashboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeviceKind {
    Keyboard,
    Mouse,
    Touchpad,
    Touchscreen,
}

impl DeviceKind {
    /// All supported device kinds shown in the UI.
    pub const ALL: [DeviceKind; 4] = [
        DeviceKind::Keyboard,
        DeviceKind::Mouse,
        DeviceKind::Touchpad,
        DeviceKind::Touchscreen,
    ];
}

/// Per-device execution status. Decided only by actual execution results,
/// never by the UI switch state (spec §4.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum DeviceStatus {
    Disabled,
    Available,
    PermissionRequired,
    Unsupported,
    Starting,
    Active,
    Failed,
    Restoring,
    Restored,
    RecoveryFailed,
}
