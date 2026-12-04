//! The min- and max-content widths of inline content (CSS Sizing 3 §5.1),
//! summed from the measured pieces, never by laying lines out.
//!
//! Max-content: the widest line when only forced breaks end lines, less
//! the spaces that collapse at their ends, floats on a line added to it.
//! Min-content: the widest run between two soft wrap opportunities, inline
//! box edges and atomic inlines' min-content contributions included; text
//! that may be cut anywhere (`overflow-wrap: anywhere`,
//! `word-break: break-word`) counts its widest character.
//!
//! The table cell width quirk (quirks mode): in a table cell whose `width`
//! is `auto`, images give no wrap opportunity, so sliced images placed
//! side by side keep their row (Quirks §3.9).

use super::Prepared;
use super::items::{Item, ItemKind};
use super::pieces::{Measure, PieceKind, Spacing, kept_boxes_end};
use crate::dom::QuirksMode;
use crate::layout::block::sizing;
use crate::layout::context::{IntrinsicWidths, LayoutContext};
use crate::layout::list::marker;
use crate::layout::tree::{BoxId, BoxKind};
use crate::limits::clamp_px;
use crate::style::computed::LengthAuto;
use crate::style::{OverflowWrap, WordBreak};

/// The running sums.
#[derive(Debug, Default)]
struct Sums {
    min: f32,
    max: f32,
    /// The current line, for max-content.
    line: f32,
    /// Spaces at the line's end that would collapse.
    trailing: f32,
    /// Floats met on the current line.
    floats: f32,
    /// The current unbreakable run, for min-content.
    run: f32,
}

impl Sums {
    fn add(&mut self, line: f32, run: f32) {
        self.line = clamp_px(self.line + line);
        self.run = clamp_px(self.run + run);
    }

    fn end_run(&mut self) {
        self.min = self.min.max(self.run);
        self.run = 0.0;
    }

    fn end_line(&mut self) {
        let line = clamp_px(self.line - self.trailing + self.floats);
        self.max = self.max.max(line);
        self.line = 0.0;
        self.trailing = 0.0;
        self.floats = 0.0;
        self.end_run();
    }
}

pub fn widths(
    cx: &mut LayoutContext<'_>,
    container: BoxId,
    prepared: &Prepared,
) -> IntrinsicWidths {
    let styles = cx.styles;
    let items = &prepared.items.items;
    let sticky = sticky_images(cx, container);
    let indent = cx.boxes.get(container).map_or(0.0, |b| {
        styles.get(b.style).inherited.text_indent.resolve(0.0)
    });
    let mut sums = Sums::default();
    sums.add(indent, indent);
    // A run ends at a wrap opportunity, after the boxes a full line keeps
    // there: at min-content every line is full.
    let mut run_end = None;
    for (index, piece) in prepared.pieces.iter().enumerate() {
        if run_end == Some(index) {
            sums.end_run();
        }
        let Some(item) = items.get(piece.item as usize) else {
            continue;
        };
        let style = styles.get(item.style);
        match &piece.kind {
            PieceKind::Word(word) => {
                let cut_anywhere = style.inherited.overflow_wrap == OverflowWrap::Anywhere
                    || style.inherited.word_break == WordBreak::BreakWord;
                if cut_anywhere {
                    let body = prepared.items.text(&(word.text.start..word.body_end));
                    let widest = widest_character(cx, item, body);
                    sums.min = sums.min.max(clamp_px(sums.run + widest.min(word.width)));
                    sums.run = 0.0;
                    sums.add(word.width + word.space, 0.0);
                } else {
                    sums.add(word.width + word.space, word.width);
                }
                sums.trailing = if word.collapsible { word.space } else { 0.0 };
                if word.break_after && !(sticky && touches_image(cx, prepared, index)) {
                    run_end = Some(kept_boxes_end(&prepared.pieces, index + 1, true));
                } else if !cut_anywhere {
                    sums.add(0.0, word.space);
                }
            }
            PieceKind::Tab(tab) => {
                let advance = tab.advance(sums.line);
                sums.add(advance, advance);
                sums.trailing = 0.0;
                if tab.break_after {
                    run_end = Some(kept_boxes_end(&prepared.pieces, index + 1, true));
                }
            }
            PieceKind::Open | PieceKind::Close => {
                let border = sizing::border(style);
                let padding = sizing::padding(style, 0.0);
                let edge = if matches!(piece.kind, PieceKind::Open) {
                    sizing::length_or_zero(style.margin.left, 0.0) + border.left + padding.left
                } else {
                    sizing::length_or_zero(style.margin.right, 0.0) + border.right + padding.right
                };
                sums.add(edge, edge);
            }
            PieceKind::Atomic { break_after } => {
                let contribution = contribution(cx, item.layout_box);
                sums.add(contribution.max, contribution.min);
                sums.trailing = 0.0;
                if *break_after && !(sticky && touches_image(cx, prepared, index)) {
                    run_end = Some(kept_boxes_end(&prepared.pieces, index + 1, true));
                }
            }
            PieceKind::Break | PieceKind::Newline => sums.end_line(),
            PieceKind::Float => {
                let contribution = sizing::contribution(cx, item.layout_box);
                sums.min = sums.min.max(contribution.min);
                sums.floats = clamp_px(sums.floats + contribution.max);
            }
        }
    }
    sums.end_line();
    IntrinsicWidths {
        min: sums.min,
        max: sums.max.max(sums.min),
    }
}

/// What an atomic inline adds: its contribution, or an inside marker's
/// room.
fn contribution(cx: &mut LayoutContext<'_>, id: BoxId) -> IntrinsicWidths {
    if cx
        .boxes
        .get(id)
        .is_some_and(|b| matches!(b.kind, BoxKind::Marker(_)))
    {
        let advance = marker::advance(cx, id);
        return IntrinsicWidths {
            min: advance,
            max: advance,
        };
    }
    sizing::contribution(cx, id)
}

/// The widest character of `text`, each measured on its own.
fn widest_character(cx: &mut LayoutContext<'_>, item: &Item, text: &str) -> f32 {
    let spacing = Spacing::of(cx.styles.get(item.style));
    let mut measure = Measure {
        host: &mut *cx.host,
        glyphs: &mut cx.inline_cache.glyphs,
    };
    text.chars()
        .map(|c| measure.char(&item.face, spacing, c))
        .fold(0.0, f32::max)
}

/// Whether the table cell width quirk applies to `container`.
fn sticky_images(cx: &LayoutContext<'_>, container: BoxId) -> bool {
    cx.document.quirks_mode == QuirksMode::Quirks
        && cx.boxes.get(container).is_some_and(|b| {
            b.kind == BoxKind::TableCell && cx.styles.get(b.style).width == LengthAuto::Auto
        })
}

/// Whether the opportunity after piece `index` touches an image: the piece
/// is one, or the next content is one and no space comes between.
fn touches_image(cx: &LayoutContext<'_>, prepared: &Prepared, index: usize) -> bool {
    let is_image = |item: &Item| {
        item.kind == ItemKind::Atomic
            && cx
                .boxes
                .get(item.layout_box)
                .is_some_and(|b| b.kind == BoxKind::Replaced)
    };
    let item_of = |piece: &super::pieces::Piece| prepared.items.items.get(piece.item as usize);
    let Some(piece) = prepared.pieces.get(index) else {
        return false;
    };
    if item_of(piece).is_some_and(is_image) {
        return true;
    }
    if let PieceKind::Word(word) = &piece.kind
        && word.space > 0.0
    {
        return false;
    }
    let next = prepared
        .pieces
        .iter()
        .skip(index + 1)
        .find(|p| !matches!(p.kind, PieceKind::Open | PieceKind::Close));
    next.and_then(item_of).is_some_and(is_image)
}
