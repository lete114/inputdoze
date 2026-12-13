//! Renders every icon asset from `assets/icon.svg`.
//!
//! The SVG is the single visual source. The generated PNGs and ICO are
//! committed so a normal build needs no renderer; `icons_are_up_to_date`
//! fails when they drift from the SVG, so a changed icon cannot ship stale.

use std::path::{Path, PathBuf};

/// Repository root: the parent of this crate.
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives inside the repository")
        .to_path_buf()
}

/// macOS iconset entries: file name and the pixel size it holds. The `@2x`
/// entries repeat the sizes the plain ones cover at half the point size,
/// which is how `iconutil` builds a Retina-aware `.icns`.
pub const ICONSET: &[(&str, u32)] = &[
    ("icon_16x16.png", 16),
    ("icon_16x16@2x.png", 32),
    ("icon_32x32.png", 32),
    ("icon_32x32@2x.png", 64),
    ("icon_128x128.png", 128),
    ("icon_128x128@2x.png", 256),
    ("icon_256x256.png", 256),
    ("icon_256x256@2x.png", 512),
    ("icon_512x512.png", 512),
    ("icon_512x512@2x.png", 1024),
];

/// Windows/Linux taskbar icon read at runtime by `Options::icon`.
pub const TASKBAR: u32 = 64;

/// Windows `.ico` entries: Explorer uses 16 and 48, the taskbar and Alt-Tab 32
/// and 256.
pub const ICO_SIZES: &[u32] = &[16, 32, 48, 256];

/// Parses the SVG once and renders it at each requested size.
struct Picture {
    tree: usvg::Tree,
}

impl Picture {
    fn load(svg: &[u8]) -> Result<Self, String> {
        let fontdb = fontdb::Database::new();
        let options = usvg::OptionsRef {
            resources_dir: None,
            dpi: 96.0,
            font_family: "sans-serif",
            font_size: 12.0,
            languages: &[],
            shape_rendering: usvg::ShapeRendering::OptimizeSpeed,
            text_rendering: usvg::TextRendering::OptimizeSpeed,
            image_rendering: usvg::ImageRendering::OptimizeQuality,
            keep_named_groups: false,
            default_size: usvg::Size::new(1024.0, 1024.0).expect("positive size"),
            fontdb: &fontdb,
            image_href_resolver: &usvg::ImageHrefResolver::default(),
        };
        let tree = usvg::Tree::from_data(svg, &options).map_err(|e| e.to_string())?;
        Ok(Self { tree })
    }

    /// Renders at `size` and encodes the pixels as a PNG.
    fn png(&self, size: u32) -> Result<Vec<u8>, String> {
        let mut pixmap =
            tiny_skia::Pixmap::new(size, size).ok_or_else(|| format!("no pixmap for {size}px"))?;
        resvg::render(
            &self.tree,
            usvg::FitTo::Size(size, size),
            tiny_skia::Transform::default(),
            pixmap.as_mut(),
        )
        .ok_or_else(|| format!("cannot render at {size}px"))?;

        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, size, size);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .and_then(|mut writer| writer.write_image_data(pixmap.data()))
            .map_err(|e| e.to_string())?;
        Ok(bytes)
    }
}

/// Assembles a Windows `.ico` that embeds PNG data (supported since Vista),
/// which keeps the container small and avoids re-encoding the pixels.
fn ico(pictures: &[(u32, Vec<u8>)]) -> Vec<u8> {
    const HEADER: usize = 6;
    const ENTRY: usize = 16;

    let mut out = vec![0, 0, 1, 0];
    out.extend((pictures.len() as u16).to_le_bytes());

    let mut offset = HEADER + ENTRY * pictures.len();
    for (size, png) in pictures {
        // A width or height byte of 0 means 256.
        let dimension = if *size >= 256 { 0 } else { *size as u8 };
        out.extend([dimension, dimension, 0, 0]);
        out.extend(1u16.to_le_bytes()); // color planes
        out.extend(32u16.to_le_bytes()); // bits per pixel
        out.extend((png.len() as u32).to_le_bytes());
        out.extend((offset as u32).to_le_bytes());
        offset += png.len();
    }
    for (_, png) in pictures {
        out.extend(png);
    }
    out
}

/// Every asset the SVG produces, as `(path relative to the repository, bytes)`.
fn assets() -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    let root = repo_root();
    let svg = std::fs::read(root.join("assets/icon.svg"))
        .map_err(|e| format!("cannot read assets/icon.svg: {e}"))?;
    let picture = Picture::load(&svg)?;

    let mut out = Vec::new();
    for (name, size) in ICONSET {
        out.push((
            PathBuf::from("assets/icon.iconset").join(name),
            picture.png(*size)?,
        ));
    }
    out.push((
        PathBuf::from("assets/icon-taskbar.png"),
        picture.png(TASKBAR)?,
    ));

    let mut entries = Vec::new();
    for size in ICO_SIZES {
        entries.push((*size, picture.png(*size)?));
    }
    out.push((PathBuf::from("assets/icon.ico"), ico(&entries)));
    Ok(out)
}

/// Writes every asset, returning the paths written.
pub fn write_all() -> Result<Vec<PathBuf>, String> {
    let root = repo_root();
    let mut written = Vec::new();
    for (relative, bytes) in assets()? {
        let path = root.join(&relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, bytes)
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        written.push(path);
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The committed icons must match the SVG. Running `cargo xtask icons`
    /// after editing the SVG is what keeps this passing.
    #[test]
    fn icons_are_up_to_date() {
        let root = repo_root();
        let mut stale = Vec::new();
        for (relative, expected) in assets().expect("render the icon assets") {
            let path = root.join(&relative);
            match std::fs::read(&path) {
                Ok(committed) if committed == expected => {}
                Ok(_) => stale.push(format!("{} differs", relative.display())),
                Err(_) => stale.push(format!("{} is missing", relative.display())),
            }
        }
        assert!(
            stale.is_empty(),
            "icon assets are stale; run `cargo xtask icons`:\n{}",
            stale.join("\n")
        );
    }

    #[test]
    fn ico_holds_every_size_with_png_payloads() {
        let picture =
            Picture::load(&std::fs::read(repo_root().join("assets/icon.svg")).expect("read svg"))
                .expect("parse svg");
        let entries: Vec<(u32, Vec<u8>)> = ICO_SIZES
            .iter()
            .map(|size| (*size, picture.png(*size).expect("render")))
            .collect();
        let bytes = ico(&entries);

        // Header: reserved 0, type 1 (icon), count.
        assert_eq!(&bytes[0..4], &[0, 0, 1, 0]);
        assert_eq!(
            u16::from_le_bytes([bytes[4], bytes[5]]),
            entries.len() as u16
        );

        // Each directory entry points at PNG data at its declared offset.
        for (index, (size, png)) in entries.iter().enumerate() {
            let at = 6 + 16 * index;
            let dimension = if *size >= 256 { 0 } else { *size as u8 };
            assert_eq!(bytes[at], dimension, "width byte for {size}px");
            assert_eq!(bytes[at + 1], dimension, "height byte for {size}px");
            let len = u32::from_le_bytes(bytes[at + 8..at + 12].try_into().unwrap()) as usize;
            let offset = u32::from_le_bytes(bytes[at + 12..at + 16].try_into().unwrap()) as usize;
            assert_eq!(len, png.len());
            assert_eq!(
                &bytes[offset..offset + len],
                &png[..],
                "payload for {size}px"
            );
        }
    }
}
