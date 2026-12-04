//! Building the box tree from the DOM and computed styles (track C1).
//!
//! One pass over the DOM makes a box per rendered element and text node
//! (`display: none` subtrees skipped, nothing deeper than
//! [`MAX_BOX_DEPTH`]), a [`BoxKind::Replaced`] box for every `<img>`
//! whatever its `display`, and list markers (`markers.rs`). A block-level
//! box inside an inline box (`<span>a<div>b</div>c</span>`) goes into the
//! nearest block container instead, and the inline boxes around it are
//! continued after it by new boxes for the same elements (CSS 2.1
//! §9.2.1.1), so an inline's element can have several boxes. Inside the
//! container the block sits in a *wrapper* per inline it left: a block box
//! for that inline's element with an anonymous style, which is the part of
//! the inline that spans the block, as in Chrome (`inline-box-around-block`:
//! `<a><img style="display:block"></a>` makes the link as wide as its
//! container and as tall as the image). An inline left empty by the block
//! that cut it is dropped: Chrome gives it no line of its own. Then
//! `table::fix_up` (C3) completes the table structure, and
//! `anonymous.rs` wraps inline runs among blocks in anonymous blocks and
//! sets [`LayoutBox::inline_content`]. That runs after the fix-up so that
//! the anonymous cells it creates get their content wrapped too.
//!
//! White-space-only text is kept (inline layout collapses it; an anonymous
//! block holding only collapsed white space has no line box, so its
//! margins collapse through). Floats do not split an inline run: a float
//! among text stays in the run, and inline layout places it.
//!
//! The walk is iterative: the DOM may be deeper than any stack.

mod anonymous;
mod markers;

#[cfg(test)]
mod tests;

use super::{BoxId, BoxKind, BoxTree, LayoutBox};
use crate::dom::{Document, Edge, NodeData, NodeId, known};
use crate::limits::{MAX_BOX_DEPTH, MAX_NODES};
use crate::style::computed::{LengthAuto, LengthPercentage};
use crate::style::{ComputedStyle, Direction, Display, Float, StyleId, Styles};

/// The box tree of `document`. Takes the styles mutably because anonymous
/// boxes get styles of their own.
pub fn build(document: &Document, styles: &mut Styles) -> BoxTree {
    let mut builder = Builder {
        document,
        tree: BoxTree::default(),
        open: Vec::new(),
        continuations: 0,
        counters: markers::Counters::default(),
    };
    if let Some(html) = document.document_element() {
        builder.walk(html, styles);
    }
    let mut tree = builder.tree;
    crate::layout::table::fix_up(&mut tree, styles, document);
    anonymous::wrap_inline_runs(&mut tree, styles);
    tree.truncate_depth(MAX_BOX_DEPTH);
    tree
}

struct Builder<'d> {
    document: &'d Document,
    tree: BoxTree,
    /// The open DOM nodes, outermost first.
    open: Vec<Open>,
    /// Continuation and wrapper boxes made so far. A block inside `n`
    /// nested inlines costs `n` of each, so a hostile page could make boxes
    /// grow as nodes times depth; past [`MAX_NODES`] blocks stay inside
    /// their inline.
    continuations: usize,
    counters: markers::Counters,
}

/// An open DOM node.
#[derive(Debug, Clone, Copy)]
struct Open {
    /// Its box, `None` if it has none.
    id: Option<BoxId>,
    /// A block cut its inline box, and this is the wrapper standing for
    /// the inline around that block: a block-level box that follows goes
    /// into it too, inline content into a continuation. The cut boxes are a
    /// run of `open` ending at the innermost one.
    cut: Option<BoxId>,
}

impl Builder<'_> {
    fn walk(&mut self, html: NodeId, styles: &mut Styles) {
        let mut walk = self.document.traverse(html);
        while let Some(edge) = walk.next() {
            let node = match edge {
                Edge::Open(node) => node,
                Edge::Close(node) => {
                    self.close_cut_inline(styles);
                    self.open.pop();
                    self.counters.close(node);
                    continue;
                }
            };
            let kind = if self.open.len() < MAX_BOX_DEPTH {
                kind_of(self.document, styles, node)
            } else {
                None
            };
            let id = kind
                .zip(styles.of(node))
                .map(|(kind, style)| self.insert(kind, node, style, styles));
            // Replaced elements and line breaks show none of their content.
            if id.is_none() || matches!(kind, Some(BoxKind::Replaced | BoxKind::LineBreak)) {
                walk.skip_subtree();
            }
            self.open.push(Open { id, cut: None });
        }
    }

    /// Makes `node`'s box and puts it in the tree.
    fn insert(
        &mut self,
        kind: BoxKind,
        node: NodeId,
        style: StyleId,
        styles: &mut Styles,
    ) -> BoxId {
        let id = self.tree.push(LayoutBox::new(kind, Some(node), style));
        let Some(parent) = self.open.len().checked_sub(1) else {
            self.tree.set_root(id);
            return id;
        };
        let block_level = is_block_level(kind, styles.get(style));
        let container = block_level
            .then(|| self.block_container_around(parent))
            .flatten();
        let into = match container {
            Some(container) => self.cut_inlines(container, parent, styles),
            None => {
                self.continue_cut_inlines(parent, styles);
                let parent_box = self.open.get(parent).and_then(|o| o.id);
                if block_level && self.is_inline(parent) {
                    parent_box.map(|inline| self.inline_block_in(inline, styles))
                } else {
                    parent_box
                }
            }
        };
        if let Some(into) = into {
            self.tree.append(into, id);
        }
        let computed = styles.get(style);
        if kind == BoxKind::Block && computed.display == Display::ListItem {
            let marker =
                self.counters
                    .marker(self.document, styles, node, computed, &mut self.tree);
            if let Some(text) = marker {
                let marker_style = styles.anonymous(style, Display::Inline);
                let marker =
                    self.tree
                        .push(LayoutBox::new(BoxKind::Marker(text), None, marker_style));
                self.tree.append(id, marker);
            }
        }
        id
    }

    /// An anonymous inline-block appended to the inline box `inline`, for a
    /// block-level box that cannot leave it (no block container encloses
    /// the inline, as inside a table part, or the continuation budget is
    /// spent): inline content then never holds a block-level box.
    fn inline_block_in(&mut self, inline: BoxId, styles: &mut Styles) -> BoxId {
        let style = self.tree.get(inline).map_or(StyleId(0), |b| b.style);
        let style = styles.anonymous(style, Display::InlineBlock);
        let wrapper = self.tree.push(LayoutBox::new(BoxKind::Block, None, style));
        self.tree.append(inline, wrapper);
        wrapper
    }

    fn is_inline(&self, index: usize) -> bool {
        self.open
            .get(index)
            .and_then(|o| o.id)
            .and_then(|id| self.tree.get(id))
            .is_some_and(|b| b.kind == BoxKind::Inline)
    }

    /// When the box at `open[parent]` is inline, the index in `open` of the
    /// block container a block-level child goes into instead.
    fn block_container_around(&self, parent: usize) -> Option<usize> {
        if !self.is_inline(parent) {
            return None;
        }
        let container = (0..parent).rev().find(|&index| !self.is_inline(index))?;
        let container_box = self
            .open
            .get(container)?
            .id
            .and_then(|id| self.tree.get(id))?;
        let block_container = matches!(
            container_box.kind,
            BoxKind::Block | BoxKind::TableCell | BoxKind::TableCaption
        );
        let affordable = self.continuations.saturating_add(parent - container) <= MAX_NODES;
        (block_container && affordable).then_some(container)
    }

    /// Marks the inline boxes between `open[container]` and `open[parent]`
    /// as cut by a block, and returns the box the block goes into: the
    /// innermost of the nested wrappers standing for them in the container,
    /// made where a box is newly cut. Cut boxes left empty are dropped.
    fn cut_inlines(
        &mut self,
        container: usize,
        parent: usize,
        styles: &mut Styles,
    ) -> Option<BoxId> {
        if let Some(wrapper) = self.open.get(parent).and_then(|o| o.cut) {
            return Some(wrapper);
        }
        let cut = container.saturating_add(1)..=parent;
        // Innermost first: dropping an inline can leave its parent empty.
        for index in cut.clone().rev() {
            if let Some(Open {
                id: Some(id),
                cut: None,
            }) = self.open.get(index).copied()
                && self.tree.first_child(id).is_none()
                && !self.has_inline_edges(id, styles)
            {
                self.tree.detach(id);
            }
        }
        let mut into = self.open.get(container)?.id?;
        for index in cut {
            let open = self.open.get(index).copied()?;
            let wrapper = match open.cut {
                Some(wrapper) => wrapper,
                None => {
                    let (node, style) = self.tree.get(open.id?).map(|b| (b.node, b.style))?;
                    let style = styles.anonymous(style, Display::Block);
                    let wrapper = self.tree.push(LayoutBox::new(BoxKind::Block, node, style));
                    self.tree.append(into, wrapper);
                    self.continuations += 1;
                    if let Some(open) = self.open.get_mut(index) {
                        open.cut = Some(wrapper);
                    }
                    wrapper
                }
            };
            into = wrapper;
        }
        Some(into)
    }

    /// An inline still cut when it closes ends with the block that cut it,
    /// unless it has an end edge: that is on a line after the block, in a
    /// continuation (`inline-box-around-block-edges`).
    fn close_cut_inline(&mut self, styles: &mut Styles) {
        let Some(index) = self.open.len().checked_sub(1) else {
            return;
        };
        let cut = self
            .open
            .get(index)
            .filter(|o| o.cut.is_some())
            .and_then(|o| o.id);
        let end_edge = cut
            .and_then(|id| self.tree.get(id))
            .is_some_and(|b| has_end_edge(styles.get(b.style)));
        if end_edge {
            self.continue_cut_inlines(index, styles);
        }
    }

    /// Whether the inline box `id` has a horizontal margin, border or
    /// padding, which makes a line box even with nothing in it (CSS 2.1
    /// §9.4.2), so it is kept when a block cuts it.
    fn has_inline_edges(&self, id: BoxId, styles: &Styles) -> bool {
        let Some(style) = self.tree.get(id).map(|b| styles.get(b.style)) else {
            return false;
        };
        // An inline's `auto` margin is 0 (§10.3.1).
        let zero_margin =
            |m| matches!(m, LengthAuto::Auto) || m == LengthAuto::Length(LengthPercentage::ZERO);
        !(zero_margin(style.margin.left)
            && zero_margin(style.margin.right)
            && style.border_width.left == 0.0
            && style.border_width.right == 0.0
            && style.padding.left == LengthPercentage::ZERO
            && style.padding.right == LengthPercentage::ZERO)
    }

    /// If the box at `open[parent]` was cut, replaces it and the cut boxes
    /// around it by continuations, so that what comes next follows the
    /// block that cut them. A continuation has no start edge: its element
    /// started before the block (`inline-box-around-block-edges`).
    fn continue_cut_inlines(&mut self, parent: usize, styles: &mut Styles) {
        if self.open.get(parent).is_none_or(|o| o.cut.is_none()) {
            return;
        }
        let first = (0..=parent)
            .rev()
            .take_while(|&index| self.open.get(index).is_some_and(|o| o.cut.is_some()))
            .last()
            .unwrap_or(parent);
        for index in first..=parent {
            let Some(cut) = self.open.get(index).and_then(|o| o.id) else {
                continue;
            };
            let Some((node, style)) = self.tree.get(cut).map(|b| (b.node, b.style)) else {
                continue;
            };
            let style = without_start_edge(styles, style);
            let continuation = self.tree.push(LayoutBox::new(BoxKind::Inline, node, style));
            let outer = index
                .checked_sub(1)
                .and_then(|i| self.open.get(i))
                .and_then(|o| o.id);
            if let Some(outer) = outer {
                self.tree.append(outer, continuation);
            }
            if let Some(open) = self.open.get_mut(index) {
                *open = Open {
                    id: Some(continuation),
                    cut: None,
                };
            }
            self.continuations += 1;
        }
    }
}

/// Whether `style` has an inline-end margin, border or padding.
fn has_end_edge(style: &ComputedStyle) -> bool {
    let (margin, border, padding) = match style.inherited.direction {
        Direction::Ltr => (
            style.margin.right,
            style.border_width.right,
            style.padding.right,
        ),
        Direction::Rtl => (
            style.margin.left,
            style.border_width.left,
            style.padding.left,
        ),
    };
    let no_margin =
        matches!(margin, LengthAuto::Auto) || margin == LengthAuto::Length(LengthPercentage::ZERO);
    !(no_margin && border == 0.0 && padding == LengthPercentage::ZERO)
}

/// `style` without its inline-start margin, border and padding, as a new
/// style; `style` itself when it has none.
fn without_start_edge(styles: &mut Styles, style: StyleId) -> StyleId {
    let mut edged = *styles.get(style);
    let (margin, border, padding) = match edged.inherited.direction {
        Direction::Ltr => (
            &mut edged.margin.left,
            &mut edged.border_width.left,
            &mut edged.padding.left,
        ),
        Direction::Rtl => (
            &mut edged.margin.right,
            &mut edged.border_width.right,
            &mut edged.padding.right,
        ),
    };
    let zero = LengthPercentage::ZERO;
    let no_margin = matches!(*margin, LengthAuto::Auto) || *margin == LengthAuto::Length(zero);
    if no_margin && *border == 0.0 && *padding == zero {
        return style;
    }
    (*margin, *border, *padding) = (LengthAuto::Length(zero), 0.0, zero);
    styles.push(edged)
}

/// Whether a box sits among blocks rather than on a line. Floats are
/// neither: they stay where the DOM puts them.
fn is_block_level(kind: BoxKind, style: &ComputedStyle) -> bool {
    matches!(kind, BoxKind::Block | BoxKind::Table | BoxKind::Replaced)
        && !style.display.is_inline_level()
        && style.float == Float::None
}

/// The kind of box `node` generates, or `None` for no box.
fn kind_of(document: &Document, styles: &Styles, node: NodeId) -> Option<BoxKind> {
    let style = styles.get(styles.of(node)?);
    let element = match &document.node(node)?.data {
        NodeData::Text(_) => return Some(BoxKind::Text),
        NodeData::Element(element) => element,
        NodeData::Document => return None,
    };
    Some(match style.display {
        Display::None => return None,
        // Scripting is on, as in the reference, so Chrome builds no box for
        // `<noscript>` although its computed display stays `inline`.
        _ if element.is_html(known::NOSCRIPT) => return None,
        _ if element.is_html(known::IMG) => BoxKind::Replaced,
        _ if element.is_html(known::BR) => BoxKind::LineBreak,
        Display::Inline => BoxKind::Inline,
        Display::Block | Display::ListItem | Display::InlineBlock | Display::FlowRoot => {
            BoxKind::Block
        }
        Display::Table | Display::InlineTable => BoxKind::Table,
        Display::TableRowGroup | Display::TableHeaderGroup | Display::TableFooterGroup => {
            BoxKind::TableRowGroup
        }
        Display::TableRow => BoxKind::TableRow,
        Display::TableColumnGroup => BoxKind::TableColumnGroup,
        Display::TableColumn => BoxKind::TableColumn,
        Display::TableCell => BoxKind::TableCell,
        Display::TableCaption => BoxKind::TableCaption,
    })
}
