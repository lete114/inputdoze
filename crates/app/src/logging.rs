//! File logging.
//!
//! `log` is the facade the whole workspace emits through; `env_logger` is the
//! sink, pointed at a file in the platform log directory. An app launched with
//! `open` has no terminal, so a stderr-only sink would lose every diagnostic.
//!
//! Level comes from `INPUTDOZE_LOG` (for example `debug` or
//! `inputdoze_input=trace`); the default is `info`. The file is rotated once at
//! startup when it exceeds [`MAX_LOG_BYTES`].
//!
//! Privacy: never log key codes, characters, or pointer coordinates. Only
//! event categories and state transitions belong here.

use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};

/// Rotate at startup once the file grows past this.
const MAX_LOG_BYTES: u64 = 1024 * 1024;

/// Installs the logger. Best effort: if the log directory cannot be created or
/// opened, fall back to stderr so a terminal run still shows output.
pub fn init() {
    let target = match open_log_file() {
        Some(file) => env_logger::Target::Pipe(Box::new(file)),
        None => env_logger::Target::Stderr,
    };
    env_logger::Builder::new()
        .target(target)
        .filter_level(log::LevelFilter::Info)
        .parse_env("INPUTDOZE_LOG")
        .format_timestamp_secs()
        .init();
}

fn open_log_file() -> Option<File> {
    let dir = log_dir()?;
    fs::create_dir_all(&dir).ok()?;
    let path = dir.join("inputdoze.log");
    rotate_if_needed(&path);
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .ok()
}

/// Renames the log to `inputdoze.log.1` (replacing an older one) when it has
/// grown past [`MAX_LOG_BYTES`]. Kept simple on purpose: one rotation, one
/// backup.
fn rotate_if_needed(path: &Path) {
    let oversized = fs::metadata(path)
        .map(|meta| meta.len() > MAX_LOG_BYTES)
        .unwrap_or(false);
    if oversized {
        let _ = fs::rename(path, path.with_extension("log.1"));
    }
}

#[cfg(target_os = "macos")]
fn log_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Logs/InputDoze"))
}

#[cfg(windows)]
fn log_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join("InputDoze").join("logs"))
}

#[cfg(all(not(target_os = "macos"), not(windows)))]
fn log_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))
        .map(|dir| dir.join("inputdoze").join("logs"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_log_is_rotated_to_one_backup() {
        let dir = std::env::temp_dir().join(format!("inputdoze-log-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("inputdoze.log");
        fs::write(&path, vec![b'x'; (MAX_LOG_BYTES + 1) as usize]).expect("seed log");

        rotate_if_needed(&path);

        assert!(!path.exists(), "the oversized log is renamed away");
        assert!(path.with_extension("log.1").exists(), "one backup kept");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn small_log_is_left_alone() {
        let dir = std::env::temp_dir().join(format!("inputdoze-log-small-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("inputdoze.log");
        fs::write(&path, b"tiny").expect("seed log");

        rotate_if_needed(&path);

        assert!(path.exists());
        assert!(!path.with_extension("log.1").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
