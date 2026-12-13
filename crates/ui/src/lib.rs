//! InputDoze UI built on CPUI.
//!
//! Layering mirrors the spec (crates/ui): Dashboard, Settings, Doze View,
//! reusable components, theme, and localization. The UI talks to `core`
//! through product commands and state subscriptions; it never calls the
//! platform input implementation directly.

pub mod app_state;
pub mod dashboard;
pub mod device_icons;
pub mod doze_view;
pub mod settings;
pub mod theme;
pub mod translations;
pub mod views;
