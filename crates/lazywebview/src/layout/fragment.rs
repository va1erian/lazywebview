//! The fragment tree: layout's result, read by paint and by the dump.
//!
//! Fragments live in one arena and are immutable once pushed. A fragment's
//! children are [`Child`] links that carry the child's **offset from the
//! parent's border-box top-left**; a fragment knows its size but not where
//! it is. So a parent places a child after laying it out (margin collapsing,
//! `vertical-align` in a cell, an inline-block on its line) by choosing the
//! offset when it pushes itself, a subtree never has to be translated, and a
//! memoised layout result can be placed anywhere. Page coordinates are
//! summed once, by [`FragmentTree::walk`].
//!
//! Children are pushed before their parent, so every link points to a lower
//! index: the arena cannot hold a cycle.
//!
//! What the dump (and so the scoreboard) reads, which every formatting
//! context must therefore produce:
//!
//! - Every box generated for an element yields at least one
//!   [`FragmentKind::Box`] with the element's [`NodeId`], table rows and row
//!   groups included. The element's `box` in the dump is the union of all of
//!   them: an inline split over three lines pushes three, the non-first
//!   pieces with zero left border/padding and the non-last with zero right.
//! - A [`FragmentKind::Box`] carries the *used* margins, borders and
//!   paddings (auto margins resolved, percentages resolved), which the dump
//!   reports as the element's computed margins and paddings, as Chrome's
//!   `getComputedStyle` does.
//! - Text is one [`FragmentKind::Text`] per text node per line (more if a
//!   track needs them; the dump reports each one as a rectangle of its own,
//!   cutting out the spaces Chrome gives fragments of their own, measured
//!   through the host: see `dump::text_rects`). Its rectangle is
//!   the glyphs' extent: as wide as the measured advance and
//!   ascent + descent high, *not* the line height; its `baseline` is the
//!   ascent. Collapsed-away white space produces no fragment.
//!
//! An absolutely positioned or fixed box leaves an *anchor* where it was met
//! in flow ([`FragmentTree::push_anchor`]): an empty fragment whose link
//! offset is the box's static position. The anchor travels with the
//! subtree it is in, through caches and re-pushes, until the box's
//! containing block, laid out, finds it and places the box (`block/`).
//! [`FragmentTree::walk`] never enters an anchor, so nothing but layout
//! sees one.

use std::collections::HashSet;
use std::ops::Range;

use crate::dom::NodeId;
use crate::geom::{Edges, Point, Size};
use crate::host::FontId;
use crate::layout::tree::BoxId;
use crate::limits::clamp_px;
use crate::style::StyleId;

/// A fragment's index in its [`FragmentTree`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FragmentId(pub u32);

/// A child link: the child and where its border box's top-left is, relative
/// to the parent's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Child {
    pub offset: Point,
    pub fragment: FragmentId,
}

/// A box's used margins, border widths and paddings, in px.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BoxEdges {
    pub margin: Edges<f32>,
    pub border: Edges<f32>,
    pub padding: Edges<f32>,
}

/// What a fragment is.
#[derive(Debug, Clone, PartialEq)]
pub enum FragmentKind {
    /// A box's border box (or one line's piece of an inline box).
    Box { layout_box: BoxId, edges: BoxEdges },
    /// A line box. Its children are the text and inline pieces on it.
    Line {
        /// From the line box's top.
        baseline: f32,
        /// The line ends at a forced break (`<br>`, a preserved newline),
        /// not a soft wrap: copying text puts a newline after it.
        forced_break: bool,
    },
    /// Text on one line, in one face and colour.
    Text {
        /// The text as drawn (white space collapsed, `text-transform`
        /// applied), in [`FragmentTree::text`].
        text: Range<u32>,
        font: FontId,
        font_size: f32,
        /// From the fragment's top: the ascent.
        baseline: f32,
        /// Extra advance per space from `text-align: justify`, on top of
        /// the style's `word-spacing`.
        justify: f32,
    },
}

/// One fragment.
#[derive(Debug, Clone, PartialEq)]
pub struct Fragment {
    pub kind: FragmentKind,
    /// The element or text node it was laid out for; `None` for anonymous
    /// boxes, line boxes and markers.
    pub node: Option<NodeId>,
    /// The style paint reads (a text fragment's is its parent element's).
    pub style: StyleId,
    pub size: Size,
    kids: Range<u32>,
    /// An out-of-flow box's anchor ([`FragmentTree::push_anchor`]).
    anchor: bool,
    /// Whether this fragment is an anchor or has one below it.
    holds_anchor: bool,
    /// The same, counting only the anchors of `absolute` boxes.
    holds_absolute: bool,
}

/// One step of [`FragmentTree::walk`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Visit {
    /// A fragment, and its border box's top-left in page coordinates.
    Enter(FragmentId, Point),
    /// Its subtree is done.
    Leave(FragmentId),
}

/// All fragments of one layout.
#[derive(Debug, Default)]
pub struct FragmentTree {
    fragments: Vec<Fragment>,
    links: Vec<Child>,
    text: String,
    root: Option<Child>,
    /// The `<img>` elements whose layout used the natural size the host
    /// reported (no `width`/`height` fixed it), so a host must lay the page
    /// out again when that image arrives, not just repaint.
    image_dependencies: HashSet<NodeId>,
}

impl FragmentTree {
    /// Adds a fragment whose children are `kids`, and returns its id. Sizes
    /// are clamped to `0..=MAX_COORDINATE`; a link to a fragment that does
    /// not exist yet is dropped.
    pub fn push(
        &mut self,
        kind: FragmentKind,
        node: Option<NodeId>,
        style: StyleId,
        size: Size,
        kids: &[Child],
    ) -> FragmentId {
        let id = u32::try_from(self.fragments.len()).unwrap_or(u32::MAX);
        let start = u32::try_from(self.links.len()).unwrap_or(u32::MAX);
        self.links
            .extend(kids.iter().filter(|kid| kid.fragment.0 < id));
        let end = u32::try_from(self.links.len()).unwrap_or(u32::MAX);
        let linked = self.links.get(start as usize..end as usize).unwrap_or(&[]);
        let holds_anchor = linked.iter().any(|kid| self.holds_anchor(kid.fragment));
        let holds_absolute = linked.iter().any(|kid| self.holds_absolute(kid.fragment));
        let size = Size {
            width: clamp_px(size.width).max(0.0),
            height: clamp_px(size.height).max(0.0),
        };
        self.fragments.push(Fragment {
            kind,
            node,
            style,
            size,
            kids: start..end,
            anchor: false,
            holds_anchor,
            holds_absolute,
        });
        FragmentId(id)
    }

    /// Adds the anchor of the out-of-flow box `layout_box` styled `style`
    /// (`fixed` or `absolute`): an empty fragment that [`walk`](Self::walk)
    /// skips.
    pub fn push_anchor(&mut self, layout_box: BoxId, style: StyleId, fixed: bool) -> FragmentId {
        let kind = FragmentKind::Box {
            layout_box,
            edges: BoxEdges::default(),
        };
        let id = self.push(kind, None, style, Size::default(), &[]);
        if let Some(fragment) = self.fragments.get_mut(id.0 as usize) {
            fragment.anchor = true;
            fragment.holds_anchor = true;
            fragment.holds_absolute = !fixed;
        }
        id
    }

    /// Whether `id` is an anchor.
    pub fn is_anchor(&self, id: FragmentId) -> bool {
        self.get(id).is_some_and(|f| f.anchor)
    }

    /// Whether `id` is an anchor or has one in its subtree.
    pub fn holds_anchor(&self, id: FragmentId) -> bool {
        self.get(id).is_some_and(|f| f.holds_anchor)
    }

    /// Whether `id` is the anchor of an `absolute` box or has one in its
    /// subtree.
    pub fn holds_absolute(&self, id: FragmentId) -> bool {
        self.get(id).is_some_and(|f| f.holds_absolute)
    }

    /// Stores text for a [`FragmentKind::Text`].
    pub fn push_text(&mut self, text: &str) -> Range<u32> {
        let start = u32::try_from(self.text.len()).unwrap_or(u32::MAX);
        self.text.push_str(text);
        start..u32::try_from(self.text.len()).unwrap_or(u32::MAX)
    }

    /// Text stored by [`push_text`](Self::push_text); empty for a range
    /// that is not.
    pub fn text(&self, range: &Range<u32>) -> &str {
        self.text
            .get(range.start as usize..range.end as usize)
            .unwrap_or("")
    }

    pub fn get(&self, id: FragmentId) -> Option<&Fragment> {
        self.fragments.get(id.0 as usize)
    }

    /// The children of `id`, in the order they were pushed: document order,
    /// which is also the order paint reads them in.
    pub fn kids(&self, id: FragmentId) -> &[Child] {
        self.get(id)
            .and_then(|f| self.links.get(f.kids.start as usize..f.kids.end as usize))
            .unwrap_or(&[])
    }

    pub fn len(&self) -> usize {
        self.fragments.len()
    }

    pub fn is_empty(&self) -> bool {
        self.fragments.is_empty()
    }

    /// The root fragment and where it is on the page (its margins).
    pub fn root(&self) -> Option<Child> {
        self.root
    }

    pub fn set_root(&mut self, root: Child) {
        self.root = Some(root);
    }

    /// Records that `image`'s layout used its natural size (C1 calls this
    /// when [`Host::image_size`](crate::Host::image_size) decided a size).
    pub fn note_image_dependency(&mut self, image: NodeId) {
        self.image_dependencies.insert(image);
    }

    /// Whether `image`'s layout used its natural size.
    pub fn depends_on_image(&self, image: NodeId) -> bool {
        self.image_dependencies.contains(&image)
    }

    /// Every fragment reachable from the root but anchors, depth first in
    /// child order, with page coordinates. Iterative; and since a buggy layout could
    /// link one fragment from several parents, the walk stops after as many
    /// visits as there are fragments, which a tree never exceeds.
    pub fn walk(&self) -> Walk<'_> {
        Walk {
            tree: self,
            stack: Vec::new(),
            pending: self.root.map(|root| (root.fragment, root.offset)),
            budget: self.fragments.len(),
        }
    }

    /// The scrollable size of the page: the extent of every fragment from
    /// the origin, and at least `viewport`.
    pub fn page_size(&self, viewport: Size) -> Size {
        let mut extent = viewport;
        for visit in self.walk() {
            if let Visit::Enter(id, origin) = visit
                && let Some(fragment) = self.get(id)
            {
                let right = clamp_px(origin.x + fragment.size.width);
                let bottom = clamp_px(origin.y + fragment.size.height);
                extent.width = extent.width.max(right);
                extent.height = extent.height.max(bottom);
            }
        }
        extent
    }
}

/// The iterator of [`FragmentTree::walk`].
pub struct Walk<'a> {
    tree: &'a FragmentTree,
    /// Open fragments: id, origin, index of the next child to enter.
    stack: Vec<(FragmentId, Point, usize)>,
    pending: Option<(FragmentId, Point)>,
    budget: usize,
}

impl Iterator for Walk<'_> {
    type Item = Visit;

    fn next(&mut self) -> Option<Visit> {
        loop {
            // Once the budget is spent nothing more is entered, but every
            // fragment already entered is still left, so a consumer keeping
            // a stack of its own stays balanced.
            if let Some((id, origin)) = self.pending.take()
                && self.budget > 0
                && self.tree.get(id).is_some()
            {
                self.budget -= 1;
                self.stack.push((id, origin, 0));
                return Some(Visit::Enter(id, origin));
            }
            let (id, origin, next) = self.stack.last_mut()?;
            match self.tree.kids(*id).get(*next) {
                Some(child) if self.tree.is_anchor(child.fragment) => *next += 1,
                Some(child) => {
                    *next += 1;
                    let at = Point {
                        x: clamp_px(origin.x + child.offset.x),
                        y: clamp_px(origin.y + child.offset.y),
                    };
                    self.pending = Some((child.fragment, at));
                }
                None => {
                    let id = *id;
                    self.stack.pop();
                    return Some(Visit::Leave(id));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
