//! Text: one [`Item::Text`] per text fragment, and its decorations as rects.

use super::painter::{Painter, faded};
use super::scene::Decoration;
use crate::display_list::Item;
use crate::geom::{Radii, Rect};
use crate::layout::FragmentKind;
use crate::style::Visibility;

// Where Chrome puts the lines, since the host reports no underline metrics.
// Read off Chrome's rendering of Arial and Times New Roman at 12 to 48 px
// (identical for the two): lines are as thick as a tenth of the font size
// rounded down, at least a pixel; an underline starts a sixteenth of an em
// below the baseline (at least a pixel); an overline ends where the glyphs'
// extent starts; a line-through is centred a third of the ascent above the
// baseline (within a pixel). Chrome snaps all of them to whole pixels.
const THICKNESS: f32 = 0.1;
const UNDERLINE_OFFSET: f32 = 1.0 / 16.0;
const LINE_THROUGH_HEIGHT: f32 = 1.0 / 3.0;

/// Paints text node `index`, if it shows.
pub(super) fn paint(painter: &mut Painter<'_>, index: usize) {
    let scene = painter.scene;
    let Some(node) = scene.node(index) else {
        return;
    };
    let FragmentKind::Text {
        text,
        font,
        font_size,
        baseline,
        justify,
    } = &node.fragment.kind
    else {
        return;
    };
    if node.style.inherited.visibility != Visibility::Visible {
        return;
    }
    let string = scene.fragments.text(text);
    if string.is_empty() {
        return;
    }
    let rect = node.border_rect();
    let baseline_y = rect.y + baseline;
    let color = faded(node.style.inherited.color, node.opacity);
    let lines = node.decoration;
    paint_lines(
        painter,
        rect,
        baseline_y,
        *font_size,
        lines,
        node.opacity,
        false,
    );
    let range = painter.list.push_str(string);
    let item = painter.push(Item::Text {
        rect,
        baseline: baseline_y,
        font: *font,
        size: *font_size,
        color,
        letter_spacing: node.style.inherited.letter_spacing,
        word_spacing: node.style.inherited.word_spacing + justify,
        text: range,
    });
    if let Some(slot) = painter.text_items.get_mut(index) {
        *slot = item;
    }
    paint_lines(
        painter,
        rect,
        baseline_y,
        *font_size,
        lines,
        node.opacity,
        true,
    );
}

#[derive(Clone, Copy, PartialEq)]
enum Stroke {
    Underline,
    Overline,
    LineThrough,
}

/// Where a line's top edge is, given the text's rectangle and baseline.
fn line_top(line: Stroke, text: Rect, baseline: f32, size: f32, thickness: f32) -> f32 {
    match line {
        Stroke::Underline => baseline.round() + (size * UNDERLINE_OFFSET).round().max(1.0),
        Stroke::Overline => text.y.round() - thickness,
        Stroke::LineThrough => {
            (baseline - (baseline - text.y) * LINE_THROUGH_HEIGHT - thickness / 2.0).round()
        }
    }
}

/// The lines Chrome draws behind the glyphs (underline, overline) or, with
/// `in_front`, over them (line-through).
fn paint_lines(
    painter: &mut Painter<'_>,
    text: Rect,
    baseline: f32,
    size: f32,
    lines: Decoration,
    opacity: f32,
    in_front: bool,
) {
    let thickness = (size * THICKNESS).floor().max(1.0);
    let wanted = [
        (Stroke::Underline, lines.underline),
        (Stroke::Overline, lines.overline),
        (Stroke::LineThrough, lines.line_through),
    ];
    for (line, color) in wanted {
        let shown = color.map(|color| faded(color, opacity)).filter(|c| c.a > 0);
        let Some(color) = shown.filter(|_| (line == Stroke::LineThrough) == in_front) else {
            continue;
        };
        painter.push(Item::Rect {
            rect: Rect {
                x: text.x,
                y: line_top(line, text, baseline, size, thickness),
                width: text.width,
                height: thickness,
            },
            radii: Radii::default(),
            color,
        });
    }
}
