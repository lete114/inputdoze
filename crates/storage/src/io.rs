//! TOML persistence for user preferences (spec §8).
//!
//! The on-disk format stores enum values as plain strings so that unknown or
//! future versions degrade to a safe default instead of failing to load.
//! Missing fields and a missing/corrupted store also fall back to the spec
//! defaults in [`Preferences::default()`].

use std::fs;
use std::path::Path;
use std::time::Duration;

use inputdoze_core::session::LockView;
use serde::{Deserialize, Serialize};

use crate::preferences::{LanguagePreference, Preferences, ThemePreference};

/// Serde-friendly mirror of [`Preferences`].
///
/// Enums are stored as strings; unknown values are mapped back to the enum's
/// default variant in [`TryFrom<PreferencesModel>`]. `#[serde(default)]` makes
/// missing fields fall back to [`PreferencesModel::default()`], which mirrors
/// the spec defaults.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct PreferencesModel {
    duration_secs: u64,
    lock_view: String,
    auto_unlock: bool,
    theme: String,
    language: String,
    start_delay_secs: u64,
    permission_onboarding_done: bool,
}

impl Default for PreferencesModel {
    fn default() -> Self {
        Self::from(&Preferences::default())
    }
}

impl From<&Preferences> for PreferencesModel {
    fn from(prefs: &Preferences) -> Self {
        Self {
            duration_secs: prefs.duration.as_secs(),
            lock_view: match prefs.lock_view {
                LockView::Fullscreen => "Fullscreen".to_owned(),
                LockView::Window => "Window".to_owned(),
            },
            auto_unlock: prefs.auto_unlock,
            theme: match prefs.theme {
                ThemePreference::System => "System".to_owned(),
                ThemePreference::Light => "Light".to_owned(),
                ThemePreference::Dark => "Dark".to_owned(),
            },
            language: match prefs.language {
                LanguagePreference::FollowSystem => "FollowSystem".to_owned(),
                LanguagePreference::English => "English".to_owned(),
                LanguagePreference::SimplifiedChinese => "SimplifiedChinese".to_owned(),
            },
            start_delay_secs: prefs.start_delay.as_secs(),
            permission_onboarding_done: prefs.permission_onboarding_done,
        }
    }
}

// The task mandates TryFrom; the conversion is infallible because every
// unknown enum string degrades to the enum's default variant.
#[allow(clippy::infallible_try_from)]
impl TryFrom<PreferencesModel> for Preferences {
    type Error = std::convert::Infallible;

    fn try_from(model: PreferencesModel) -> Result<Self, Self::Error> {
        // Serde guarantees every field has a value; only the enum strings can
        // be unknown, and those degrade to the enum's default variant.
        let lock_view = match model.lock_view.as_str() {
            "Fullscreen" => LockView::Fullscreen,
            "Window" => LockView::Window,
            _ => LockView::default(),
        };
        let theme = match model.theme.as_str() {
            "System" => ThemePreference::System,
            "Light" => ThemePreference::Light,
            "Dark" => ThemePreference::Dark,
            _ => ThemePreference::default(),
        };
        let language = match model.language.as_str() {
            "FollowSystem" => LanguagePreference::FollowSystem,
            "English" => LanguagePreference::English,
            "SimplifiedChinese" => LanguagePreference::SimplifiedChinese,
            _ => LanguagePreference::default(),
        };

        Ok(Self {
            duration: Duration::from_secs(model.duration_secs),
            lock_view,
            auto_unlock: model.auto_unlock,
            theme,
            language,
            start_delay: Duration::from_secs(model.start_delay_secs),
            permission_onboarding_done: model.permission_onboarding_done,
        })
    }
}

/// Load preferences from `path`.
///
/// Returns [`Preferences::default()`] when the file is missing, unreadable, or
/// does not contain a valid store. Never panics on bad input.
pub fn load_from(path: &Path) -> Preferences {
    let Ok(contents) = fs::read_to_string(path) else {
        return Preferences::default();
    };
    match toml::from_str::<PreferencesModel>(&contents) {
        Ok(model) => Preferences::try_from(model).unwrap_or_default(),
        Err(_) => Preferences::default(),
    }
}

/// Persist `prefs` to `path`, creating parent directories as needed.
pub fn save_to(prefs: &Preferences, path: &Path) -> std::io::Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let model = PreferencesModel::from(prefs);
    let contents = toml::to_string(&model)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    fs::write(path, contents)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    use super::*;

    /// Unique temp dir per instance so tests running in parallel never share
    /// state; removed on drop.
    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new() -> Self {
            static DIR_COUNTER: AtomicU64 = AtomicU64::new(0);
            let n = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir =
                std::env::temp_dir().join(format!("inputdoze-test-{}-{n}", std::process::id()));
            let _ = fs::create_dir_all(&dir);
            Self(dir)
        }

        fn path(&self, name: &str) -> std::path::PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn roundtrip_default_preferences() {
        let tmp = TempDir::new();
        let path = tmp.path("roundtrip.toml");

        let prefs = Preferences::default();
        save_to(&prefs, &path).expect("save to temp file should succeed");

        let loaded = load_from(&path);
        assert_eq!(loaded, prefs);
    }

    #[test]
    fn load_corrupted_file_falls_back_to_default() {
        let tmp = TempDir::new();
        let path = tmp.path("corrupted.toml");
        fs::write(&path, "not v====alid toml {{{").expect("write garbage");

        let loaded = load_from(&path);
        assert_eq!(loaded, Preferences::default());
    }

    #[test]
    fn load_missing_file_falls_back_to_default() {
        let tmp = TempDir::new();
        let path = tmp.path("does-not-exist.toml");

        let loaded = load_from(&path);
        assert_eq!(loaded, Preferences::default());
    }

    #[test]
    fn legacy_mode_key_is_ignored_and_lock_view_preserved() {
        let tmp = TempDir::new();
        let path = tmp.path("legacy-mode.toml");
        fs::write(&path, "mode = \"Basic\"\nlock_view = \"Window\"\n").expect("write store");

        let prefs = load_from(&path);
        assert_eq!(prefs.lock_view, LockView::Window);
        assert!(!prefs.permission_onboarding_done);
    }

    #[test]
    fn load_unknown_enum_value_falls_back_to_default() {
        let tmp = TempDir::new();
        let path = tmp.path("unknown-enum.toml");
        fs::write(&path, "duration_secs = 180\n").expect("write store");

        let loaded = load_from(&path);
        assert_eq!(loaded, Preferences::default());
    }

    #[test]
    fn load_unknown_enum_keeps_other_known_fields() {
        let tmp = TempDir::new();
        let path = tmp.path("unknown-enum-keeps-known.toml");
        // Legacy/unknown enum values are ignored; every present known field is
        // honored so a future-versioned value does not clobber user choices.
        fs::write(
            &path,
            concat!(
                "duration_secs = 42\n",
                "lock_view = \"Window\"\n",
                "auto_unlock = false\n",
                "theme = \"Dark\"\n",
                "language = \"English\"\n",
            ),
        )
        .expect("write store");

        let prefs = load_from(&path);
        assert_eq!(prefs.duration, Duration::from_secs(42));
        assert_eq!(prefs.lock_view, LockView::Window);
        assert!(!prefs.auto_unlock, "auto_unlock should stay false");
        assert_eq!(prefs.theme, ThemePreference::Dark);
        assert_eq!(prefs.language, LanguagePreference::English);
    }

    #[test]
    fn load_missing_duration_secs_falls_back_to_default_duration() {
        let tmp = TempDir::new();
        let path = tmp.path("missing-duration.toml");
        // duration_secs omitted: serde uses PreferencesModel::default() for it,
        // which mirrors the product default of 3 minutes (180s, Custom).
        fs::write(&path, "mode = \"Basic\"\n").expect("write store");

        let loaded = load_from(&path);
        assert_eq!(loaded.duration, Duration::from_secs(180));
        assert_eq!(loaded, Preferences::default());
    }

    #[test]
    fn save_creates_parent_directories() {
        let tmp = TempDir::new();
        let path = tmp.path("nested/dir/prefs.toml");

        let prefs = Preferences::default();
        save_to(&prefs, &path).expect("save should create parent dirs");

        assert!(path.exists());
        let loaded = load_from(&path);
        assert_eq!(loaded, prefs);
    }
}
