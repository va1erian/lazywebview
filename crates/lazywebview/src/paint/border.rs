//! Borders (CSS Backgrounds 3 §4): one [`Item::Border`] per box, with the
//! widths layout used rather than the computed ones.

use super::geometry::BoxGeometry;
use super::painter::{Painter, faded};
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
/// split over lines, and for a table with `border-collapse: collapse` they
/// are what the table track decided this box draws, zero on a side that
/// lost to its neighbour. Colours and styles are the box's own.
pub(super) fn paint(painter: &mut Painter<'_>, index: usize, geometry: &BoxGeometry) {
    let Some(node) = painter.scene.node(index) else {
        return;
    };
    let widths = node.edges().border;
    let style = node.style;
    let opacity = node.opacity;
    let side = |side, width: f32, line: LineStyle, color: Color| {
        let drawn = styled(line, side, color);
        match drawn {
            Some((border_style, color)) if width > 0.0 && faded(color, opacity).a > 0 => {
                (border_style, faded(color, opacity))
            }
            _ => (BorderStyle::None, color),
        }
    };
    let top = side(
        Side::Top,
        widths.top,
        style.border_style.top,
        style.border_color.top,
    );
    let right = side(
        Side::Right,
        widths.right,
        style.border_style.right,
        style.border_color.right,
    );
    let bottom = side(
        Side::Bottom,
        widths.bottom,
        style.border_style.bottom,
        style.border_color.bottom,
    );
    let left = side(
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
    if dark {
        if distance(color, BLACK) > distance(color, DARK_BASE) {
            darker(color)
        } else {
            color
        }
    } else if distance(color, WHITE) > distance(color, LIGHT_BASE) {
        lighter(color)
    } else {
        color
    }
}

/// The squared distance of the colour channels (alpha ignored).
fn distance(a: Color, b: Color) -> i32 {
    let d = |x: u8, y: u8| (i32::from(x) - i32::from(y)).pow(2);
    d(a.r, b.r) + d(a.g, b.g) + d(a.b, b.b)
}

/// Blink's `Color::Dark`.
fn darker(color: Color) -> Color {
    const DARKENED_WHITE: u8 = 0xab;
    if (color.r, color.g, color.b) == (255, 255, 255) {
        return Color {
            r: DARKENED_WHITE,
            g: DARKENED_WHITE,
            b: DARKENED_WHITE,
            a: color.a,
        };
    }
    let strongest = f32::from(color.r.max(color.g).max(color.b)) / 255.0;
    if strongest <= 0.0 {
        return color;
    }
    let multiplier = ((strongest - 0.33) / strongest).max(0.0);
    scaled(color, multiplier)
}

/// Blink's `Color::Light`.
fn lighter(color: Color) -> Color {
    const LIGHTENED_BLACK: u8 = 0x54;
    let strongest = f32::from(color.r.max(color.g).max(color.b)) / 255.0;
    if strongest <= 0.0 {
        return Color {
            r: LIGHTENED_BLACK,
            g: LIGHTENED_BLACK,
            b: LIGHTENED_BLACK,
            a: color.a,
        };
    }
    let multiplier = (strongest + 0.33).min(1.0) / strongest;
    scaled(color, multiplier)
}

fn scaled(color: Color, multiplier: f32) -> Color {
    let channel = |value: u8| (f32::from(value) * multiplier).round().clamp(0.0, 255.0) as u8;
    Color {
        r: channel(color.r),
        g: channel(color.g),
        b: channel(color.b),
        a: color.a,
    }
}
