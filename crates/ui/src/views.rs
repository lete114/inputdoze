//! Window dispatcher (controller ruling R18): routes each CPUI window to its
//! view. The main window renders the Dashboard plus the Settings sheet; the
//! `doze` window renders the Doze View.

use cpui::{Side, Ui, Window};

/// CPUI's margin for a side sheet; the panel is asked for slightly less so the
/// cap never trims it.
const SHEET_MARGIN: f32 = 48.0;

use inputdoze_core::controller::ProductCommand;
use inputdoze_storage::preferences::Preferences;

use crate::app_state::AppState;
use crate::dashboard::{CustomDurationState, DeviceSelection, dashboard};
use crate::doze_view::doze_view;
use crate::settings::settings;

/// Routes one frame of `window` to the matching view.
///
/// - `on_cmd` carries product commands from the Dashboard and the
///   Settings session fields (`UpdatePreferences(SessionConfig)`).
/// - `on_settings` opens the Settings sheet (app-layer concern).
/// - `on_prefs` carries UI-only preference changes (theme, language) that the
///   Settings Appearance section produces; the app layer applies and persists
///   them.
/// - `devices` is the Dashboard's device-selection state, owned by the shell.
/// - `on_permission` opens the OS permission settings global input needs.
/// - `on_skip_onboarding` dismisses the first-run permission dialog for good.
/// - `on_open_url` opens an external URL in the system browser (About links).
///
/// Settings is a modal sheet over the main window. It is declared every frame:
/// CPUI shows/hides it from the dialog open state.
#[allow(clippy::too_many_arguments)]
pub fn view(
    ui: &mut Ui<'_>,
    window: Window,
    state: &AppState,
    prefs: &Preferences,
    custom_duration: &mut CustomDurationState,
    devices: &mut DeviceSelection,
    on_cmd: &mut dyn FnMut(ProductCommand),
    on_settings: &mut dyn FnMut(),
    on_permission: &mut dyn FnMut(),
    on_skip_onboarding: &mut dyn FnMut(),
    on_prefs: &mut dyn FnMut(Preferences),
    on_open_url: &mut dyn FnMut(&'static str),
) {
    match window {
        Window::MAIN => {
            dashboard(
                ui,
                state,
                custom_duration,
                devices,
                on_cmd,
                on_settings,
                on_permission,
            );
            // First-run permission dialog, declared every frame: CPUI shows it
            // only while the app shell has it open. Granting counts as the
            // answer; the OS grant is re-read when the window regains focus.
            ui.dialog("onboarding")
                .title(cpui::t!("onboarding.title"))
                .children(|ui| {
                    ui.text(cpui::t!("onboarding.desc"));
                    ui.row().gap(8).children(|ui| {
                        if ui.button(cpui::t!("onboarding.grant")).primary().clicked() {
                            on_permission();
                            ui.close_dialog("onboarding");
                        }
                        if ui.button(cpui::t!("onboarding.skip")).clicked() {
                            on_skip_onboarding();
                            ui.close_dialog("onboarding");
                        }
                    });
                });
            // Settings is a modal sheet over the main window. It is declared
            // every frame: CPUI shows/hides it from the dialog open state.
            settings_sheet(
                ui,
                state,
                prefs,
                on_cmd,
                on_permission,
                on_prefs,
                on_open_url,
            );
        }
        w if w == Window::named("doze") => doze_view(ui, state),
        _ => {}
    }
}

/// The Settings sheet: a modal panel sliding in from the left of the main
/// window. The settings view is unchanged; only its container is this sheet.
#[allow(clippy::too_many_arguments)]
fn settings_sheet(
    ui: &mut Ui<'_>,
    state: &AppState,
    prefs: &Preferences,
    on_cmd: &mut dyn FnMut(ProductCommand),
    on_permission: &mut dyn FnMut(),
    on_prefs: &mut dyn FnMut(Preferences),
    on_open_url: &mut dyn FnMut(&'static str),
) {
    // CPUI caps a side sheet at (window width - SHEET_MARGIN 48px). Ask for a
    // little less than that so the cap never trims the panel. The sheet holds
    // one narrow column of labelled rows, so cap it at 520 instead of the wider
    // former sidebar layout.
    let (window_w, _) = ui.window_size();
    let sheet_w = (window_w - SHEET_MARGIN).clamp(320.0, 520.0);
    let _ = ui
        .sheet("settings")
        .title(cpui::t!("settings.title"))
        .side(Side::Left)
        .size(sheet_w)
        .children(|ui| {
            settings(
                ui,
                &state.config,
                prefs,
                state.permissions_granted,
                state.permissions_required,
                // Session config changes flow through the product pipeline so
                // the controller and storage stay in sync.
                &mut |config| on_cmd(ProductCommand::UpdatePreferences(config)),
                on_prefs,
                on_permission,
                on_open_url,
            );
        });
}
