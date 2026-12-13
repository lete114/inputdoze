//! Development tasks. Run with `cargo xtask <command>`.
//!
//! `icons` renders every icon asset from `assets/icon.svg`, the single visual
//! source: the macOS iconset, the Windows/Linux taskbar PNG, and the Windows
//! `.ico` the app executable and installer embed.

mod icons;

use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("icons") => match icons::write_all() {
            Ok(written) => {
                for path in written {
                    println!("wrote {}", path.display());
                }
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("error: {err}");
                ExitCode::FAILURE
            }
        },
        Some(other) => {
            eprintln!("error: unknown task '{other}' (available: icons)");
            ExitCode::FAILURE
        }
        None => {
            eprintln!("usage: cargo xtask icons");
            ExitCode::FAILURE
        }
    }
}
