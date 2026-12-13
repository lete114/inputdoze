//! Doze session state machine (spec §4.1, §11.2).
//!
//! The state machine owns the *session lifecycle*: whether a doze session is
//! idle, starting up, locking, recovering, or finished. It is a pure reducer —
//! applying a [`SessionEvent`] never performs I/O or sleeps; the actual device
//! work lives in the app controller (Task 4).
//!
//! Recovery is safe by construction: a session may only return to [`SessionState::Ready`]
//! from [`SessionState::Restored`] via an explicit [`SessionEvent::SessionFinished`].
//! There is no path from [`SessionState::Unlocking`], [`SessionState::Error`], or
//! [`SessionState::RecoveryFailed`] directly back to `Ready`.

use crate::device::{DeviceKind, DeviceStatus};
use crate::session::LockView;
use std::time::Duration;

/// Lifecycle state of a doze session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    /// No session in progress; a new doze may be started.
    Ready,
    /// Start requested, devices are being prepared (adapter work runs in the
    /// app controller, not in this reducer).
    Preparing,
    /// Doze is active: input is locked.
    Locked,
    /// Unlock requested; recovery is in progress.
    Unlocking,
    /// Recovery completed; the session is finished once the UI confirms it.
    Restored,
    /// Startup or preparation failed.
    Error,
    /// Recovery failed; the session may not return to `Ready`.
    RecoveryFailed,
}

/// A doze session that has been requested but not yet started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingSession {
    /// How the lock is presented to the user.
    pub lock_view: LockView,
    /// Devices the session locks; empty means all supported devices.
    pub devices: Vec<DeviceKind>,
    /// Planned duration of the doze.
    pub duration: Duration,
}

/// Outcome of one device during a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceResult {
    /// The device the result belongs to.
    pub device: DeviceKind,
    /// Execution status of that device.
    pub status: DeviceStatus,
}

/// Input to the session state machine: commands issued by the app controller
/// combined with results reported back by the adapters.
#[derive(Debug, Clone)]
pub enum SessionEvent {
    /// A new doze session has been requested (payload handled by the app
    /// controller); moves `Ready -> Preparing`.
    StartDoze {
        /// The session that was requested to start.
        pending: PendingSession,
    },
    /// The user aborted while the session was still being prepared;
    /// moves `Preparing -> Ready`.
    CancelPreparation,
    /// A wall-clock tick; currently a placeholder for scheduled events such as
    /// timeout counting.
    Tick,
    /// Device startup succeeded; moves `Preparing -> Locked`.
    DozeStarted,
    /// Device startup failed; moves `Preparing -> Error`.
    StartupFailed,
    /// The user asked to unlock (emergency shortcut); moves
    /// `Locked -> Unlocking`.
    UnlockRequested,
    /// The doze duration elapsed; moves `Locked -> Unlocking` (automatic recovery).
    Timeout,
    /// Recovery finished successfully; moves `Unlocking -> Restored`.
    RecoveryCompleted,
    /// Recovery failed; moves `Unlocking -> RecoveryFailed` (never back to `Ready`).
    RecoveryFailed,
    /// The session was torn down cleanly from `Restored`; moves `Restored -> Ready`.
    SessionFinished,
}

/// Reducer trait satisfied by the session state machine. Implementations keep
/// the mapping from events to state evolution; the session machine is a pure
/// function of `(state, event)` and performs no I/O.
pub trait SessionReducer {
    /// Apply an event, possibly evolving the machine's state.
    fn apply(&mut self, event: &SessionEvent);
}

/// Pure session state machine. Applies [`SessionEvent`]s to evolve its current
/// [`SessionState`]. Events that do not apply in the current state are ignored
/// and leave the machine unchanged (no panics).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionMachine {
    state: SessionState,
    pending: Option<PendingSession>,
}

impl SessionMachine {
    /// Create a machine in the `Ready` state with no pending session.
    pub fn new() -> Self {
        Self {
            state: SessionState::Ready,
            pending: None,
        }
    }

    /// Current state of the machine.
    pub fn state(&self) -> SessionState {
        self.state
    }

    /// The session pending preparation, if one is being started.
    pub fn pending(&self) -> Option<&PendingSession> {
        self.pending.as_ref()
    }
}

impl Default for SessionMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionReducer for SessionMachine {
    fn apply(&mut self, event: &SessionEvent) {
        match (self.state, event) {
            (SessionState::Ready, SessionEvent::StartDoze { pending }) => {
                self.pending = Some(pending.clone());
                self.state = SessionState::Preparing;
            }
            (SessionState::Preparing, SessionEvent::CancelPreparation) => {
                self.pending = None;
                self.state = SessionState::Ready;
            }
            (SessionState::Preparing, SessionEvent::StartupFailed) => {
                self.pending = None;
                self.state = SessionState::Error;
            }
            (SessionState::Preparing, SessionEvent::DozeStarted) => {
                self.pending = None;
                self.state = SessionState::Locked;
            }
            (SessionState::Locked, SessionEvent::UnlockRequested)
            | (SessionState::Locked, SessionEvent::Timeout) => {
                self.state = SessionState::Unlocking;
            }
            (SessionState::Unlocking, SessionEvent::RecoveryCompleted) => {
                self.state = SessionState::Restored;
            }
            (SessionState::Unlocking, SessionEvent::RecoveryFailed) => {
                self.state = SessionState::RecoveryFailed;
            }
            (SessionState::Restored, SessionEvent::SessionFinished) => {
                self.pending = None;
                self.state = SessionState::Ready;
            }
            // Any other (state, event) pair is not applicable: ignore and stay.
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::{DeviceKind, DeviceStatus};
    use crate::session::LockView;
    use std::time::Duration;

    fn pending_session() -> PendingSession {
        PendingSession {
            lock_view: LockView::Fullscreen,
            devices: vec![DeviceKind::Keyboard, DeviceKind::Mouse],
            duration: Duration::from_secs(25 * 60),
        }
    }

    // (a) Ready --StartDoze--> Preparing --DozeStarted--> Locked
    #[test]
    fn start_doze_then_doze_started_reaches_locked() {
        let mut machine = SessionMachine::new();
        assert_eq!(machine.state(), SessionState::Ready);

        machine.apply(&SessionEvent::StartDoze {
            pending: pending_session(),
        });
        assert_eq!(machine.state(), SessionState::Preparing);
        assert_eq!(
            machine.pending().map(|p| p.duration),
            Some(Duration::from_secs(25 * 60))
        );

        machine.apply(&SessionEvent::DozeStarted);
        assert_eq!(machine.state(), SessionState::Locked);
    }

    // (b) Locked --UnlockRequested--> Unlocking --RecoveryCompleted--> Restored
    //     --SessionFinished--> Ready
    #[test]
    fn unlock_recovery_finished_returns_to_ready() {
        let mut machine = SessionMachine::new();
        machine.apply(&SessionEvent::StartDoze {
            pending: pending_session(),
        });
        machine.apply(&SessionEvent::DozeStarted);
        assert_eq!(machine.state(), SessionState::Locked);

        machine.apply(&SessionEvent::UnlockRequested);
        assert_eq!(machine.state(), SessionState::Unlocking);

        machine.apply(&SessionEvent::RecoveryCompleted);
        assert_eq!(machine.state(), SessionState::Restored);

        machine.apply(&SessionEvent::SessionFinished);
        assert_eq!(machine.state(), SessionState::Ready);
    }

    // (c) Unlocking --RecoveryFailed--> RecoveryFailed; never back to Ready.
    #[test]
    fn recovery_failure_never_returns_to_ready() {
        let mut machine = SessionMachine::new();
        machine.apply(&SessionEvent::StartDoze {
            pending: pending_session(),
        });
        machine.apply(&SessionEvent::DozeStarted);
        machine.apply(&SessionEvent::UnlockRequested);
        machine.apply(&SessionEvent::RecoveryFailed);
        assert_eq!(machine.state(), SessionState::RecoveryFailed);

        // Even SessionFinished must not smuggle a failed session back to Ready.
        machine.apply(&SessionEvent::SessionFinished);
        assert_eq!(machine.state(), SessionState::RecoveryFailed);
    }

    // (d) Locked --Timeout--> Unlocking (automatic recovery path).
    #[test]
    fn timeout_from_locked_enters_unlocking() {
        let mut machine = SessionMachine::new();
        machine.apply(&SessionEvent::StartDoze {
            pending: pending_session(),
        });
        machine.apply(&SessionEvent::DozeStarted);
        assert_eq!(machine.state(), SessionState::Locked);

        machine.apply(&SessionEvent::Timeout);
        assert_eq!(machine.state(), SessionState::Unlocking);
    }

    // Preparing --StartupFailed--> Error (spec §11.2 startup failure).
    #[test]
    fn startup_failure_from_preparing_enters_error() {
        let mut machine = SessionMachine::new();
        machine.apply(&SessionEvent::StartDoze {
            pending: pending_session(),
        });
        assert_eq!(machine.state(), SessionState::Preparing);

        machine.apply(&SessionEvent::StartupFailed);
        assert_eq!(machine.state(), SessionState::Error);
    }

    // Preparing --CancelPreparation--> Ready (user aborts before locking).
    #[test]
    fn cancel_preparation_aborts_a_not_yet_locked_session() {
        let mut machine = SessionMachine::new();
        machine.apply(&SessionEvent::StartDoze {
            pending: pending_session(),
        });
        machine.apply(&SessionEvent::CancelPreparation);
        assert_eq!(machine.state(), SessionState::Ready);
    }

    // Events that do not apply in the current state are ignored, never panicked
    // on, and never move the machine (e.g. DozeStarted while Ready).
    #[test]
    fn unexpected_events_leave_state_unchanged() {
        let mut machine = SessionMachine::new();
        machine.apply(&SessionEvent::DozeStarted);
        machine.apply(&SessionEvent::UnlockRequested);
        machine.apply(&SessionEvent::Timeout);
        machine.apply(&SessionEvent::SessionFinished);
        assert_eq!(machine.state(), SessionState::Ready);
        assert!(machine.pending().is_none());

        // CancelPreparation only aborts a session still being prepared;
        // applied while Locked it must be ignored.
        machine.apply(&SessionEvent::StartDoze {
            pending: pending_session(),
        });
        machine.apply(&SessionEvent::DozeStarted);
        machine.apply(&SessionEvent::CancelPreparation);
        assert_eq!(machine.state(), SessionState::Locked);
    }

    // DeviceResult couples one device with its execution status.
    #[test]
    fn device_result_pairs_a_device_with_its_status() {
        let result = DeviceResult {
            device: DeviceKind::Touchpad,
            status: DeviceStatus::Restored,
        };
        assert_eq!(result.device, DeviceKind::Touchpad);
        assert_eq!(result.status, DeviceStatus::Restored);
    }
}
