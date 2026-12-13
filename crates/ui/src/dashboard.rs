//! Dashboard view (spec §10.1): the app's main pane.
//!
//! Visual layout follows the UI prototype:
//! a top bar with the app mark + settings entry, a colored status card,
//! duration / lock-view segmented controls, a device card with icons, status
//! badges and switches, and a full-width primary Start button with the
//! emergency-shortcut hint.
//!
//! Selections are edited in local drafts and persisted by emitting
//! `ProductCommand::UpdatePreferences` when a control changes, so the Dashboard
//! and Settings stay in sync and Start uses the chosen configuration.

use crate::app_state::AppState;
use crate::doze_view::format_remaining;
use crate::theme::{OPACITY_DISABLED, Tokens};
use cpui::{CursorIcon, IconName, Tone, Ui};
use inputdoze_core::controller::{ProductCommand, SessionConfig};
use inputdoze_core::device::DeviceKind;
use inputdoze_core::session::LockView;
use inputdoze_core::state_machine::SessionState;
use std::time::Duration;

/// The built-in doze durations, ascending: 5m, 10m, 30m. Custom is a separate
/// choice, not a preset. Labels live with the controls that render them.
pub(crate) fn duration_options() -> [Duration; 3] {
    [
        Duration::from_secs(300),
        Duration::from_secs(600),
        Duration::from_secs(1800),
    ]
}

/// The primary button's meaning for a frame: Start (with/without a device
/// selection) or one of the two cancel paths, or a fully disabled idle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PrimaryAction {
    Start,
    StartDisabled,
    CancelPreparing,
    CancelLocked,
    Disabled,
}

fn primary_button(
    state: SessionState,
    has_devices: bool,
    permissions_granted: bool,
) -> PrimaryAction {
    match state {
        SessionState::Ready => {
            if has_devices && permissions_granted {
                PrimaryAction::Start
            } else {
                PrimaryAction::StartDisabled
            }
        }
        SessionState::Preparing => PrimaryAction::CancelPreparing,
        SessionState::Locked => PrimaryAction::CancelLocked,
        // Transitional / terminal states: nothing to start or cancel.
        SessionState::Unlocking
        | SessionState::Restored
        | SessionState::Error
        | SessionState::RecoveryFailed => PrimaryAction::Disabled,
    }
}

/// The devices shown on the Dashboard. Touchpad/Touchscreen are hidden:
/// raw-input reports them as unified pointer events indistinguishable from
/// mouse, so they cannot be paused or displayed on their own.
fn dashboard_devices() -> Vec<DeviceKind> {
    vec![DeviceKind::Keyboard, DeviceKind::Mouse]
}

/// Renders the Dashboard into `ui`.
#[allow(clippy::too_many_arguments)]
pub fn dashboard(
    ui: &mut Ui<'_>,
    state: &AppState,
    custom: &mut CustomDurationState,
    devices: &mut DeviceSelection,
    on_cmd: &mut dyn FnMut(ProductCommand),
    on_settings: &mut dyn FnMut(),
    on_permission: &mut dyn FnMut(),
) {
    let mut draft_lock_view = state.config.lock_view;
    // A pending start delay holds the session before it locks: the status slot
    // shows the countdown and the controls stay disabled until it fires or is
    // cancelled.
    let delayed = state.pending_start_remaining.is_some();

    // The window's page background (`--bg`), so the content rows and the
    // title bar sit on the token background rather than the renderer clear.
    let page = ui.theme().background;
    ui.column()
        .fill()
        .bg(page)
        .pt(16)
        .pb(24)
        .px(24)
        .gap(16)
        .children(|ui| {
            // -- Top light row: brand mark + tagline, settings entry -----------
            // No bottom divider; blends into the page padding. The window title
            // bar already shows "InputDoze", so it is not repeated here.
            ui.row().w_fill().h(36).items_center().children(|ui| {
                ui.row().items_center().gap(8).children(|ui| {
                    let accent = ui.theme().accent;
                    ui.column()
                        .w(22)
                        .h(22)
                        .rounded(7)
                        .bg(accent.alpha(0.15))
                        .items_center()
                        .justify_center()
                        .children(|ui| {
                            ui.text("zZ").font_bold().text_sm().text_color(accent);
                        });
                    ui.text(cpui::t!("app.tagline")).muted().text_sm();
                });
                ui.spacer();
                // A real CPUI button, not a painted canvas: the localized
                // "Settings" label stays the accessible name (icon_only hides
                // it visually) and the ghost variant supplies the hover fill,
                // so screen readers and automation tools see a Button node.
                // Hovering it also shows the pointer cursor.
                let gear = ui
                    .button(cpui::t!("settings.title"))
                    .icon(IconName::Gear)
                    .ghost()
                    .icon_only()
                    .tooltip(cpui::t!("settings.title"))
                    .response();
                if gear.hovered() {
                    ui.set_cursor(CursorIcon::Pointer);
                }
                if gear.clicked() {
                    on_settings();
                }
            });

            // -- Status / permission slot ---------------------------------------
            // The pending-start countdown, the permission banner and the Ready
            // status card all occupy the same 64px slot, so the layout does not
            // jump between states.
            if let Some(remaining) = state.pending_start_remaining {
                delay_banner(ui, remaining, on_cmd);
            } else if show_permission_banner(state.state, state.permissions_granted) {
                permission_banner(ui, on_permission);
            } else if status_card(ui, state) {
                // Acknowledging a terminal state (Error/RecoveryFailed/Restored)
                // returns the controller to Ready so the user can retry instead
                // of being stuck behind a disabled Start button.
                on_cmd(ProductCommand::Reset);
            }

            // -- Devices --------------------------------------------------------
            // The rows are a setting: which device inputs a doze should
            // intercept. The switch is that choice and the badge describes
            // it, limited only by what the platform can do. What happens to a
            // device during a session is execution state and is not shown
            // here.
            section_label(ui, cpui::t!("dashboard.devices"));
            ui.column().w_fill().disabled(delayed).children(|ui| {
                ui.card().p(0).gap(0).children(|ui| {
                    for (i, device) in dashboard_devices().into_iter().enumerate() {
                        if i > 0 {
                            ui.separator();
                        }
                        device_row(ui, device, devices);
                    }
                });
            });

            // -- Duration --------------------------------------------------------
            // Full width. The Custom segment keeps a reserved slot on the right
            // for the number + unit input, so the row height never changes when
            // Custom is selected.
            ui.column()
                .w_fill()
                .gap(16)
                .disabled(delayed)
                .children(|ui| {
                    section_label(ui, cpui::t!("dashboard.duration"));
                    let current = custom.choice;
                    let mut draft = current;
                    ui.row().w_fill().items_center().gap(8).children(|ui| {
                        let changed = ui.segmented(&mut draft).w_fill().children(|group| {
                            group.item(DurChoice::S300, cpui::t!("duration.fiveMinutesShort"));
                            group.item(DurChoice::S600, cpui::t!("duration.tenMinutesShort"));
                            group.item(DurChoice::S1800, cpui::t!("duration.thirtyMinutesShort"));
                            group.item(DurChoice::Custom, cpui::t!("dashboard.custom"));
                        });
                        if changed && draft != current {
                            custom.choice = draft;
                            let new_duration = match draft {
                                // Re-selecting Custom restores the last custom value.
                                DurChoice::Custom => custom.last_custom,
                                other => other.duration().unwrap_or(state.config.duration),
                            };
                            on_cmd(ProductCommand::UpdatePreferences(SessionConfig {
                                duration: new_duration,
                                ..state.config.clone()
                            }));
                        }
                        // Reserved slot: only the Custom choice shows the number
                        // field and the unit dropdown here (same height as presets).
                        // Unit + typed value are app-owned state, so the value is
                        // never recomputed from the total and cannot flip units.
                        if current == DurChoice::Custom {
                            let unit = custom.unit;
                            let mut text = unit.display_value(custom.last_custom).to_string();
                            let typed = ui.text_input(&mut text).w(52).changed();
                            let options = [
                                (DurUnit::Seconds, cpui::t!("dashboard.unitSeconds")),
                                (DurUnit::Minutes, cpui::t!("dashboard.unitMinutes")),
                                (DurUnit::Hours, cpui::t!("dashboard.unitHours")),
                            ];
                            let mut sel = unit;
                            let unit_changed = ui.select(&mut sel, &options).w(120).changed();
                            if unit_changed {
                                custom.unit = sel;
                            }
                            if typed || unit_changed {
                                // At most three digits, clamped to the unit's range.
                                let digits: String =
                                    text.chars().filter(char::is_ascii_digit).take(3).collect();
                                let raw = digits.parse::<u32>().unwrap_or(0);
                                let secs = DurUnit::seconds_of(raw, sel);
                                custom.last_custom = secs;
                                on_cmd(ProductCommand::UpdatePreferences(SessionConfig {
                                    duration: secs,
                                    ..state.config.clone()
                                }));
                            }
                        } else {
                            // Keep the reserved slot empty so nothing shifts.
                            // The row's gap(8) already separates this slot from
                            // the segmented; the Custom group only adds 52 + 8
                            // + 120 (number field, gap, unit dropdown) = 180.
                            ui.column().w(180);
                        }
                    });
                });

            // -- Lock view -------------------------------------------------------
            // Its own full-width row below the duration presets.
            ui.column()
                .w_fill()
                .gap(16)
                .disabled(delayed)
                .children(|ui| {
                    section_label(ui, cpui::t!("dashboard.lockView"));
                    let changed = ui
                        .segmented(&mut draft_lock_view)
                        .w_fill()
                        .children(|group| {
                            group.item(LockView::Fullscreen, cpui::t!("lockView.fullscreen"));
                            group.item(LockView::Window, cpui::t!("lockView.window"));
                        });
                    if changed {
                        on_cmd(ProductCommand::UpdatePreferences(SessionConfig {
                            lock_view: draft_lock_view,
                            ..state.config.clone()
                        }));
                    }
                });

            // -- Primary action -------------------------------------------------
            ui.column().w_fill().items_center().gap(14).children(|ui| {
                let action =
                    primary_button(state.state, !devices.is_empty(), state.permissions_granted);
                let cancelling = matches!(
                    action,
                    PrimaryAction::CancelPreparing | PrimaryAction::CancelLocked
                );
                let disabled = delayed
                    || matches!(
                        action,
                        PrimaryAction::StartDisabled | PrimaryAction::Disabled
                    );
                let label = if cancelling {
                    cpui::t!("dashboard.cancel")
                } else {
                    cpui::t!("dashboard.start")
                };
                if ui
                    .button(label)
                    .primary()
                    .large()
                    .w_fill()
                    .disabled(disabled)
                    .clicked()
                {
                    match action {
                        PrimaryAction::Start => on_cmd(ProductCommand::StartDoze {
                            devices: devices.enabled_devices(),
                        }),
                        PrimaryAction::CancelPreparing => on_cmd(ProductCommand::CancelPreparation),
                        PrimaryAction::CancelLocked => on_cmd(ProductCommand::RequestUnlock),
                        PrimaryAction::StartDisabled | PrimaryAction::Disabled => {}
                    }
                }
                ui.row().items_center().gap(6).children(|ui| {
                    ui.text(cpui::t!("dashboard.emergency")).muted().text_sm();
                    ui.text(cpui::t!("dashboard.holdEsc"))
                        .text_sm()
                        .font_semibold();
                });
            });
        });
}

fn section_label(ui: &mut Ui<'_>, text: impl std::fmt::Display) {
    ui.text(text).muted().text_sm().font_semibold();
}

/// Whether the permission banner takes the status-card slot: only while idle.
/// During an active session the status card keeps showing the session state.
fn show_permission_banner(state: SessionState, permissions_granted: bool) -> bool {
    !permissions_granted && state == SessionState::Ready
}

/// A compact permission banner with the same 64px height and icon-chip layout
/// as the status card. It replaces the Ready card while the OS gate is closed,
/// so granting permissions never changes the Dashboard's height.
fn permission_banner(ui: &mut Ui<'_>, on_permission: &mut dyn FnMut()) {
    let t = ui.theme();
    let tokens = if t.is_dark() {
        Tokens::dark()
    } else {
        Tokens::light()
    };
    ui.column()
        .w_fill()
        .h(64)
        .rounded(12)
        .bg(tokens.warning_tint)
        .border(1.0, tokens.warning)
        .p(14)
        .children(|ui| {
            ui.row()
                .w_fill()
                .h_fill()
                .items_center()
                .gap(12)
                .children(|ui| {
                    ui.column()
                        .w(36)
                        .h(36)
                        .rounded(8)
                        .bg(t.surface)
                        .border(1.0, t.border)
                        .items_center()
                        .justify_center()
                        .children(|ui| {
                            ui.icon(IconName::Warning).text_color(tokens.warning);
                        });
                    ui.column().w_fill().gap(2).children(|ui| {
                        ui.text(cpui::t!("guide.title"))
                            .font_semibold()
                            .text_size(14);
                        let desc = cpui::t!("guide.desc").to_string();
                        ui.text(desc.clone())
                            .muted()
                            .text_sm()
                            .truncate()
                            .tooltip(desc);
                    });
                    if ui
                        .button(cpui::t!("guide.grant"))
                        .primary()
                        .small()
                        .clicked()
                    {
                        on_permission();
                    }
                });
        });
}

/// A 64px accent banner shown while a pending start waits out its delay:
/// the remaining seconds and a Cancel button. Same slot and height as the
/// permission banner and the Ready status card, so the layout never jumps.
fn delay_banner(
    ui: &mut Ui<'_>,
    remaining: std::time::Duration,
    on_cmd: &mut dyn FnMut(ProductCommand),
) {
    let t = ui.theme();
    let tokens = if t.is_dark() {
        Tokens::dark()
    } else {
        Tokens::light()
    };
    // Ceil so the countdown reads 3…1 rather than flickering to 0 early.
    let secs = remaining.as_secs() + u64::from(remaining.subsec_nanos() != 0);
    ui.column()
        .w_fill()
        .h(64)
        .rounded(12)
        .bg(tokens.primary_tint)
        .border(1.0, t.accent)
        .p(14)
        .children(|ui| {
            ui.row()
                .w_fill()
                .h_fill()
                .items_center()
                .gap(12)
                .children(|ui| {
                    ui.column()
                        .w(36)
                        .h(36)
                        .rounded(8)
                        .bg(t.surface)
                        .border(1.0, t.border)
                        .items_center()
                        .justify_center()
                        .children(|ui| {
                            ui.icon(IconName::Timer).text_color(t.accent);
                        });
                    ui.text(cpui::t!("dashboard.delaying", value = secs))
                        .font_semibold()
                        .text_size(14);
                    ui.spacer();
                    if ui
                        .button(cpui::t!("dashboard.cancelStart"))
                        .small()
                        .clicked()
                    {
                        on_cmd(ProductCommand::CancelPendingStart);
                    }
                });
        });
}

/// A status card spanning the full row: an icon chip, a title and a short
/// description. Ready stays a neutral surface card (as in the prototype); the
/// other states use their semantic tint and border.
fn status_card(ui: &mut Ui<'_>, state: &AppState) -> bool {
    let t = ui.theme();
    let tokens = if t.is_dark() {
        Tokens::dark()
    } else {
        Tokens::light()
    };
    // (icon, icon color, card background, card border, title, description,
    //  right-hand action) — exactly the prototype's state table.
    let (icon, icon_color, bg, border, title, desc, action): (
        IconName,
        cpui::Color,
        cpui::Color,
        cpui::Color,
        String,
        String,
        Option<StatusAction>,
    ) = match state.state {
        SessionState::Ready => (
            IconName::Success,
            tokens.success,
            t.surface,
            t.border,
            cpui::t!("status.readyHint").to_string(),
            cpui::t!("status.readyDesc").to_string(),
            None,
        ),
        SessionState::Preparing => (
            IconName::Timer,
            tokens.warning,
            tokens.warning_tint,
            tokens.warning,
            cpui::t!("status.preparing").to_string(),
            cpui::t!("status.preparingDesc").to_string(),
            None,
        ),
        SessionState::Locked => {
            let time = match state.remaining {
                Some(remaining) => format_remaining(remaining),
                None => format_remaining(Duration::ZERO),
            };
            (
                IconName::Timer,
                t.accent,
                tokens.primary_tint,
                t.accent,
                cpui::t!("status.lockedTitle").to_string(),
                cpui::t!("status.lockedDesc", time = time).to_string(),
                None,
            )
        }
        SessionState::Unlocking => (
            IconName::Timer,
            tokens.warning,
            tokens.warning_tint,
            tokens.warning,
            cpui::t!("status.unlocking").to_string(),
            cpui::t!("doze.restoring").to_string(),
            None,
        ),
        SessionState::Restored => (
            IconName::Success,
            tokens.success,
            tokens.success_tint,
            tokens.success,
            cpui::t!("status.restoredTitle").to_string(),
            cpui::t!("status.restoredDesc").to_string(),
            Some(StatusAction::Dismiss),
        ),
        SessionState::Error => (
            IconName::Error,
            tokens.error,
            tokens.error_tint,
            tokens.error,
            cpui::t!("status.errorTitle").to_string(),
            cpui::t!("status.errorDesc").to_string(),
            status_action_for(state.state),
        ),
        SessionState::RecoveryFailed => (
            IconName::Error,
            tokens.error,
            tokens.error_tint,
            tokens.error,
            cpui::t!("status.recoveryTitle").to_string(),
            cpui::t!("status.recoveryDesc").to_string(),
            status_action_for(state.state),
        ),
    };

    let mut clicked = None;
    let mut dismiss = false;
    ui.column()
        .w_fill()
        .rounded(12)
        .bg(bg)
        .border(1.0, border)
        .p(14)
        .children(|ui| {
            ui.row().w_fill().items_center().gap(12).children(|ui| {
                // 36px chip on the surface with a neutral border; the icon
                // carries the state color, as in the prototype.
                ui.column()
                    .w(36)
                    .h(36)
                    .rounded(8)
                    .bg(t.surface)
                    .border(1.0, t.border)
                    .items_center()
                    .justify_center()
                    .children(|ui| {
                        ui.icon(icon).text_color(icon_color);
                    });
                // Title over a one-line description (`text-xs truncate`).
                ui.column().w_fill().gap(2).children(|ui| {
                    ui.text(title).font_semibold().text_size(14);
                    ui.text(desc.clone())
                        .muted()
                        .text_sm()
                        .truncate()
                        .tooltip(desc);
                });
                if let Some(action) = action {
                    ui.row().children(|ui| {
                        if status_action(ui, action) {
                            clicked = Some(action);
                        }
                    });
                }
            });
        });
    // The only status action is acknowledging a finished recovery.
    if clicked == Some(StatusAction::Dismiss) {
        dismiss = true;
    }
    dismiss
}

/// Terminal failure states offer a Dismiss action so the user can acknowledge
/// and return to Ready (via ProductCommand::Reset) instead of being stuck.
fn status_action_for(state: SessionState) -> Option<StatusAction> {
    match state {
        SessionState::Restored | SessionState::Error | SessionState::RecoveryFailed => {
            Some(StatusAction::Dismiss)
        }
        _ => None,
    }
}

/// The optional right-hand button on a status card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StatusAction {
    /// Acknowledge the state and go back to Ready.
    Dismiss,
}

/// Draws a status card action; returns whether it was clicked.
fn status_action(ui: &mut Ui<'_>, action: StatusAction) -> bool {
    match action {
        StatusAction::Dismiss => ui
            .button(cpui::t!("status.dismiss"))
            .small()
            .ghost()
            .clicked(),
    }
}

/// One device row: the icon and name, a badge for whether this device's input
/// can be and is set to be intercepted, and the switch that chooses it.
///
/// A device that cannot be intercepted has its whole row faded to the design
/// tokens' `opacity.disabled`, as in the prototype, so it is told apart by more
/// than the badge.
fn device_row(ui: &mut Ui<'_>, device: DeviceKind, selected: &mut DeviceSelection) {
    let state = device_row_state(device, selected);
    let selectable = matches!(state, DeviceRowState::Active | DeviceRowState::Available);
    let mut on = state == DeviceRowState::Active;
    let mut changed = false;
    // `style` replaces the row's style, so it carries the row's layout too.
    let row = cpui::Style::row().w_fill().h(44).pl(14).pr(14).gap(10);
    let row = if selectable {
        row
    } else {
        row.opacity(OPACITY_DISABLED)
    };
    ui.row().style(row).children(|ui| {
        crate::device_icons::device_icon(ui, device, ui.theme().muted_foreground);
        ui.text(device_string(device));
        ui.spacer();
        device_badge(ui, state);
        let response = ui.switch(&mut on, "").disabled(!selectable);
        changed = response.changed();
    });
    if changed && selectable {
        selected.set(device, on);
    }
}

/// The badge for one device row. Each state has its own wording and color, so
/// a blocked device is spelled out and not only greyed.
pub(crate) fn device_badge(ui: &mut Ui<'_>, state: DeviceRowState) {
    let (label, tone) = match state {
        DeviceRowState::Unsupported => (cpui::t!("deviceStatus.unsupported"), Tone::Neutral),
        DeviceRowState::PermissionRequired => {
            (cpui::t!("deviceStatus.permissionRequired"), Tone::Warning)
        }
        DeviceRowState::Active => (cpui::t!("deviceStatus.active"), Tone::Success),
        // Available (not selected) is tinted with the accent, so it does not
        // read as the grey "unsupported".
        DeviceRowState::Available => (cpui::t!("deviceStatus.available"), Tone::Accent),
    };
    ui.badge(label).tone(tone);
}

/// The duration segments: the three presets plus a Custom entry. Public so it
/// can be held as the `CustomDurationState::choice` field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DurChoice {
    S300,
    S600,
    S1800,
    Custom,
}

impl DurChoice {
    fn from_duration(d: Duration) -> Self {
        match d.as_secs() {
            300 => Self::S300,
            600 => Self::S600,
            1800 => Self::S1800,
            _ => Self::Custom,
        }
    }

    fn duration(self) -> Option<Duration> {
        Some(match self {
            Self::S300 => Duration::from_secs(300),
            Self::S600 => Duration::from_secs(600),
            Self::S1800 => Duration::from_secs(1800),
            Self::Custom => return None,
        })
    }
}

/// The Custom duration unit: seconds, minutes, or hours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DurUnit {
    #[default]
    Seconds,
    Minutes,
    Hours,
}

impl DurUnit {
    /// The value to show for `total` seconds under this unit (at least 1).
    fn display_value(self, total: Duration) -> u32 {
        let secs = total.as_secs();
        let v = match self {
            DurUnit::Seconds => secs,
            DurUnit::Minutes => (secs / 60).max(1),
            DurUnit::Hours => (secs / 3600).max(1),
        };
        v.min(u64::from(self.max_value())) as u32
    }

    /// Largest value accepted in this unit. Seconds/minutes go to 999 (three
    /// digits); hours stop at 24 to keep the total within a day.
    fn max_value(self) -> u32 {
        match self {
            DurUnit::Seconds | DurUnit::Minutes => 999,
            DurUnit::Hours => 24,
        }
    }

    /// Seconds for `value` under `unit`, clamped so the total stays 1s..=24h.
    /// Only zero is clamped up — there is no product rule requiring a 5s floor.
    fn seconds_of(value: u32, unit: DurUnit) -> Duration {
        let secs = match unit {
            DurUnit::Seconds => u64::from(value),
            DurUnit::Minutes => u64::from(value) * 60,
            DurUnit::Hours => u64::from(value) * 3600,
        };
        Duration::from_secs(secs.clamp(1, 24 * 3600))
    }
}

/// What a device row can show. The variants are in order of precedence: a
/// device that cannot be intercepted is Unsupported whatever else is true,
/// then one that is waiting on a permission, then the two states the switch
/// chooses between.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceRowState {
    /// This platform cannot intercept the device's input. The switch
    /// is off and cannot be turned on.
    Unsupported,
    /// A system permission is needed before the device can be intercepted. The
    /// switch is off and cannot be turned on.
    PermissionRequired,
    /// The device's input is set to be intercepted.
    Active,
    /// The device can be intercepted but is not selected.
    Available,
}

/// Which device inputs a doze should pause, chosen on the Dashboard.
///
/// Passed to `StartDoze` as the session's device list: keyboard selection
/// gates the display-only pause, pointer selection gates the full-window
/// scrim that swallows clicks. Not persisted; resets to "all on" at start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceSelection {
    enabled: [bool; DeviceKind::ALL.len()],
}

impl Default for DeviceSelection {
    fn default() -> Self {
        // Interception pauses keyboard and mouse system-wide, so both start on.
        // Touchpad/touchscreen are hidden: raw-input reports them as pointer
        // events indistinguishable from mouse.
        let mut enabled = [false; DeviceKind::ALL.len()];
        enabled[index_of(DeviceKind::Keyboard)] = true;
        enabled[index_of(DeviceKind::Mouse)] = true;
        Self { enabled }
    }
}

impl DeviceSelection {
    /// Whether the device is selected for interception.
    pub fn is_enabled(&self, device: DeviceKind) -> bool {
        self.enabled[index_of(device)]
    }

    /// Selects or deselects a device.
    pub fn set(&mut self, device: DeviceKind, on: bool) {
        self.enabled[index_of(device)] = on;
    }

    /// The selected devices, in `DeviceKind::ALL` order. These are the devices
    /// a doze actually pauses; an empty list means nothing to pause.
    pub fn enabled_devices(&self) -> Vec<DeviceKind> {
        DeviceKind::ALL
            .into_iter()
            .filter(|device| self.is_enabled(*device))
            .collect()
    }

    /// Whether no device is selected for interception.
    pub fn is_empty(&self) -> bool {
        self.enabled.iter().all(|on| !on)
    }
}

/// Whether `device` can be paused, per the capability registry. raw-input can
/// pause keyboard and mouse, but cannot distinguish touchpad/touchscreen from
/// mouse events. Capability is never inferred from hardware detection, which
/// misreports across machines.
fn interception_support(device: DeviceKind) -> DeviceRowState {
    match device {
        DeviceKind::Keyboard | DeviceKind::Mouse => DeviceRowState::Available,
        _ => DeviceRowState::Unsupported,
    }
}

/// What a device row shows, given what interception can do and the switch.
pub(crate) fn device_row_state(device: DeviceKind, selected: &DeviceSelection) -> DeviceRowState {
    match interception_support(device) {
        // A blocked device stays blocked whatever the switch says.
        blocked @ (DeviceRowState::Unsupported | DeviceRowState::PermissionRequired) => blocked,
        DeviceRowState::Active | DeviceRowState::Available => {
            if selected.is_enabled(device) {
                DeviceRowState::Active
            } else {
                DeviceRowState::Available
            }
        }
    }
}
/// Position of `device` in [`DeviceKind::ALL`].
fn index_of(device: DeviceKind) -> usize {
    DeviceKind::ALL
        .iter()
        .position(|&d| d == device)
        .unwrap_or(0)
}

/// App-owned Custom duration UI state, kept across frames (dashboard ruling):
/// the selected unit (default seconds) and the last custom value in seconds, so
/// re-entering Custom restores what the user last typed even when it equals a
/// preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CustomDurationState {
    pub unit: DurUnit,
    pub last_custom: Duration,
    /// Which segment is selected. Owned here, not re-derived from the
    /// resulting duration: a custom value that equals a preset must keep
    /// Custom selected instead of snapping back to the preset.
    pub choice: DurChoice,
}

impl Default for CustomDurationState {
    fn default() -> Self {
        Self {
            unit: DurUnit::Seconds,
            last_custom: Duration::from_secs(180),
            choice: DurChoice::Custom,
        }
    }
}

impl CustomDurationState {
    /// Seeds the state from a stored duration: remember a custom value as the
    /// last one, and select whichever segment the duration represents.
    pub fn from_prefs(duration: Duration) -> Self {
        let is_preset = is_preset_duration(duration);
        let last_custom = if is_preset {
            Self::default().last_custom
        } else {
            duration
        };
        // A custom value that is a whole number of minutes reads in minutes
        // (3 min, not 180 s); everything else stays in seconds.
        let unit =
            if !is_preset && duration.as_secs() >= 60 && duration.as_secs().is_multiple_of(60) {
                DurUnit::Minutes
            } else {
                DurUnit::Seconds
            };
        Self {
            unit,
            last_custom,
            choice: DurChoice::from_duration(duration),
        }
    }
}

/// Whether `duration` equals one of the built-in presets.
pub fn is_preset_duration(duration: Duration) -> bool {
    duration_options().contains(&duration)
}

/// Translated label for a device kind.
/// Device name in the current language.
pub(crate) fn device_string(device: DeviceKind) -> cpui::i18n::Message<'static> {
    use DeviceKind::*;
    match device {
        Keyboard => cpui::t!("device.keyboard"),
        Mouse => cpui::t!("device.mouse"),
        Touchpad => cpui::t!("device.touchpad"),
        Touchscreen => cpui::t!("device.touchscreen"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inputdoze_core::controller::SessionConfig;

    #[test]
    fn dashboard_lists_only_keyboard_and_mouse() {
        assert_eq!(
            dashboard_devices(),
            vec![DeviceKind::Keyboard, DeviceKind::Mouse]
        );
    }

    #[test]
    fn duration_options_are_ordered_and_correct() {
        let options = duration_options();
        assert_eq!(options.len(), 3);
        let values: Vec<u64> = options.iter().map(|d| d.as_secs()).collect();
        assert_eq!(values, vec![300, 600, 1800]);
        assert!(values.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn default_app_state_is_ready() {
        let default = AppState::default();
        assert_eq!(default.state, SessionState::Ready);
        assert_eq!(default.remaining, None);
        assert!(default.devices.is_empty());
        assert_eq!(default.config, SessionConfig::default());
    }

    #[test]
    fn custom_duration_units_convert_and_clamp() {
        // Entered values stay in their chosen unit (never auto-flip to hours).
        assert_eq!(
            DurUnit::seconds_of(999, DurUnit::Seconds),
            Duration::from_secs(999)
        );
        assert_eq!(
            DurUnit::seconds_of(999, DurUnit::Minutes),
            Duration::from_secs(999 * 60)
        );
        // Hours cap at 24h; seconds/minutes cap at 999*unit.
        assert_eq!(
            DurUnit::seconds_of(999, DurUnit::Hours),
            Duration::from_secs(24 * 3600),
            "hours are clamped to a single day"
        );
        // A custom duration may be as short as one second; only a zero-length
        // session is rejected (there is nothing to count down).
        assert_eq!(
            DurUnit::seconds_of(1, DurUnit::Seconds),
            Duration::from_secs(1)
        );
        assert_eq!(
            DurUnit::seconds_of(0, DurUnit::Seconds),
            Duration::from_secs(1),
            "zero is clamped up to one second"
        );
        // display_value echoes the stored seconds back in the chosen unit.
        assert_eq!(
            DurUnit::Seconds.display_value(Duration::from_secs(999)),
            999
        );
        assert_eq!(DurUnit::Minutes.display_value(Duration::from_secs(600)), 10);
        assert_eq!(DurUnit::Hours.display_value(Duration::from_secs(7200)), 2);
    }

    #[test]
    fn default_selection_includes_keyboard_and_mouse() {
        let devices = DeviceSelection::default();
        assert!(devices.is_enabled(DeviceKind::Keyboard));
        assert!(devices.is_enabled(DeviceKind::Mouse));
        assert_eq!(
            devices.enabled_devices(),
            vec![DeviceKind::Keyboard, DeviceKind::Mouse]
        );
    }

    #[test]
    fn start_disabled_while_permission_missing() {
        assert_eq!(
            primary_button(SessionState::Ready, true, false),
            PrimaryAction::StartDisabled
        );
        assert_eq!(
            primary_button(SessionState::Ready, true, true),
            PrimaryAction::Start
        );
    }

    #[test]
    fn permission_banner_takes_the_idle_status_slot_only() {
        assert!(show_permission_banner(SessionState::Ready, false));
        assert!(!show_permission_banner(SessionState::Ready, true));
        assert!(!show_permission_banner(SessionState::Locked, false));
        assert!(!show_permission_banner(SessionState::Preparing, false));
    }

    #[test]
    fn keyboard_and_mouse_are_pausable_but_touch_is_not() {
        for device in [DeviceKind::Keyboard, DeviceKind::Mouse] {
            assert_eq!(
                interception_support(device),
                DeviceRowState::Available,
                "{device:?} is pausable through raw-input"
            );
        }
        for device in [DeviceKind::Touchpad, DeviceKind::Touchscreen] {
            assert_eq!(
                interception_support(device),
                DeviceRowState::Unsupported,
                "{device:?} cannot be distinguished from mouse in raw-input"
            );
        }
    }

    #[test]
    fn keyboard_toggles_between_active_and_available() {
        let mut selected = DeviceSelection::default();
        assert_eq!(
            device_row_state(DeviceKind::Keyboard, &selected),
            DeviceRowState::Active
        );
        selected.set(DeviceKind::Keyboard, false);
        assert_eq!(
            device_row_state(DeviceKind::Keyboard, &selected),
            DeviceRowState::Available
        );
    }

    #[test]
    fn primary_button_switches_between_start_and_cancel() {
        use inputdoze_core::state_machine::SessionState;
        assert_eq!(
            primary_button(SessionState::Ready, true, true),
            PrimaryAction::Start
        );
        assert_eq!(
            primary_button(SessionState::Ready, false, true),
            PrimaryAction::StartDisabled
        );
        assert_eq!(
            primary_button(SessionState::Preparing, true, true),
            PrimaryAction::CancelPreparing
        );
        assert_eq!(
            primary_button(SessionState::Locked, true, true),
            PrimaryAction::CancelLocked
        );
        assert_eq!(
            primary_button(SessionState::Unlocking, true, true),
            PrimaryAction::Disabled
        );
        assert_eq!(
            primary_button(SessionState::RecoveryFailed, true, true),
            PrimaryAction::Disabled
        );
    }

    #[test]
    fn terminal_states_offer_dismiss_to_recover() {
        assert_eq!(
            status_action_for(SessionState::Error),
            Some(StatusAction::Dismiss)
        );
        assert_eq!(
            status_action_for(SessionState::RecoveryFailed),
            Some(StatusAction::Dismiss)
        );
        assert_eq!(
            status_action_for(SessionState::Restored),
            Some(StatusAction::Dismiss)
        );
        assert_eq!(status_action_for(SessionState::Ready), None);
        assert_eq!(status_action_for(SessionState::Locked), None);
    }

    #[test]
    fn custom_selection_survives_a_value_that_equals_a_preset() {
        // A custom 5-minute value equals the 5-min preset. The selected
        // segment must stay Custom: if it is re-derived from the duration it
        // snaps back to the preset and Custom can never be selected again.
        let mut custom = CustomDurationState::from_prefs(Duration::from_secs(300));
        assert_eq!(custom.choice, DurChoice::S300);
        custom.choice = DurChoice::Custom;
        custom.last_custom = Duration::from_secs(300);
        assert_eq!(
            custom.choice,
            DurChoice::Custom,
            "Custom stays selected even when the value equals a preset"
        );
    }

    #[test]
    fn from_prefs_marks_a_preset_duration_as_that_preset() {
        assert_eq!(
            CustomDurationState::from_prefs(Duration::from_secs(600)).choice,
            DurChoice::S600
        );
        assert_eq!(
            CustomDurationState::from_prefs(Duration::from_secs(90)).choice,
            DurChoice::Custom
        );
    }

    #[test]
    fn product_default_is_custom_three_minutes() {
        // The product default duration is 3 minutes: not a preset, so the
        // Custom segment selects itself, and a whole-minute value reads in
        // minutes (3), not seconds (180).
        let custom = CustomDurationState::from_prefs(Duration::from_secs(180));
        assert_eq!(custom.choice, DurChoice::Custom);
        assert_eq!(custom.unit, DurUnit::Minutes);
        assert_eq!(custom.last_custom, Duration::from_secs(180));
        assert_eq!(custom.unit.display_value(custom.last_custom), 3);
    }

    #[test]
    fn default_custom_state_matches_the_product_default() {
        let custom = CustomDurationState::default();
        assert_eq!(custom.choice, DurChoice::Custom);
        assert_eq!(custom.last_custom, Duration::from_secs(180));
    }

    #[test]
    fn device_selection_remembers_each_switch() {
        let mut selected = DeviceSelection::default();
        selected.set(DeviceKind::Keyboard, false);
        assert!(!selected.is_enabled(DeviceKind::Keyboard));
        selected.set(DeviceKind::Keyboard, true);
        assert!(selected.is_enabled(DeviceKind::Keyboard));
    }

    #[test]
    fn enabled_devices_lists_only_selected_devices() {
        let mut selected = DeviceSelection::default();
        selected.set(DeviceKind::Keyboard, false);
        assert_eq!(selected.enabled_devices(), vec![DeviceKind::Mouse]);
        selected.set(DeviceKind::Mouse, false);
        assert!(selected.enabled_devices().is_empty());
        selected.set(DeviceKind::Keyboard, true);
        assert_eq!(selected.enabled_devices(), vec![DeviceKind::Keyboard]);
    }

    #[test]
    fn empty_device_selection_has_no_enabled_devices() {
        let mut selected = DeviceSelection::default();
        for device in DeviceKind::ALL {
            selected.set(device, false);
        }
        assert!(selected.is_empty());
        assert!(selected.enabled_devices().is_empty());
    }

    #[allow(dead_code)]
    fn render_guard(ui: &mut Ui<'_>, state: &AppState) {
        let mut cmd: Vec<ProductCommand> = Vec::new();
        let mut custom = CustomDurationState::default();
        let mut devices = DeviceSelection::default();
        dashboard(
            ui,
            state,
            &mut custom,
            &mut devices,
            &mut |c| cmd.push(c),
            &mut || {},
            &mut || {},
        );
    }
}
