//! Settings view (spec §10.3), rendered inside a modal sheet over the main
//! window: a single scrolling page of labelled sections (Permissions, General,
//! Appearance, About).
//!
//! Session fields write a rebuilt [`SessionConfig`] via `on_config`; the
//! UI-only fields (theme, language) write a rebuilt [`Preferences`] via
//! `on_prefs`.

use cpui::{Align, CursorIcon, IconName, Place, Side, Tone, Ui};
use inputdoze_core::controller::SessionConfig;
use inputdoze_storage::preferences::{LanguagePreference, Preferences, ThemePreference};
use std::time::Duration;

/// The project's GitHub repository and issue tracker — the About section's two
/// links. The app layer hands them to the platform opener (system browser).
pub const REPOSITORY_URL: &str = "https://github.com/lete114/inputdoze";
pub const FEEDBACK_URL: &str = "https://github.com/lete114/inputdoze/issues";

/// Renders the Settings sheet content: one scrolling page of labelled sections.
#[allow(clippy::too_many_arguments)]
pub fn settings(
    ui: &mut Ui<'_>,
    config: &SessionConfig,
    prefs: &Preferences,
    permissions_granted: bool,
    permissions_required: bool,
    on_config: &mut dyn FnMut(SessionConfig),
    on_prefs: &mut dyn FnMut(Preferences),
    on_permission: &mut dyn FnMut(),
    on_open_url: &mut dyn FnMut(&'static str),
) {
    let t = ui.theme();
    // Page background (`--bg`), rounded so it follows the sheet panel's corners
    // instead of showing square edges.
    ui.column()
        .fill()
        .bg(t.background)
        .rounded(12)
        .children(|ui| {
            // Dev-only keyboard scrolling (INPUTDOZE_DEV_SCROLL=1): Up/Down
            // arrows step the settings page so layout can be inspected without
            // a mouse wheel. Production builds never read the keys.
            let dev_scroll = std::env::var_os("INPUTDOZE_DEV_SCROLL").is_some();
            let (_, area) = ui.scroll().w_fill().h_fill().children_with_response(|ui| {
                ui.column().w_fill().p(24).gap(20).children(|ui| {
                    section(ui, cpui::t!("settings.permissions"), |ui| {
                        permissions(ui, permissions_granted, permissions_required, on_permission);
                    });
                    section(ui, cpui::t!("settings.general"), |ui| {
                        general(ui, config, on_config);
                    });
                    section(ui, cpui::t!("settings.appearance"), |ui| {
                        appearance(ui, prefs, on_prefs);
                    });
                    section(ui, cpui::t!("settings.about"), |ui| {
                        about(ui, on_open_url);
                    });
                });
            });
            if dev_scroll {
                const STEP: f32 = 60.0;
                let offset = ui.scroll_offset(&area);
                if ui.key_pressed(cpui::Key::Down) {
                    ui.set_scroll_offset(&area, offset + STEP);
                } else if ui.key_pressed(cpui::Key::Up) {
                    ui.set_scroll_offset(&area, (offset - STEP).max(0.0));
                }
            }
        });
}

/// One labelled section: heading plus content grouped in their own column, so
/// the page-level `gap(20)` separates sections instead of every element inside
/// one.
fn section(
    ui: &mut Ui<'_>,
    heading: cpui::i18n::Message<'static>,
    content: impl FnOnce(&mut Ui<'_>),
) {
    ui.column().w_fill().gap(12).children(|ui| {
        section_heading(ui, heading);
        content(ui);
    });
}

/// A bold section heading of the current category.
fn section_heading(ui: &mut Ui<'_>, text: impl std::fmt::Display) {
    ui.heading(text);
}

/// A settings card: surface fill, 1px border, 12px radius, no shadow.
fn card(ui: &mut Ui<'_>, f: impl FnOnce(&mut Ui<'_>)) {
    let t = ui.theme();
    ui.column()
        .w_fill()
        .bg(t.surface)
        .border(1.0, t.border)
        .rounded(12)
        .children(|ui| {
            f(ui);
        });
}

/// A settings row: 13px medium title with a 12px muted note on the left, the
/// control flush right. An empty note renders no second line, so the title
/// centers on the control.
fn setting_row(
    ui: &mut Ui<'_>,
    title: impl std::fmt::Display,
    desc: impl std::fmt::Display,
    control: impl FnOnce(&mut Ui<'_>),
) {
    let desc = desc.to_string();
    ui.row()
        .w_fill()
        .px(14)
        .py(12)
        .items_center()
        .gap(16)
        .children(|ui| {
            ui.column().w_fill().gap(2).children(|ui| {
                ui.text(title).text_size(13).font_medium();
                if !desc.is_empty() {
                    ui.text(desc).text_size(12).muted();
                }
            });
            control(ui);
        });
}

fn general(ui: &mut Ui<'_>, config: &SessionConfig, on_config: &mut dyn FnMut(SessionConfig)) {
    card(ui, |ui| {
        let mut draft_delay = config.start_delay;
        setting_row(
            ui,
            cpui::t!("settings.startDelay"),
            cpui::t!("settings.startDelayDesc"),
            |ui| {
                let changed = ui.segmented(&mut draft_delay).w_fill().children(|group| {
                    group.item(Duration::ZERO, cpui::t!("settings.delayImmediate"));
                    group.item(
                        Duration::from_secs(3),
                        cpui::t!("duration.valueSeconds", value = 3),
                    );
                    group.item(
                        Duration::from_secs(5),
                        cpui::t!("duration.valueSeconds", value = 5),
                    );
                    group.item(
                        Duration::from_secs(10),
                        cpui::t!("duration.valueSeconds", value = 10),
                    );
                });
                if changed {
                    on_config(SessionConfig {
                        start_delay: draft_delay,
                        ..config.clone()
                    });
                }
            },
        );
    });
}

fn appearance(ui: &mut Ui<'_>, prefs: &Preferences, on_prefs: &mut dyn FnMut(Preferences)) {
    card(ui, |ui| {
        let mut draft_theme = prefs.theme;
        setting_row(ui, cpui::t!("settings.theme"), "", |ui| {
            let changed = ui.segmented(&mut draft_theme).w_fill().children(|group| {
                group.item(ThemePreference::System, cpui::t!("theme.system"));
                group.item(ThemePreference::Light, cpui::t!("theme.light"));
                group.item(ThemePreference::Dark, cpui::t!("theme.dark"));
            });
            if changed {
                on_prefs(Preferences {
                    theme: draft_theme,
                    ..prefs.clone()
                });
            }
        });
        ui.separator();
        let mut draft_language = prefs.language;
        setting_row(ui, cpui::t!("settings.language"), "", |ui| {
            let options = [
                (
                    LanguagePreference::FollowSystem,
                    cpui::t!("language.system").to_string(),
                ),
                (
                    LanguagePreference::English,
                    cpui::t!("language.english").to_string(),
                ),
                (
                    LanguagePreference::SimplifiedChinese,
                    cpui::t!("language.chinese").to_string(),
                ),
            ];
            if ui.select(&mut draft_language, &options).changed() {
                on_prefs(Preferences {
                    language: draft_language,
                    ..prefs.clone()
                });
            }
        });
    });
}

fn about(ui: &mut Ui<'_>, on_open_url: &mut dyn FnMut(&'static str)) {
    card(ui, |ui| {
        ui.column().w_fill().px(20).py(24).gap(12).children(|ui| {
            ui.row().items_center().gap(12).children(|ui| {
                let accent = ui.theme().accent;
                ui.column()
                    .w(44)
                    .h(44)
                    .rounded(10)
                    .bg(accent.alpha(0.15))
                    .items_center()
                    .justify_center()
                    .children(|ui| {
                        ui.text("zZ").font_bold().text_size(18).text_color(accent);
                    });
                ui.column().gap(2).children(|ui| {
                    ui.text(cpui::t!("app.title")).text_size(16).font_bold();
                    ui.text(format_args!(
                        "{} · {} · {}",
                        cpui::t!("settings.version"),
                        env!("CARGO_PKG_VERSION"),
                        cpui::t!("app.tagline")
                    ))
                    .text_size(12)
                    .muted();
                });
            });
            ui.text(cpui::t!("settings.aboutDesc"))
                .text_size(12)
                .muted()
                .line_height(18);
            // Repository and feedback open the project's GitHub pages in the
            // system browser; the app layer performs the platform hand-off.
            ui.row().w_fill().gap(8).children(|ui| {
                let repo = ui
                    .button(cpui::t!("settings.repository"))
                    .w_fill()
                    .response();
                if repo.hovered() {
                    ui.set_cursor(CursorIcon::Pointer);
                }
                if repo.clicked() {
                    on_open_url(REPOSITORY_URL);
                }
                let feedback = ui.button(cpui::t!("settings.feedback")).w_fill().response();
                if feedback.hovered() {
                    ui.set_cursor(CursorIcon::Pointer);
                }
                if feedback.clicked() {
                    on_open_url(FEEDBACK_URL);
                }
            });
        });
    });
}

/// Permissions: the interception permission on a card whose whole surface
/// opens the system settings (the chevron on its right edge advertises that).
/// The "?" button floats the platform and boundary notes the moment the
/// pointer rests on it. On platforms with no permission gate there is nothing
/// to grant: the card explains that instead of showing a status, and is not
/// clickable. The grant is re-read when the main window regains focus, so no
/// manual check is needed.
fn permissions(
    ui: &mut Ui<'_>,
    permissions_granted: bool,
    permissions_required: bool,
    on_permission: &mut dyn FnMut(),
) {
    let t = ui.theme();
    // When the platform gates input, the whole card is the click target:
    // clicks on the interactive controls inside (the "?" button) belong to
    // those controls, and everything else — text, badge, chevron — counts as
    // a click on the card.
    let ((), card) = if permissions_required {
        ui.column()
            .w_fill()
            .bg(t.surface)
            .border(1.0, t.border)
            .rounded(12)
            .hover(|s| s.border(1.0, t.border_strong))
            .children_with_response(|ui| {
                permission_row(ui, permissions_granted, true);
            })
    } else {
        // No gate on this platform: an inert card that says so.
        ui.column()
            .w_fill()
            .bg(t.surface)
            .border(1.0, t.border)
            .rounded(12)
            .children_with_response(|ui| {
                permission_row(ui, false, false);
            })
    };
    if permissions_required {
        if card.hovered() {
            ui.set_cursor(CursorIcon::Pointer);
        }
        if card.clicked() {
            on_permission();
        }
    }
}

/// The card's content row: title and description on the left, then the state
/// badge (only when the platform gates input), the "?" help button and the
/// chevron (only when the card opens somewhere).
fn permission_row(ui: &mut Ui<'_>, permissions_granted: bool, permissions_required: bool) {
    let t = ui.theme();
    ui.row()
        .w_fill()
        .px(14)
        .py(12)
        .items_center()
        .gap(10)
        .children(|ui| {
            ui.column().w_fill().gap(2).children(|ui| {
                ui.text(cpui::t!("settings.permTitle"))
                    .text_size(13)
                    .font_medium();
                ui.text(if permissions_required {
                    cpui::t!("settings.permDesc")
                } else {
                    cpui::t!("settings.permNoGate")
                })
                .text_size(12)
                .muted();
            });
            if permissions_required {
                let (label, tone) = if permissions_granted {
                    (cpui::t!("settings.granted"), Tone::Success)
                } else {
                    (cpui::t!("settings.notGranted"), Tone::Warning)
                };
                ui.badge(label).tone(tone);
            }
            // The notes float below the button while the pointer rests
            // on it — no click and no dwell delay, gone when it leaves.
            let help = ui
                .button(cpui::t!("settings.permissionsHelp"))
                .icon(IconName::Help)
                .ghost()
                .small()
                .icon_only()
                .response();
            if help.hovered() {
                ui.overlay(Place::Anchored {
                    anchor: help.rect(),
                    side: Side::Bottom,
                    align: Align::End,
                })
                .w(300)
                .rounded(12)
                .bg(t.surface)
                .border(1.0, t.border)
                .p(12)
                .children(|ui| {
                    ui.text(platform_note()).text_size(12);
                });
            }
            // The chevron says the card opens somewhere; without a gate there
            // is nowhere to open.
            if permissions_required {
                ui.icon(IconName::ChevronRight)
                    .text_color(t.muted_foreground);
            }
        });
}

/// The platform-specific permissions note for global input control.
fn platform_note() -> cpui::i18n::Message<'static> {
    if cfg!(target_os = "macos") {
        cpui::t!("settings.macNote")
    } else {
        cpui::t!("settings.windowsNote")
    }
}

#[allow(dead_code)]
fn render_guard(ui: &mut Ui<'_>) {
    let config = SessionConfig::default();
    let prefs = Preferences::default();
    settings(
        ui,
        &config,
        &prefs,
        false,
        true,
        &mut |_| {},
        &mut |_| {},
        &mut || {},
        &mut |_| {},
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn about_links_point_at_the_project_repository() {
        assert_eq!(
            REPOSITORY_URL, "https://github.com/lete114/inputdoze",
            "the About repository link must be the project's GitHub repository"
        );
        assert_eq!(
            FEEDBACK_URL, "https://github.com/lete114/inputdoze/issues",
            "the feedback link must be the repository's issue tracker"
        );
    }
}
