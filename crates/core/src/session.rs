//! Doze session model (spec §4.1).
//!
//! A doze session is one pause process managed as an independent unit. The full
//! session record (id, start/planned-end time, per-device result, recovery state)
//! will be assembled here as the state machine is implemented.

/// Lock presentation mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LockView {
    /// Fullscreen overlay.
    #[default]
    Fullscreen,
    /// Movable regular window.
    Window,
}
