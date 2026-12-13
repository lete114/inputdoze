//! Capability registry (spec §4.3).
//!
//! Every capability records: id, platform, applicable mode, whether it is
//! supported, whether it needs permission, permission state, whether it has
//! been verified in the current version, and a user-facing reason when the
//! capability is unavailable.
//!
//! The registry is refreshed at startup and whenever permissions change.
//! This module currently declares the model; lookup/refresh wiring follows
//! with the platform layer.

/// Identity of a product-level capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(missing_docs)]
pub enum CapabilityId {
    /// Advanced (system-wide) keyboard input control.
    GlobalKeyboard,
    /// Advanced (system-wide) mouse input control.
    GlobalMouse,
}

/// Reported status of a capability at a given moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum CapabilityStatus {
    Supported,
    PermissionRequired,
    Unsupported,
    Unverified,
}

/// One entry of the capability registry.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct Capability {
    pub id: CapabilityId,
    pub supported: bool,
    pub permission_required: bool,
    pub status: CapabilityStatus,
    pub unavailable_reason: Option<String>,
}
