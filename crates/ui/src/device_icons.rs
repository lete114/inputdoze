//! Device glyphs for the Dashboard's device rows.
//!
//! CPUI's icon set carries keyboard and mouse but no touchpad or touchscreen
//! glyph, so those two are described here with the same [`Shape`] geometry the
//! icon set itself uses (`cpui_icons::Shape`: lines, circles and arcs on a
//! 24x24 grid, stroked with round caps and joins). All four then draw through
//! one path, sized and colored like the prototype's inline SVGs.

use cpui::{Color, LineCap, LineJoin, Path, StrokeStyle, Ui};
use cpui_icons::{GRID, IconName, STROKE_WIDTH, Shape};
use inputdoze_core::device::DeviceKind;

/// The prototype draws each device icon at 17x17 beside a 13px label.
pub const ICON_SIZE: f32 = 17.0;

/// Draws the device icon on `ui`.
pub fn device_icon(ui: &mut Ui<'_>, device: DeviceKind, color: Color) {
    let shapes = shapes(device);
    ui.canvas(ICON_SIZE, ICON_SIZE).paint(move |p| {
        let (w, h) = p.size();
        // The icon grid is 24x24; scale it into the square.
        let unit = w.min(h) / GRID;
        let style = StrokeStyle::new(STROKE_WIDTH * unit)
            .cap(LineCap::Round)
            .join(LineJoin::Round);
        // One path per stroke: a path keeps its subpath open, so drawing a
        // circle into a path that still holds the outline would link them with
        // a stray line.
        for shape in shapes.iter() {
            let mut path = Path::new();
            match *shape {
                Shape::Line { from, to } => {
                    path.move_to(from.0 * unit, from.1 * unit)
                        .line_to(to.0 * unit, to.1 * unit);
                }
                Shape::Circle { center, radius } => {
                    path.move_to((center.0 + radius) * unit, center.1 * unit);
                    path.arc(
                        (center.0 * unit, center.1 * unit),
                        radius * unit,
                        0.0,
                        std::f32::consts::TAU,
                    );
                    path.close();
                }
                Shape::Arc {
                    center,
                    radius,
                    start,
                    end,
                } => {
                    path.arc(
                        (center.0 * unit, center.1 * unit),
                        radius * unit,
                        start.to_radians(),
                        end.to_radians(),
                    );
                }
            }
            p.stroke_path(&path, style, color);
        }
    });
}

/// The strokes for `device` on the icon grid. Keyboard and mouse come straight
/// from CPUI's set; touchpad and touchscreen follow the prototype's SVG.
fn shapes(device: DeviceKind) -> Vec<Shape> {
    match device {
        DeviceKind::Keyboard => IconName::Keyboard.shapes().to_vec(),
        DeviceKind::Mouse => IconName::Mouse.shapes().to_vec(),
        DeviceKind::Touchpad => {
            let mut s = Vec::with_capacity(8);
            rounded(&mut s, (3.0, 4.0), (18.0, 16.0), 2.0);
            // The click line and the stem under it.
            s.push(Shape::Line {
                from: (3.0, 15.0),
                to: (21.0, 15.0),
            });
            s.push(Shape::Line {
                from: (12.0, 15.0),
                to: (12.0, 20.0),
            });
            s
        }
        DeviceKind::Touchscreen => {
            let mut s = Vec::with_capacity(8);
            rounded(&mut s, (4.0, 3.0), (16.0, 18.0), 2.0);
            // The finger: a ring and a point below it.
            s.push(Shape::Circle {
                center: (12.0, 11.0),
                radius: 2.5,
            });
            s.push(Shape::Circle {
                center: (12.0, 17.0),
                radius: 0.5,
            });
            s
        }
    }
}

/// A rounded rectangle on the icon grid: four edges and four quarter arcs,
/// mirroring the icon set's own `rounded` helper.
fn rounded(s: &mut Vec<Shape>, (x, y): (f32, f32), (w, h): (f32, f32), r: f32) {
    let (right, bottom) = (x + w, y + h);
    let line = |from, to| Shape::Line { from, to };
    s.extend([
        line((x + r, y), (right - r, y)),
        line((right, y + r), (right, bottom - r)),
        line((right - r, bottom), (x + r, bottom)),
        line((x, bottom - r), (x, y + r)),
    ]);
    let arc = |center, start, end| Shape::Arc {
        center,
        radius: r,
        start,
        end,
    };
    s.extend([
        arc((x + r, y + r), 180.0, 270.0),
        arc((right - r, y + r), 270.0, 360.0),
        arc((right - r, bottom - r), 0.0, 90.0),
        arc((x + r, bottom - r), 90.0, 180.0),
    ]);
}
