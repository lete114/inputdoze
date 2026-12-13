//! User preferences and their default values (spec §8).
//!
//! Defaults:
//!
//! | Config         | Default        |
//! |----------------|----------------|
//! | Duration       | 3 minutes      |
//! | Lock view      | Fullscreen     |
//! | Auto unlock    | On (fixed)     |
//! | Start delay    | 3 seconds      |
//! | Theme          | System         |
//! | Language       | Follow system  |

use std::path::PathBuf;
use std::time::Duration;

use inputdoze_core::controller::SessionConfig;
use inputdoze_core::session::LockView;

/// Preferred UI appearance. Kept independent of the UI framework.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemePreference {
    /// Follow the system appearance.
    #[default]
    System,
    Light,
    Dark,
}

/// Language preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LanguagePreference {
    /// Follow the system language.
    #[default]
    FollowSystem,
    English,
    SimplifiedChinese,
}

/// User-facing preferences. All fields have safe defaults.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preferences {
    pub duration: Duration,
    pub lock_view: LockView,
    pub auto_unlock: bool,
    pub theme: ThemePreference,
    pub language: LanguagePreference,
    /// Wait this long after Start is pressed before the doze actually begins.
    pub start_delay: Duration,
    /// Whether the first-run permission onboarding has been completed or
    /// deferred. Once true the app never asks again.
    pub permission_onboarding_done: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            // Mirrors SessionConfig::default(): 3 minutes, Custom-selected.
            duration: Duration::from_secs(180),
            lock_view: LockView::Fullscreen,
            auto_unlock: true,
            theme: ThemePreference::System,
            language: LanguagePreference::FollowSystem,
            start_delay: Duration::from_secs(3),
            permission_onboarding_done: false,
        }
    }
}

impl Preferences {
    /// Default location candidates for the preferences file.
    /// Resolution is finalized with the platform layer.
    pub fn default_path() -> PathBuf {
        let mut dir = dirs_config_dir();
        dir.push("inputdoze");
        dir.push("preferences.toml");
        dir
    }

    /// Bridge from the user-facing, persisted preferences to the core session
    /// configuration (controller ruling R6/R23). Theme and language are UI
    /// concerns and are not part of the core `SessionConfig`.
    pub fn to_session_config(&self) -> SessionConfig {
        SessionConfig {
            duration: self.duration,
            lock_view: self.lock_view,
            // Auto unlock is fixed on: the countdown always releases inputs, so a
            // stale stored `false` cannot disable it (spec: fixed auto unlock).
            auto_unlock: true,
            start_delay: self.start_delay,
        }
    }

    /// Applies the session-scoped fields of `config` onto `self`, leaving the
    /// UI-only fields (`theme`, `language`) untouched
    /// (controller ruling R23). The caller holds the current store, so a
    /// General-section edit mutates the store in place instead of rebuilding it
    /// from defaults.
    pub fn apply_session_config(&mut self, config: &SessionConfig) {
        self.duration = config.duration;
        self.lock_view = config.lock_view;
        self.auto_unlock = config.auto_unlock;
        self.start_delay = config.start_delay;
    }
}

/// Best-effort OS config directory. Returns the current directory as a
/// fallback so the type always has a usable path without platform code.
fn dirs_config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_unlock_is_always_on_regardless_of_stored_preference() {
        // Even a legacy store with auto_unlock=false produces a config with
        // auto_unlock=true: the countdown must always release inputs.
        let prefs = Preferences {
            auto_unlock: false,
            ..Preferences::default()
        };
        assert!(prefs.to_session_config().auto_unlock);
    }

    #[test]
    fn onboarding_flag_defaults_to_false_and_survives_config_roundtrip() {
        let mut prefs = Preferences::default();
        assert!(!prefs.permission_onboarding_done);

        let config = prefs.to_session_config();
        prefs.apply_session_config(&config);
        assert!(!prefs.permission_onboarding_done);
    }
}
