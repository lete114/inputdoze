//! Local preferences and app metadata (spec §3.1 `storage`).
//!
//! Persists default duration, theme, language, mode, lock view, shortcuts, and
//! device preferences. Corrupted stores must fall back to safe defaults. No
//! input content or input behavior history is ever stored.
//!
//! Load/save lives in [`io`]; the typed model with spec defaults lives in
//! [`preferences`].

pub mod io;
pub mod preferences;
