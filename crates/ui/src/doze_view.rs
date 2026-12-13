//! Doze View (spec §7.4 / §12): the locked overlay.
//!
//! Visual layout follows the UI prototype:
//! centered app mark, a large countdown with a progress bar,
//! "Inputs Paused", a strip of the actually-paused devices with icons, and a
//! keycap emergency-shortcut hint at the bottom. There is **no unlock button**
//! (spec §7.4) and no settings entry — recovery is the emergency shortcut, the
//! countdown, or quit.

use crate::app_state::AppState;
use cpui::{IconName, Ui};
use inputdoze_core::device::{DeviceKind, DeviceStatus};
use inputdoze_core::state_machine::SessionState;
use std::time::Duration;

/// Formats a countdown as `mm:ss`.
///
/// Uses ceil seconds: 9.99s reads `00:10`, and only a true zero reads `00:00`.
/// That way the digits count *down from* the chosen duration and stay in step
/// with the exact progress fraction (no `00:00` while the bar still has fill).
/// Minutes are not capped (e.g. 3661s → "61:01").
///
/// ```
/// # use std::time::Duration;
/// # use inputdoze_ui::doze_view::format_remaining;
/// assert_eq!(format_remaining(Duration::from_secs(90)), "01:30");
/// assert_eq!(format_remaining(Duration::from_millis(9_990)), "00:10");
/// assert_eq!(format_remaining(Duration::ZERO), "00:00");
/// ```
pub fn format_remaining(d: Duration) -> String {
    // Ceil, but keep an exact zero at zero (subsec_millis on a zero Duration
    // is 0, so the general formula already yields 0).
    let total = d.as_secs() + u64::from(d.subsec_nanos() > 0);
    format!("{:02}:{:02}", total / 60, total % 60)
}

/// Formats the pending-start delay as a plain ceil-seconds count ("3").
///
/// ```
/// # use std::time::Duration;
/// # use inputdoze_ui::doze_view::format_pending_seconds;
/// assert_eq!(format_pending_seconds(Duration::from_secs(3)), "3");
/// assert_eq!(format_pending_seconds(Duration::from_secs_f64(2.9)), "3");
/// assert_eq!(format_pending_seconds(Duration::ZERO), "0");
/// ```
pub fn format_pending_seconds(d: Duration) -> String {
    let secs = d.as_secs() + u64::from(d.subsec_nanos() > 0);
    secs.to_string()
}

/// Renders the Doze View into `ui`.
pub fn doze_view(ui: &mut Ui<'_>, state: &AppState) {
    // Pending-start delay: a single large centered countdown number and
    // nothing else (design doc: no status line, no hint row, no app mark).
    if let Some(pending) = state.pending_start_remaining {
        render_pending(ui, state, pending);
        return;
    }
    ui.column().fill().p(32).items_center().children(|ui| {
        // -- Top: app mark --------------------------------------------------
        ui.column().items_center().gap(8).children(|ui| {
            ui.row().items_center().gap(8).children(|ui| {
                ui.icon(IconName::Timer);
                ui.text(cpui::t!("app.title")).font_semibold();
            });
        });

        ui.spacer();

        // -- Body ----------------------------------------------------------
        match state.state {
            SessionState::Locked => render_locked(ui, state),
            SessionState::Unlocking | SessionState::Restored => {
                centered(ui, |ui| {
                    ui.text(cpui::t!("doze.restoring")).font_semibold();
                });
            }
            SessionState::RecoveryFailed => {
                let danger = ui.theme().danger;
                centered(ui, |ui| {
                    ui.text(cpui::t!("doze.unableRestore"))
                        .text_color(danger)
                        .font_bold();
                });
            }
            // Ready / Preparing / Error never route to this window.
            _ => {}
        }

        ui.spacer();

        // -- Bottom: emergency unlock hint -------------------------------------
        // The hint stays put. While the shortcut is held, a thin progress bar
        // floats beneath it as an overlay, so it never shifts the layout when
        // it appears or disappears. The anchor is the hint row's rect from the
        // previous pass: the hint is static and bottom-anchored, so the
        // one-frame lag is invisible — and the bar only shows while the key is
        // actually held, long after the first frame.
        let (_, hint_response) = ui.row().items_center().gap(6).children_with_response(|ui| {
            ui.text(cpui::t!("doze.holdEscHint")).muted().text_sm();
        });
        if let Some(frac) = state
            .esc_hold_frac
            .filter(|_| state.state == SessionState::Locked)
        {
            ui.overlay(cpui::Place::Anchored {
                anchor: hint_response.rect(),
                side: cpui::Side::Bottom,
                align: cpui::Align::Center,
            })
            .style(cpui::Style::default())
            .children(|ui| {
                ui.column().w(160).children(|ui| {
                    ui.progress(frac as f64);
                });
            });
        }

        // Empty scrim: the topmost hit target, so a click cannot reach any
        // widget declared under it (the CPUI dialog-scrim pattern).
        if state.state == SessionState::Locked && pointer_selected(state) {
            ui.overlay(cpui::Place::Fill)
                .style(cpui::Style::default())
                .children(|_| {});
        }
    });
}

/// The pending-start delay display: one large centered countdown number,
/// styled like the locked countdown digits, plus the same bottom ESC hint as
/// the locked view. While ESC is held, the thin progress overlay floats
/// beneath that hint, as in the locked view.
fn render_pending(ui: &mut Ui<'_>, state: &AppState, pending: Duration) {
    // Between the deadline passing and the due handling (up to one ticker
    // interval) the remaining time saturates at zero; keep the number on the
    // 3→2→1 sequence instead of flashing a "0" that never belongs to it.
    let shown = if pending.is_zero() {
        Duration::from_secs(1)
    } else {
        pending
    };
    ui.column().fill().p(32).items_center().children(|ui| {
        ui.spacer();
        let (_, _number) = ui.column().items_center().children_with_response(|ui| {
            ui.text(format_pending_seconds(shown))
                .mono()
                .font_bold()
                .text_size(72);
            // Repaint at refresh rate so the number and the ESC progress
            // bar stay in step, same reasoning as the locked countdown.
            ui.request_repaint();
        });
        ui.spacer();
        // The same bottom ESC hint as the locked view: it tells the user the
        // 3s hold cancels the pending start, and anchors the progress overlay.
        let (_, hint_response) = ui.row().items_center().gap(6).children_with_response(|ui| {
            ui.text(cpui::t!("doze.holdEscHint")).muted().text_sm();
        });
        if let Some(frac) = state.esc_hold_frac {
            ui.overlay(cpui::Place::Anchored {
                anchor: hint_response.rect(),
                side: cpui::Side::Bottom,
                align: cpui::Align::Center,
            })
            .style(cpui::Style::default())
            .children(|ui| {
                ui.column().w(160).children(|ui| {
                    ui.progress(frac as f64);
                });
            });
        }
    });
}

fn render_locked(ui: &mut Ui<'_>, state: &AppState) {
    // Countdown target: live `remaining` while locked, else the planned
    // duration, clamped so a stale remaining never exceeds the plan (F2).
    let remaining = state
        .remaining
        .unwrap_or(state.config.duration)
        .min(state.config.duration);
    let fraction = if state.config.duration.is_zero() {
        0.0
    } else {
        (remaining.as_secs_f32() / state.config.duration.as_secs_f32()).clamp(0.0, 1.0)
    };

    ui.column().items_center().gap(16).children(|ui| {
        ui.text(cpui::t!("doze.timeLeft")).muted().text_sm();
        ui.text(format_remaining(remaining))
            .mono()
            .font_bold()
            .text_size(72);
        // Keep CPUI repainting at refresh rate while locked. Each frame calls
        // `snapshot()` with a fresh `Instant::now()`, so the bar shrinks
        // continuously and stays in step with the countdown digits. Without
        // this the only periodic redraw is the 1 Hz ticker, so the bar jumps
        // in whole-second steps (input events happened to redraw more often).
        // CPUI's own docs name `request_repaint` as the countdown mechanism.
        ui.request_repaint();
        ui.column().w(240).children(|ui| {
            ui.progress(fraction as f64);
        });
        ui.text(cpui::t!("doze.inputsPaused")).font_semibold();

        // Active device strip.
        let active: Vec<DeviceKind> = state
            .devices
            .iter()
            .filter(|result| result.status == DeviceStatus::Active)
            .map(|result| result.device)
            .collect();
        ui.row().items_center().gap(10).children(|ui| {
            if active.is_empty() {
                ui.text(cpui::t!("doze.noPausedDevices")).muted().text_sm();
            } else {
                for (i, device) in active.iter().enumerate() {
                    if i > 0 {
                        ui.text("·").muted();
                    }
                    ui.row().items_center().gap(4).children(|ui| {
                        ui.icon(device_icon(*device)).size(14.0);
                        ui.text(device_string(*device)).muted().text_sm();
                    });
                }
            }
        });
    });
}

/// A centered, full-width row for a single message.
fn centered(ui: &mut Ui<'_>, body: impl FnOnce(&mut Ui<'_>)) {
    ui.row()
        .fill()
        .items_center()
        .justify_center()
        .children(|ui| {
            body(ui);
        });
}

/// Whether a pointer device is part of the active session. CPUI's `Input`
/// reports one unified pointer, so Mouse/Touchpad/Touchscreen are one group.
fn pointer_selected(state: &AppState) -> bool {
    state.devices.iter().any(|result| {
        matches!(
            result.device,
            DeviceKind::Mouse | DeviceKind::Touchpad | DeviceKind::Touchscreen
        )
    })
}

fn device_icon(device: DeviceKind) -> IconName {
    match device {
        DeviceKind::Keyboard => IconName::Keyboard,
        DeviceKind::Mouse => IconName::Mouse,
        DeviceKind::Touchpad => IconName::Tablet,
        DeviceKind::Touchscreen => IconName::Smartphone,
    }
}

fn device_string(device: DeviceKind) -> cpui::i18n::Message<'static> {
    match device {
        DeviceKind::Keyboard => cpui::t!("device.keyboard"),
        DeviceKind::Mouse => cpui::t!("device.mouse"),
        DeviceKind::Touchpad => cpui::t!("device.touchpad"),
        DeviceKind::Touchscreen => cpui::t!("device.touchscreen"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_remaining_zero_is_zero() {
        assert_eq!(format_remaining(Duration::ZERO), "00:00");
    }

    #[test]
    fn format_remaining_under_a_minute() {
        assert_eq!(format_remaining(Duration::from_secs(59)), "00:59");
    }

    #[test]
    fn format_remaining_minutes_seconds() {
        assert_eq!(format_remaining(Duration::from_secs(90)), "01:30");
    }

    #[test]
    fn format_remaining_over_an_hour() {
        assert_eq!(format_remaining(Duration::from_secs(3661)), "61:01");
    }

    #[test]
    fn format_remaining_counts_down_from_the_next_whole_second() {
        // A countdown shows the number it is counting *down from*: 9.99s still
        // reads 00:10, and 0.5s reads 00:01. It reaches 00:00 only at zero, so
        // the digits stay in step with the (exact) progress fraction.
        assert_eq!(format_remaining(Duration::from_millis(9_990)), "00:10");
        assert_eq!(format_remaining(Duration::from_millis(500)), "00:01");
        assert_eq!(format_remaining(Duration::from_millis(90_900)), "01:31");
        assert_eq!(format_remaining(Duration::ZERO), "00:00");
    }

    #[test]
    fn format_pending_seconds_counts_down_in_whole_seconds() {
        // The pending-start delay shows a plain ceil-seconds count: 2.9s
        // still reads 3, and only a true zero reads 0.
        assert_eq!(format_pending_seconds(Duration::from_secs(3)), "3");
        assert_eq!(format_pending_seconds(Duration::from_secs_f64(2.9)), "3");
        assert_eq!(format_pending_seconds(Duration::from_millis(100)), "1");
        assert_eq!(format_pending_seconds(Duration::ZERO), "0");
    }

    #[test]
    fn pointer_selected_tracks_mouse_and_touch_devices() {
        let mut state = AppState::default();
        assert!(!pointer_selected(&state));
        state.devices = vec![inputdoze_core::state_machine::DeviceResult {
            device: DeviceKind::Keyboard,
            status: DeviceStatus::Active,
        }];
        assert!(!pointer_selected(&state));
        state.devices = vec![inputdoze_core::state_machine::DeviceResult {
            device: DeviceKind::Touchpad,
            status: DeviceStatus::Active,
        }];
        assert!(pointer_selected(&state));
    }

    #[allow(dead_code)]
    fn render_guard(ui: &mut Ui<'_>, state: &AppState) {
        doze_view(ui, state);
    }

    #[test]
    fn doze_view_renders_while_esc_hold_is_in_progress() {
        // Smoke test: the held-ESC overlay must render without panicking.
        // (CPUI's offscreen harness skips frames when no font is found, so
        // this mainly pins the state wiring and the overlay declaration.)
        let state = AppState {
            state: SessionState::Locked,
            esc_hold_frac: Some(0.5),
            ..AppState::default()
        };
        cpui::doctest::show(move |ui| doze_view(ui, &state));
    }

    #[test]
    fn doze_view_renders_pending_delay_countdown() {
        // Smoke test: the pending-delay branch must render without panicking,
        // both with and without an ESC hold in progress.
        let state = AppState {
            pending_start_remaining: Some(Duration::from_secs(3)),
            ..AppState::default()
        };
        cpui::doctest::show(move |ui| doze_view(ui, &state));

        let state = AppState {
            pending_start_remaining: Some(Duration::from_secs(3)),
            esc_hold_frac: Some(0.5),
            ..AppState::default()
        };
        cpui::doctest::show(move |ui| doze_view(ui, &state));
    }
}
