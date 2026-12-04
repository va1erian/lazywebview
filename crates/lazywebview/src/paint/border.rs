//! Borders (CSS Backgrounds 3 §4): one [`Item::Border`] per box, with the
//! widths layout used rather than the computed ones.

use super::geometry::BoxGeometry;
use super::painter::{Painter, faded};
use super::table;
use crate::display_list::{BorderStyle, Item};
use crate::geom::{Color, Edges};
use crate::style::LineStyle;

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

/// Paints the border of node `index` just inside its border edge.
///
/// Widths come from the fragment (`BoxEdges::border`), not the style: they
/// are the same for an ordinary box, zero on the cut side of an inline box
/// split over lines. Colours and styles are the box's own. A collapsed
/// table's and its cells' borders are drawn by [`super::collapsed`].
pub(super) fn paint(painter: &mut Painter<'_>, index: usize, geometry: &BoxGeometry) {
    let Some(node) = painter.scene.node(index) else {
        return;
    };
    if table::draws_collapsed_borders(painter.scene, index) {
        return;
    }
    let widths = node.edges().border;
    let style = node.style;
    let opacity = node.opacity;
    let resolve = |side, width: f32, line: LineStyle, color: Color| match styled(line, side, color)
    {
        Some((border_style, color)) if width > 0.0 && faded(color, opacity).a > 0 => {
            (border_style, faded(color, opacity))
        }
        _ => (BorderStyle::None, color),
    };
    let top = resolve(
        Side::Top,
        widths.top,
        style.border_style.top,
        style.border_color.top,
    );
    let right = resolve(
        Side::Right,
        widths.right,
        style.border_style.right,
        style.border_color.right,
    );
    let bottom = resolve(
        Side::Bottom,
        widths.bottom,
        style.border_style.bottom,
        style.border_color.bottom,
    );
    let left = resolve(
        Side::Left,
        widths.left,
        style.border_style.left,
        style.border_color.left,
    );
    let styles = Edges {
        top: top.0,
        right: right.0,
        bottom: bottom.0,
        left: left.0,
    };
    if styles == Edges::default() {
        return;
    }
    painter.push(Item::Border {
        rect: geometry.border,
        radii: geometry.radii,
        widths,
        colors: Edges {
            top: top.1,
            right: right.1,
            bottom: bottom.1,
            left: left.1,
        },
        styles,
    });
}

/// How a side is drawn, and in what colour; `None` if it draws nothing.
/// `inset`, `outset`, `groove` and `ridge` are shaded solids: two tones,
/// as Chrome picks them, with the lighter one on the lit sides.
fn styled(line: LineStyle, side: Side, color: Color) -> Option<(BorderStyle, Color)> {
    let top_left = matches!(side, Side::Top | Side::Left);
    Some(match line {
        LineStyle::None | LineStyle::Hidden => return None,
        LineStyle::Solid => (BorderStyle::Solid, color),
        LineStyle::Dashed => (BorderStyle::Dashed, color),
        LineStyle::Dotted => (BorderStyle::Dotted, color),
        LineStyle::Double => (BorderStyle::Double, color),
        LineStyle::Inset | LineStyle::Groove => (BorderStyle::Solid, shade(color, top_left)),
        LineStyle::Outset | LineStyle::Ridge => (BorderStyle::Solid, shade(color, !top_left)),
    })
}

/// Chrome's `BoxBorderPainter::CalculateBorderStyleColor`: the dark side is
/// darkened unless the colour is already darker than a fixed dark grey, the
/// light side lightened unless already lighter than a fixed light grey.
/// Black has its own greys, and white's dark side its own. The numbers were
/// read off Chrome's rendering of `inset`, `outset`, `groove` and `ridge`
/// borders in grey, black, white and orange.
fn shade(color: Color, dark: bool) -> Color {
    const DARK_BASE: Color = Color {
        r: 0x20,
        g: 0x20,
        b: 0x20,
        a: 255,
    };
    const LIGHT_BASE: Color = Color {
        r: 0xeb,
        g: 0xeb,
        b: 0xeb,
        a: 255,
    };
    const BLACK: Color = Color {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };
    const WHITE: Color = Color {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };
    if distance(color, BLACK) == 0 {
        let grey = if dark { 0x54 } else { 0xa8 };
        return Color {
            r: grey,
            g: grey,
            b: grey,
            a: color.a,
        };
    }
    if dark {
        if distance(color, WHITE) == 0 {
            return Color {
                r: 0xab,
                g: 0xab,
                b: 0xab,
                a: color.a,
            };
        }
        if distance(color, BLACK) > distance(color, DARK_BASE) {
            return scaled(color, darkening(color), f32::round);
        }
    } else if distance(color, WHITE) > distance(color, LIGHT_BASE) {
        return scaled(color, lightening(color), f32::floor);
    }
    color
}

/// The squared distance of the colour channels (alpha ignored).
fn distance(a: Color, b: Color) -> i32 {
    let d = |x: u8, y: u8| (i32::from(x) - i32::from(y)).pow(2);
    d(a.r, b.r) + d(a.g, b.g) + d(a.b, b.b)
}

/// The strongest channel, 0 to 1.
fn strongest(color: Color) -> f32 {
    f32::from(color.r.max(color.g).max(color.b)) / 255.0
}

/// Blink's `Color::Dark`: drop the strongest channel by a third of full.
fn darkening(color: Color) -> f32 {
    let v = strongest(color);
    if v <= 0.0 {
        0.0
    } else {
        ((v - 0.33) / v).max(0.0)
    }
}

/// Blink's `Color::Light`: raise it by a third of full, up to white.
fn lightening(color: Color) -> f32 {
    let v = strongest(color);
    if v <= 0.0 {
        1.0
    } else {
        (v + 0.33).min(1.0) / v
    }
}

fn scaled(color: Color, multiplier: f32, snap: fn(f32) -> f32) -> Color {
    let channel = |value: u8| snap(f32::from(value) * multiplier).clamp(0.0, 255.0) as u8;
    Color {
        r: channel(color.r),
        g: channel(color.g),
        b: channel(color.b),
        a: color.a,
    }
}
