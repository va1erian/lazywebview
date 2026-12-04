//! The contract every formatting context implements, and the one place
//! that dispatches to them. This file is the specification tracks C1–C4
//! code to; it is frozen after P0 (changing it needs a PLAN.md edit).
//!
//! # The two questions a box answers
//!
//! 1. **How wide could you be?** [`LayoutContext::intrinsic_widths`]: the
//!    box's min-content and max-content widths ([`IntrinsicWidths`]).
//!    Computed at most once per box per render, memoised here. **It never
//!    lays anything out**: intrinsic sizes come from intrinsic sizes of
//!    children and from measuring text, never from a trial layout. That is
//!    the rule that keeps nested tables linear: litehtml computed a cell's
//!    width by laying it out, which made 18 nested tables exponential.
//! 2. **Lay yourself out in this space.** [`LayoutContext::layout`] with a
//!    [`Space`] returns a [`Laid`]: a fragment and what the parent needs to
//!    place it. Memoised per box and per distinct `Space`, so laying a box
//!    out again in the same space is free, and capped at
//!    [`MAX_LAYOUTS_PER_BOX`] distinct spaces per box.
//!
//! # Rules for formatting contexts
//!
//! - A box that establishes an independent formatting context (table cells,
//!   captions, inline-blocks, tables, floats, replaced elements, blocks with
//!   `overflow` other than `visible`, the root) is reached **only** through
//!   [`LayoutContext::layout`] and [`LayoutContext::intrinsic_widths`],
//!   never by calling another track's function directly. That is what makes
//!   memoisation and the depth guard hold by construction. In-flow blocks
//!   that do not (they share their parent's margin collapsing and floats)
//!   are laid out by `block/` itself.
//! - No trial layouts. A context decides widths from intrinsic widths, then
//!   lays each child out once at its final width. The one sanctioned second
//!   pass is a table cell whose content has percentage heights, laid out
//!   again with `containing_height` once its row's height is known; the
//!   cache and the cap bound even that.
//! - Absolute and fixed boxes are not placed by their parent: block layout
//!   leaves an anchor ([`FragmentTree::push_anchor`]) that any context
//!   carries along with the fragment it is in, like any other child link,
//!   and the containing block places the box once its own size is final.
//! - A parent places its children: it chooses each child's offset when it
//!   pushes its own fragment ([`fragment`](super::fragment) explains why).
//!   Resolving a box's own width and horizontal margins from a [`Space`] is
//!   the box's job (CSS 2.1 §10.3), so [`Laid`] carries the used margins.
//! - Never panic, never produce NaN or infinity: lengths from the page go
//!   through [`clamp_px`] (which
//!   [`LengthPercentage::resolve`](crate::style::computed::LengthPercentage::resolve)
//!   already does). The dispatch here
//!   sanitises what a context returns as a last line of defence.
//!
//! # Who owns what (PLAN.md, "Module ownership")
//!
//! | File | Track | Provides |
//! |---|---|---|
//! | `context.rs`, `fragment.rs`, `tree/mod.rs` | frozen at P0 | this contract |
//! | `tree/build.rs`, `block/`, `replaced.rs` | C1 | box tree, block formatting context, margin collapsing, width resolution from a [`Space`] and intrinsic contributions (`block/sizing.rs`, called by every track), replaced sizing |
//! | `inline/` | C2 | inline formatting context, line breaking, text measurement |
//! | `table/` | C3 | anonymous table boxes, column widths, rows, cells, `border-collapse` |
//! | `float.rs`, `list.rs` | C4 | float placement and exclusions, list markers |
//! | `placeholder.rs` | P0 | zero-size layout; each track stops calling it, the last deletes it |

use super::fragment::{Child, FragmentId, FragmentTree};
use super::tree::{BoxId, BoxKind, BoxTree};
use super::{block, inline, placeholder, replaced, table};
use crate::dom::Document;
use crate::geom::{Edges, Size};
use crate::host::Host;
use crate::limits::{MAX_BOX_DEPTH, MAX_LAYOUTS_PER_BOX, clamp_px};
use crate::style::Styles;

/// A box's min-content and max-content widths (CSS Sizing 3 §5): the
/// narrowest it can be without overflowing (its widest unbreakable piece)
/// and the width it takes with no line wrapped.
///
/// They are the widths of the box's **border box when its `width` is
/// `auto`**: content plus its own horizontal padding and borders, *without*
/// applying its own `width`, `min-width` or `max-width` and without its
/// margins. Callers apply those, because they apply them differently: a
/// block in flow clamps by them, a table cell treats `width` as a minimum
/// against min-content (`table-min-content-wins`), a percentage `width` is
/// ignored in intrinsic sizing but a percentage `max-width` on an image
/// makes its min-content contribution zero. C1 provides the common
/// "contribution" function in `block/sizing.rs`. Percentage paddings count
/// as 0 here.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct IntrinsicWidths {
    pub min: f32,
    pub max: f32,
}

impl IntrinsicWidths {
    /// Clamped finite, non-negative, and `min <= max`.
    fn sanitised(self) -> Self {
        let min = clamp_px(self.min).max(0.0);
        IntrinsicWidths {
            min,
            max: clamp_px(self.max).max(min),
        }
    }
}

/// How the box's `width: auto` is resolved.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sizing {
    /// Fill the available width, less margins (a block in normal flow,
    /// CSS 2.1 §10.3.3).
    Stretch,
    /// Shrink to fit: `min(max(min-content, available), max-content)`, less
    /// margins (floats, inline-blocks, tables, §10.3.5).
    FitContent,
    /// The parent has decided the border-box width (a table cell's column
    /// width): use it, ignoring the box's own `width`/`min-*`/`max-*`.
    Exact(f32),
}

/// The space a box is laid out in. Equal spaces give equal layouts, which
/// is what the memo relies on: put nothing here that does not change the
/// result.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Space {
    /// The containing block's content width: the base of percentage widths,
    /// margins and paddings.
    pub containing_width: f32,
    /// The width the box's margin box may take: the containing width, less
    /// what floats beside it take.
    pub available_width: f32,
    /// The containing block's height when definite: the base of percentage
    /// heights. `None` makes them `auto`.
    pub containing_height: Option<f32>,
    pub sizing: Sizing,
}

impl Space {
    fn sanitised(self) -> Self {
        let sizing = match self.sizing {
            Sizing::Exact(width) => Sizing::Exact(clamp_px(width).max(0.0)),
            other => other,
        };
        Space {
            containing_width: clamp_px(self.containing_width).max(0.0),
            available_width: clamp_px(self.available_width).max(0.0),
            containing_height: self.containing_height.map(|h| clamp_px(h).max(0.0)),
            sizing,
        }
    }
}

/// A box laid out: what its parent needs to place it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Laid {
    /// The box's fragment (its border box), with its subtree.
    pub fragment: FragmentId,
    /// The border-box size; the same as the fragment's.
    pub size: Size,
    /// Used margins, `auto` resolved. Vertical margins are as computed: the
    /// parent collapses them.
    pub margin: Edges<f32>,
    /// The first and last baselines, from the border-box top, when the box
    /// has line boxes (or a table, its first row's): what an inline-block
    /// is aligned by on its line, and what `vertical-align: baseline`
    /// aligns cells by.
    pub baselines: Option<Baselines>,
}

/// First and last baseline, in px from the border-box top.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Baselines {
    pub first: f32,
    pub last: f32,
}

/// Everything layout reads and the memo tables, for one render.
pub struct LayoutContext<'a> {
    pub document: &'a Document,
    pub styles: &'a Styles,
    pub boxes: &'a BoxTree,
    pub host: &'a mut dyn Host,
    /// The viewport, for `vw`/`vh` and the root's containing block.
    pub viewport: Size,
    /// Where fragments are pushed.
    pub fragments: FragmentTree,
    /// Per-track caches. Each track defines its own `Cache` type (measured
    /// text runs, a table's grid…) and may change it freely; the context
    /// only holds it.
    pub block_cache: block::Cache,
    pub inline_cache: inline::Cache,
    pub table_cache: table::Cache,
    intrinsic: Vec<Option<IntrinsicWidths>>,
    /// Per box, its layouts so far: the space and the height it was forced
    /// to, if any ([`layout_at_height`](Self::layout_at_height)).
    laid: Vec<Vec<(Space, Option<f32>, Laid)>>,
    depth: usize,
}

impl<'a> LayoutContext<'a> {
    pub fn new(
        document: &'a Document,
        styles: &'a Styles,
        boxes: &'a BoxTree,
        host: &'a mut dyn Host,
        viewport: Size,
    ) -> Self {
        LayoutContext {
            document,
            styles,
            boxes,
            host,
            viewport,
            fragments: FragmentTree::default(),
            block_cache: block::Cache::default(),
            inline_cache: inline::Cache::default(),
            table_cache: table::Cache::default(),
            intrinsic: vec![None; boxes.len()],
            laid: vec![Vec::new(); boxes.len()],
            depth: 0,
        }
    }

    /// The min-/max-content widths of `id` (see [`IntrinsicWidths`]),
    /// computed once per render.
    pub fn intrinsic_widths(&mut self, id: BoxId) -> IntrinsicWidths {
        if let Some(Some(known)) = self.intrinsic.get(id.index()) {
            return *known;
        }
        let Some(kind) = self.boxes.get(id).map(|b| b.kind) else {
            return IntrinsicWidths::default();
        };
        if self.depth >= 2 * MAX_BOX_DEPTH {
            return IntrinsicWidths::default();
        }
        self.depth += 1;
        let widths = match kind {
            BoxKind::Block | BoxKind::TableCell | BoxKind::TableCaption => {
                block::intrinsic_widths(self, id)
            }
            BoxKind::Table => table::intrinsic_widths(self, id),
            BoxKind::Replaced => replaced::intrinsic_widths(self, id),
            // Inline-level content is measured by its block container, and
            // table parts by their table; asked directly, they have none.
            _ => IntrinsicWidths::default(),
        }
        .sanitised();
        self.depth -= 1;
        if let Some(slot) = self.intrinsic.get_mut(id.index()) {
            *slot = Some(widths);
        }
        widths
    }

    /// Lays `id` out in `space`, or returns the layout it already has for an
    /// equal space. Past [`MAX_LAYOUTS_PER_BOX`] distinct spaces, the most
    /// recent layout is returned: wrong for a pathological page, but bounded.
    pub fn layout(&mut self, id: BoxId, space: Space) -> Laid {
        self.layout_memoised(id, space, None)
    }

    /// Lays the block container `id` out in `space` with its border box
    /// `height` high whatever its content, clamped by its `min-height` and
    /// `max-height`: an absolutely positioned box with `top` and `bottom`
    /// and an `auto` height (§10.6.4). Memoised like [`layout`](Self::layout);
    /// any other kind of box is laid out as `layout` would.
    pub fn layout_at_height(&mut self, id: BoxId, space: Space, height: f32) -> Laid {
        let is_block = self.boxes.get(id).map(|b| b.kind) == Some(BoxKind::Block);
        let height = is_block.then(|| clamp_px(height).max(0.0));
        self.layout_memoised(id, space, height)
    }

    fn layout_memoised(&mut self, id: BoxId, space: Space, height: Option<f32>) -> Laid {
        let space = space.sanitised();
        let cached = self.laid.get(id.index());
        let equal = |(s, h, _): &&(Space, Option<f32>, Laid)| *s == space && *h == height;
        if let Some((_, _, laid)) = cached.and_then(|c| c.iter().find(equal)) {
            return *laid;
        }
        if let Some((_, _, laid)) = cached
            .filter(|c| c.len() >= MAX_LAYOUTS_PER_BOX)
            .and_then(|c| c.last())
        {
            return *laid;
        }
        let laid = self.dispatch(id, space, height);
        if let Some(entries) = self.laid.get_mut(id.index()) {
            entries.push((space, height, laid));
        }
        laid
    }

    fn dispatch(&mut self, id: BoxId, space: Space, height: Option<f32>) -> Laid {
        let kind = self.boxes.get(id).map(|b| b.kind);
        if kind.is_none() || self.depth >= 2 * MAX_BOX_DEPTH {
            return placeholder::empty(self, id);
        }
        self.depth += 1;
        let laid = match kind {
            Some(BoxKind::Block | BoxKind::TableCell | BoxKind::TableCaption) => {
                block::layout(self, id, space, height)
            }
            Some(BoxKind::Table) => table::layout(self, id, space),
            Some(BoxKind::Replaced) => replaced::layout(self, id, space),
            // Not an independent formatting context: its parent's context
            // lays it out. Asked directly, it is empty.
            _ => placeholder::empty(self, id),
        };
        self.depth -= 1;
        Laid {
            size: Size {
                width: clamp_px(laid.size.width).max(0.0),
                height: clamp_px(laid.size.height).max(0.0),
            },
            margin: Edges {
                top: clamp_px(laid.margin.top),
                right: clamp_px(laid.margin.right),
                bottom: clamp_px(laid.margin.bottom),
                left: clamp_px(laid.margin.left),
            },
            ..laid
        }
    }

    /// Lays out the whole tree: the root box in the viewport.
    pub fn layout_root(&mut self) {
        let Some(root) = self.boxes.root() else {
            return;
        };
        let width = self.viewport.width;
        let laid = self.layout(
            root,
            Space {
                containing_width: width,
                available_width: width,
                containing_height: Some(self.viewport.height),
                sizing: Sizing::Stretch,
            },
        );
        let root = Child {
            offset: crate::geom::Point {
                x: laid.margin.left,
                y: laid.margin.top,
            },
            fragment: laid.fragment,
        };
        let root = block::place_in_viewport(self, root);
        self.fragments.set_root(root);
    }
}
