//! Platform adaptation (spec §3.1 `platform`).
//!
//! Windows/macOS differences are concentrated here:
//!
//! - capability detection,
//! - permission state detection and guidance,
//! - window adaptation,
//! - platform-level recovery strategy,
//! - platform error conversion.
//!
//! The layer reports capabilities item by item — it never returns a blanket
//! "all inputs supported". Whether global input control is gated by a system
//! permission is itself a platform difference, so this crate answers two
//! questions separately: is the platform's gate open, and how do we get the
//! user through it when it is not.
//!
//! - **macOS** gates global input control on the Accessibility trust, which
//!   the user flips in System Settings (shown as 「设备控制和数据访问」 on
//!   macOS 27), so the gate can be closed and there is a settings pane to open.
//! - **Windows** has no equivalent grant: a low-level input hook installs from
//!   an unelevated process. So there is no permission to request and no
//!   settings page to open. What Windows does have — UIPI blocking input to
//!   elevated windows and the secure desktop — is a capability limit rather
//!   than a permission, and belongs to capability detection once the real
//!   input backends land (spec §5.1, §14.3).

/// Whether global input control can act outside the app overlay on this platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionGate {
    /// Nothing to grant on this platform: global input control is not gated.
    NotRequired,
    /// A system permission is required and already granted.
    Granted,
    /// A system permission is required and still missing.
    Missing,
}

/// Cross-platform trait for detecting product capabilities and permissions.
///
/// Implemented per platform; mirrors [`inputdoze_core::capability`] entries.
pub trait PlatformCapabilities {
    /// Refresh capability state; called at startup and on permission changes.
    fn refresh(&mut self);

    /// Where this platform stands on the permission global input control needs.
    fn permission_gate(&self) -> PermissionGate;

    /// Whether global input control may be used as far as permissions go: either the
    /// platform does not gate it, or the grant is in place.
    ///
    /// This is only the permission half of the question. Spec §14.3 requires
    /// the capability itself to be verified before a device is marked
    /// available; that check belongs to capability detection.
    fn input_permissions_granted(&self) -> bool {
        self.permission_gate() != PermissionGate::Missing
    }

    /// Takes the user to where the OS permission is granted. Returns whether
    /// the request was handed off; `false` on a platform with nothing to open
    /// or nowhere to open it.
    fn open_permission_settings(&self) -> bool {
        false
    }

    /// Asks the OS to show its permission prompt, as a follow-up when the gate
    /// is [`PermissionGate::Missing`]. Returns whether the permission is
    /// granted after the request (a first prompt necessarily reports `false`).
    fn request_permissions(&self) -> bool {
        false
    }

    /// Opens a URL in the user's default browser (the About section's project
    /// links). Returns whether the request was handed off; `false` where the
    /// platform has no opener.
    fn open_url(&self, _url: &str) -> bool {
        false
    }
}

/// Backend with no capabilities and no permission gate, for tests and targets
/// without a platform implementation.
pub struct Noop;

impl PlatformCapabilities for Noop {
    fn refresh(&mut self) {}

    fn permission_gate(&self) -> PermissionGate {
        PermissionGate::NotRequired
    }
}

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::MacPlatform as Platform;

#[cfg(not(target_os = "macos"))]
mod other;
#[cfg(not(target_os = "macos"))]
pub use other::NoPermissionPlatform as Platform;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noop_has_no_gate_and_nowhere_to_send_the_user() {
        let noop = Noop;
        assert_eq!(noop.permission_gate(), PermissionGate::NotRequired);
        assert!(noop.input_permissions_granted());
        assert!(!noop.open_permission_settings());
        assert!(!noop.request_permissions());
        assert!(!noop.open_url("https://example.com"));
    }

    #[test]
    fn only_a_missing_grant_blocks_advanced() {
        let gate = |gate| PermissionGate::NotRequired.input_permissions_granted_of(gate);
        assert!(gate(PermissionGate::NotRequired));
        assert!(gate(PermissionGate::Granted));
        assert!(!gate(PermissionGate::Missing));
    }

    impl PermissionGate {
        /// Mirrors the trait default so the three cases can be asserted without
        /// a backend for each.
        fn input_permissions_granted_of(self, gate: Self) -> bool {
            gate != PermissionGate::Missing
        }
    }
}
