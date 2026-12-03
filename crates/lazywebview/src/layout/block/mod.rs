//! The block formatting context (track C1): CSS 2.1 §9.4.1, §10.3, §10.6,
//! §8.3.1.
//!
//! Owns: laying out a block container's in-flow block children (stacking,
//! margin collapsing, clearance with `float.rs`), handing an
//! `inline_content` container's children to `inline::layout`, auto heights,
//! `box-sizing`, min/max sizes, and resolving a box's width and margins
//! from a [`Space`] (`sizing.rs`, which the other tracks call too). Blocks
//! in flow that do not establish a formatting context are laid out here
//! directly; everything else goes back through
//! [`LayoutContext::layout`].
//!
//! Until C1 lands, [`layout`] produces zero-size fragments.

use super::context::{IntrinsicWidths, Laid, LayoutContext, Space};
use super::placeholder;
use super::tree::BoxId;

/// C1's per-render memo, held by the [`LayoutContext`].
#[derive(Debug, Default)]
pub struct Cache {}

/// The intrinsic widths of a block container (a block, a table cell or a
/// caption): its widest child contribution, or its inline content's.
pub fn intrinsic_widths(cx: &mut LayoutContext<'_>, id: BoxId) -> IntrinsicWidths {
    let _ = (cx, id);
    IntrinsicWidths::default()
}

/// Lays out a block container that establishes a formatting context (the
/// root, a cell, an inline-block, a float, an `overflow: hidden` block) in
/// `space`.
pub fn layout(cx: &mut LayoutContext<'_>, id: BoxId, space: Space) -> Laid {
    let _ = space;
    placeholder::subtree(cx, id)
}
