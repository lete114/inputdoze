//! Embeds the Windows executable resources.
//!
//! Explorer, the taskbar and the installer read the application icon from the
//! executable, and the file properties read the version block. Both come from
//! resources linked into the binary, which only exist on Windows; every other
//! target skips this script entirely.

use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../assets/icon.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let version = std::env::var("CARGO_PKG_VERSION").expect("cargo sets the package version");
    // The version resource holds four 16-bit fields packed into a u64, most
    // significant first: 0.1.0 becomes 0x0000_0001_0000_0000.
    let mut parts = version
        .split('.')
        .map(|part| part.parse::<u16>().unwrap_or(0))
        .collect::<Vec<_>>();
    parts.resize(4, 0);
    let packed = parts
        .iter()
        .fold(0u64, |acc, part| (acc << 16) | u64::from(*part));

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let icon = root.join("assets/icon.ico");
    assert!(icon.exists(), "missing {}", icon.display());

    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon(icon.to_str().expect("utf-8 path"))
        .set("ProductName", "InputDoze")
        .set("FileDescription", "Pause keyboard and mouse input")
        .set("OriginalFilename", "inputdoze.exe")
        .set("CompanyName", "lete114")
        .set("LegalCopyright", "MIT licensed")
        .set("FileVersion", &version)
        .set("ProductVersion", &version)
        .set_version_info(winresource::VersionInfo::FILEVERSION, packed)
        .set_version_info(winresource::VersionInfo::PRODUCTVERSION, packed);
    resource.compile().unwrap_or_else(|err| {
        panic!(
            "cannot compile the Windows resources with '{:?}': {err}. \
             Building for Windows needs the Windows SDK (rc.exe), which the \
             Windows CI runner provides; cross-compiling from macOS needs \
             llvm-rc.",
            std::env::var("RC").unwrap_or_else(|_| "rc".to_owned())
        )
    });
}
