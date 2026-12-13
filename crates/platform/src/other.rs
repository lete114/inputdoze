//! Platform backend for targets without a system permission gate.
//!
//! Windows installs its low-level input hooks (`WH_KEYBOARD_LL`,
//! `WH_MOUSE_LL`) from an unelevated process: there is no grant to request and
//! no settings page to open, so global input control is not permission-gated there.
//! This also covers Linux until it has a backend.
//!
//! This says nothing about whether the hooks will work in every situation.
//! UIPI stops an unelevated process from controlling elevated windows and the
//! secure desktop (UAC prompts, Ctrl+Alt+Del, the lock screen) takes input
//! away from every hook. Those are capability limits, to be reported by
//! capability detection when the real input backends land (spec §5.1, §14.3),
//! not permissions.

use crate::{PermissionGate, PlatformCapabilities};
use std::process::Command;

/// Backend for platforms that do not gate global input control on a permission.
#[derive(Debug, Default)]
pub struct NoPermissionPlatform;

impl PlatformCapabilities for NoPermissionPlatform {
    fn refresh(&mut self) {}

    fn permission_gate(&self) -> PermissionGate {
        PermissionGate::NotRequired
    }

    fn open_url(&self, url: &str) -> bool {
        // Windows shells out through `start`; other non-macOS targets use
        // xdg-open. The URL goes as a plain argument, never through a shell
        // string, so it cannot inject commands.
        #[cfg(target_os = "windows")]
        let status = Command::new("cmd").args(["/C", "start", "", url]).status();
        #[cfg(not(target_os = "windows"))]
        let status = Command::new("xdg-open").arg(url).status();
        status.map(|s| s.success()).unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advanced_is_not_gated_and_nothing_is_opened() {
        let platform = NoPermissionPlatform;
        assert_eq!(platform.permission_gate(), PermissionGate::NotRequired);
        assert!(platform.advanced_permissions_granted());
        assert!(!platform.open_permission_settings());
        assert!(!platform.request_permissions());
    }
}
