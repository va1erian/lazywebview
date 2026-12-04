//! The box tree: what CSS generates from the DOM before anything is
//! measured (CSS 2.1 §9.2, §17.2).
//!
//! An arena like the DOM's, addressed by [`BoxId`], with parent / first
//! child / last child / next sibling links so the builder and the table
//! fix-up can insert anonymous wrappers. Invariants the builders establish
//! and every formatting context relies on:
//!
//! - A block container's children are either all block-level or all
//!   inline-level ([`LayoutBox::inline_content`] says which); mixed content
//!   is wrapped in anonymous blocks (§9.2.1.1).
//! - Table structure is complete: a [`BoxKind::Table`]'s children are
//!   captions, column groups, columns and row groups; a row group's are
//!   rows; a row's are cells (§17.2.1, done by `table::fix_up`).
//! - No box is deeper than [`MAX_BOX_DEPTH`](crate::limits::MAX_BOX_DEPTH);
//!   that is what bounds every recursion over this tree.
//! - Every box has a style; anonymous ones get one from
//!   [`Styles::anonymous`](crate::style::Styles::anonymous).
//!
//! Owner: track C1 (the builder in `build.rs`); track C3 owns the table
//! fix-up that runs on it. The types here are the frozen part.

pub mod build;

use crate::dom::NodeId;
use crate::style::StyleId;

/// A box's index in its [`BoxTree`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BoxId(pub u32);

impl BoxId {
    /// The index into side tables parallel to the tree (caches).
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// What a box is, which decides the formatting context that lays it out
/// ([`LayoutContext::layout`](super::LayoutContext::layout) dispatches on
/// it). Whether it is block- or inline-level is its style's `display`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxKind {
    /// A block container: `block`, `list-item`, `inline-block`, `flow-root`,
    /// anonymous blocks. Laid out by `block/`.
    Block,
    /// A table cell: a block container the table sizes and places.
    TableCell,
    /// A table caption: a block container above or below the grid.
    TableCaption,
    /// An inline box (`<span>`, `<a>`, `<font>`): its pieces are laid out
    /// by the inline formatting context of the nearest block container.
    Inline,
    /// A run of text: the DOM text node in [`LayoutBox::node`].
    Text,
    /// `<br>`: a forced line break.
    LineBreak,
    /// `<img>` and other replaced content. Laid out by `replaced.rs`.
    Replaced,
    /// `table` / `inline-table` (the table wrapper box with the grid inside
    /// it). Laid out by `table/`.
    Table,
    TableRowGroup,
    TableRow,
    TableColumnGroup,
    TableColumn,
    /// An outside list marker, generated for a `list-item`; `list.rs` lays
    /// it out.
    Marker(MarkerText),
}

/// Where a marker's string is in the tree's marker text
/// ([`BoxTree::marker_text`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarkerText {
    start: u32,
    end: u32,
}

/// One box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutBox {
    pub kind: BoxKind,
    /// The element or text node it was generated for; `None` for an
    /// anonymous box.
    pub node: Option<NodeId>,
    pub style: StyleId,
    /// For a block container: its children are inline-level, so it holds
    /// an inline formatting context.
    pub inline_content: bool,
    parent: Option<BoxId>,
    first_child: Option<BoxId>,
    last_child: Option<BoxId>,
    previous_sibling: Option<BoxId>,
    next_sibling: Option<BoxId>,
}

impl LayoutBox {
    pub fn new(kind: BoxKind, node: Option<NodeId>, style: StyleId) -> Self {
        LayoutBox {
            kind,
            node,
            style,
            inline_content: false,
            parent: None,
            first_child: None,
            last_child: None,
            previous_sibling: None,
            next_sibling: None,
        }
    }
}

/// The box tree of one document.
#[derive(Debug, Default)]
pub struct BoxTree {
    boxes: Vec<LayoutBox>,
    root: Option<BoxId>,
    /// Marker strings, back to back.
    marker_text: String,
}

impl BoxTree {
    /// The root box (the `<html>` element's), if the document has one.
    pub fn root(&self) -> Option<BoxId> {
        self.root
    }

    pub fn set_root(&mut self, root: BoxId) {
        self.root = Some(root);
    }

    /// How many boxes there are: the length of a side table by [`BoxId`].
    pub fn len(&self) -> usize {
        self.boxes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.boxes.is_empty()
    }

    pub fn get(&self, id: BoxId) -> Option<&LayoutBox> {
        self.boxes.get(id.index())
    }

    pub fn get_mut(&mut self, id: BoxId) -> Option<&mut LayoutBox> {
        self.boxes.get_mut(id.index())
    }

    /// Adds a box with no parent. The box count is bounded by the node
    /// count plus the anonymous boxes, at most a few per node.
    pub fn push(&mut self, layout_box: LayoutBox) -> BoxId {
        let id = BoxId(u32::try_from(self.boxes.len()).unwrap_or(u32::MAX));
        self.boxes.push(layout_box);
        id
    }

    pub fn parent(&self, id: BoxId) -> Option<BoxId> {
        self.get(id)?.parent
    }

    pub fn first_child(&self, id: BoxId) -> Option<BoxId> {
        self.get(id)?.first_child
    }

    pub fn next_sibling(&self, id: BoxId) -> Option<BoxId> {
        self.get(id)?.next_sibling
    }

    /// The children of `id`, first to last.
    pub fn children(&self, id: BoxId) -> impl Iterator<Item = BoxId> + '_ {
        std::iter::successors(self.first_child(id), |&child| self.next_sibling(child))
    }

    /// Makes `child`, which must have no parent yet, the last child of
    /// `parent`. Returns `false` (and does nothing) otherwise, or if
    /// `parent` is inside `child`'s subtree, which would make a cycle.
    pub fn append(&mut self, parent: BoxId, child: BoxId) -> bool {
        let Some(last) = self.get(parent).map(|p| p.last_child) else {
            return false;
        };
        let fresh = self.get(child).is_some_and(|c| c.parent.is_none());
        if !fresh || parent == child || self.root == Some(child) || self.is_inside(parent, child) {
            return false;
        }
        match last {
            Some(last) => self.set_next(last, Some(child)),
            None => self.set_first(parent, Some(child)),
        }
        self.set_last(parent, Some(child));
        if let Some(c) = self.get_mut(child) {
            c.parent = Some(parent);
            c.previous_sibling = last;
        }
        true
    }

    /// Takes `id` out of its parent's children, with its subtree; it can
    /// then be appended again. Returns `false` if it has no parent.
    pub fn detach(&mut self, id: BoxId) -> bool {
        let Some((parent, before, after)) = self
            .get(id)
            .and_then(|b| Some((b.parent?, b.previous_sibling, b.next_sibling)))
        else {
            return false;
        };
        match before {
            Some(before) => self.set_next(before, after),
            None => self.set_first(parent, after),
        }
        match after {
            Some(after) => {
                if let Some(a) = self.get_mut(after) {
                    a.previous_sibling = before;
                }
            }
            None => self.set_last(parent, before),
        }
        if let Some(b) = self.get_mut(id) {
            b.parent = None;
            b.previous_sibling = None;
            b.next_sibling = None;
        }
        true
    }

    /// Moves the run of `parent`'s children from `first` to `last`
    /// (inclusive, in order) into `wrapper`, which must be fresh, and puts
    /// `wrapper` where the run was: how anonymous block and table boxes are
    /// inserted. Costs the length of the run. Returns `false` (and does
    /// nothing) if `first..=last` is not a run of `parent`'s children.
    pub fn wrap(&mut self, parent: BoxId, first: BoxId, last: BoxId, wrapper: BoxId) -> bool {
        let fresh = self
            .get(wrapper)
            .is_some_and(|w| w.parent.is_none() && w.first_child.is_none());
        if !fresh || wrapper == parent || self.parent(first) != Some(parent) {
            return false;
        }
        if !std::iter::successors(Some(first), |&id| self.next_sibling(id)).any(|id| id == last) {
            return false;
        }
        let before = self.get(first).and_then(|f| f.previous_sibling);
        let after = self.next_sibling(last);
        let mut next = Some(first);
        while let Some(id) = next {
            next = if id == last {
                None
            } else {
                self.next_sibling(id)
            };
            if let Some(b) = self.get_mut(id) {
                b.parent = Some(wrapper);
            }
        }
        self.set_next(last, None);
        if let Some(f) = self.get_mut(first) {
            f.previous_sibling = None;
        }
        if let Some(w) = self.get_mut(wrapper) {
            w.parent = Some(parent);
            w.first_child = Some(first);
            w.last_child = Some(last);
            w.previous_sibling = before;
            w.next_sibling = after;
        }
        match before {
            Some(before) => self.set_next(before, Some(wrapper)),
            None => self.set_first(parent, Some(wrapper)),
        }
        match after {
            Some(after) => {
                if let Some(a) = self.get_mut(after) {
                    a.previous_sibling = Some(wrapper);
                }
            }
            None => self.set_last(parent, Some(wrapper)),
        }
        true
    }

    /// Whether `ancestor` is a proper ancestor of `id`. Only a box with
    /// children can be one, so the common case costs nothing; the walk is
    /// capped at the box count in case the tree is already broken.
    fn is_inside(&self, id: BoxId, ancestor: BoxId) -> bool {
        if self.first_child(ancestor).is_none() {
            return false;
        }
        std::iter::successors(self.parent(id), |&up| self.parent(up))
            .take(self.boxes.len())
            .any(|up| up == ancestor)
    }

    /// Cuts every box deeper than `max` (the root is at depth 1) out of
    /// the tree. The builder bounds depth as it goes, but table fix-up
    /// wraps boxes in anonymous ones and can push a subtree past it; layout
    /// recurses per level, so the bound is restored before layout runs.
    pub fn truncate_depth(&mut self, max: usize) {
        let Some(root) = self.root else {
            return;
        };
        let mut stack = vec![(root, 1)];
        while let Some((id, depth)) = stack.pop() {
            if depth >= max {
                self.set_first(id, None);
                self.set_last(id, None);
                continue;
            }
            stack.extend(self.children(id).map(|child| (child, depth + 1)));
        }
    }

    fn set_first(&mut self, parent: BoxId, child: Option<BoxId>) {
        if let Some(p) = self.get_mut(parent) {
            p.first_child = child;
        }
    }

    fn set_last(&mut self, parent: BoxId, child: Option<BoxId>) {
        if let Some(p) = self.get_mut(parent) {
            p.last_child = child;
        }
    }

    fn set_next(&mut self, id: BoxId, next: Option<BoxId>) {
        if let Some(b) = self.get_mut(id) {
            b.next_sibling = next;
        }
    }

    /// Stores a marker string for a [`BoxKind::Marker`] to carry.
    pub fn push_marker_text(&mut self, text: &str) -> MarkerText {
        let start = u32::try_from(self.marker_text.len()).unwrap_or(u32::MAX);
        self.marker_text.push_str(text);
        let end = u32::try_from(self.marker_text.len()).unwrap_or(u32::MAX);
        MarkerText { start, end }
    }

    /// The text of a marker.
    pub fn marker_text(&self, text: MarkerText) -> &str {
        self.marker_text
            .get(text.start as usize..text.end as usize)
            .unwrap_or("")
    }
}

#[cfg(test)]
mod tests;
