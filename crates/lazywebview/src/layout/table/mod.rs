//! Tables (track C3): CSS 2.1 §17, the HTML spec's table model, and what
//! Chrome does where those are silent (Chrome is the oracle).
//!
//! Owns: [`fix_up`], the anonymous table boxes of §17.2.1 (run on the box
//! tree after C1's builder); the grid (spans clamped by
//! [`limits`](crate::limits), at most `MAX_TABLE_SLOTS`); column widths in
//! auto and fixed layout from cells' [`intrinsic_widths`]
//! (`LayoutContext::intrinsic_widths` of each cell, never a layout);
//! laying each cell out **once** at its column width with
//! [`Sizing::Exact`](super::context::Sizing), through
//! [`LayoutContext::layout`]; row heights, `vertical-align` in cells (by
//! re-pushing the cell's fragment with its content offset, see
//! [`fragment`](super::fragment)); `border-spacing` and `border-collapse`;
//! captions. Every row and row group gets a fragment: the dump compares
//! their boxes.
//!
//! Until C3 lands, a table is zero-size.

use super::context::{IntrinsicWidths, Laid, LayoutContext, Space};
use super::placeholder;
use super::tree::{BoxId, BoxTree};
use crate::style::Styles;

/// C3's per-render memo (a table's grid and column widths), held by the
/// [`LayoutContext`].
#[derive(Debug, Default)]
pub struct Cache {}

/// Completes the table structure under `root`: wraps stray rows, cells and
/// non-table children in anonymous row groups, rows, cells and tables, with
/// styles from [`Styles::anonymous`].
pub fn fix_up(tree: &mut BoxTree, styles: &mut Styles) {
    let _ = (tree, styles);
}

/// The table's min-/max-content widths, from its columns'.
pub fn intrinsic_widths(cx: &mut LayoutContext<'_>, id: BoxId) -> IntrinsicWidths {
    let _ = (cx, id);
    IntrinsicWidths::default()
}

/// Lays out a table box (with its captions) in `space`.
pub fn layout(cx: &mut LayoutContext<'_>, id: BoxId, space: Space) -> Laid {
    let _ = space;
    placeholder::subtree(cx, id)
}
