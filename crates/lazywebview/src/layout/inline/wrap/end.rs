//! The ends of lines: the spaces that collapse or hang there, and words
//! cut between characters to fit (`overflow-wrap`, `word-break`).

use super::{Context, EPSILON, Kind, Placed};
use crate::layout::inline::items::{Item, ItemKind};
use crate::layout::inline::pieces::{Measure, Piece, PieceKind, Spacing, Word};
use crate::limits::clamp_px;

/// Removes the collapsible spaces at the end of the line in `out`
/// (CSS Text 3 §4.1.2), through box ends, empty boxes and the forced
/// break ending it, and returns the width of the spaces left hanging: the
/// preserved ones back to the last text, through words of spaces alone
/// (`inline-pre-wrap-hanging-spaces`: Chrome hangs a span's space and the
/// one before it, but not the span's padding).
pub(super) fn trim_end(cx: &Context<'_>, out: &mut [Placed]) -> f32 {
    let mut hang = 0.0;
    for placed in out.iter_mut().rev() {
        let Kind::Text(text) = &mut placed.kind else {
            if matches!(
                placed.kind,
                Kind::Open { .. } | Kind::Close { .. } | Kind::Break | Kind::Newline
            ) {
                continue;
            }
            return hang;
        };
        let Some(word) = word_ending_at(cx, placed.item, text.end) else {
            return hang;
        };
        // A space of no width (`font-size: 0`) collapses too: Chrome gives
        // it no rectangle (`inline_block_row_at_font_size_zero`).
        if text.end <= word.body_end || word.space < 0.0 {
            return hang;
        }
        if !word.collapsible {
            hang = clamp_px(hang + word.space);
            if text.start < word.body_end {
                return hang;
            }
            continue;
        }
        let body_start = text.start.min(word.body_end);
        text.end = word.body_end.max(body_start);
        placed.width = clamp_px(placed.width - word.space).max(0.0);
        if text.end > text.start {
            return hang;
        }
    }
    hang
}

/// The word of item `item` whose text ends at `end`.
fn word_ending_at<'a>(cx: &'a Context<'_>, item: u32, end: u32) -> Option<&'a Word> {
    let pieces = &cx.prepared.pieces;
    let index = pieces.partition_point(|piece| {
        piece.item < item || (piece.item == item && piece_end(piece) < end)
    });
    match pieces.get(index) {
        Some(Piece {
            item: found,
            kind: PieceKind::Word(word),
        }) if *found == item && word.text.end == end => Some(word),
        _ => None,
    }
}

fn piece_end(piece: &Piece) -> u32 {
    match &piece.kind {
        PieceKind::Word(word) => word.text.end,
        PieceKind::Tab(tab) => tab.text.end,
        _ => 0,
    }
}

/// Cuts `word` (from `start`) between characters so that it fits in
/// `room`: as many characters as fit, at least one if the line has no
/// content yet. Returns where the cut is and the advance before it, or
/// `None` if nothing goes on this line.
pub(super) fn cut_word(
    cx: &Context<'_>,
    measure: &mut Measure<'_>,
    item: u32,
    word: &Word,
    start: u32,
    room: f32,
    content: bool,
) -> Option<(u32, f32)> {
    let item_ref: &Item = cx.item(item)?;
    if item_ref.kind != ItemKind::Text {
        return None;
    }
    let spacing = Spacing::of(cx.styles.get(item_ref.style));
    let body = cx.prepared.items.text(&(start..word.body_end));
    let mut used = 0.0;
    let mut end = start;
    for c in body.chars() {
        let advance = measure.char(&item_ref.face, spacing, c);
        let first = end == start;
        if used + advance > room + EPSILON && !(first && !content) {
            break;
        }
        used = clamp_px(used + advance);
        end = end.saturating_add(u32::try_from(c.len_utf8()).unwrap_or(1));
    }
    (end > start && end < word.body_end).then_some((end, used))
}
