//! Anonymous table boxes (CSS 2.1 §17.2.1): after the builder has made one
//! box per element, every table part ends up inside the structure layout
//! expects (a table's children are captions, columns and row groups, a row
//! group's are rows, a row's are cells), and every table part outside a
//! table gets an anonymous table around it.
//!
//! The fix-up cannot see the DOM, so it cannot tell white space from text:
//! a white-space-only text box between two cells is wrapped in an anonymous
//! cell like any other stray content (and text between two table parts
//! outside a table joins their anonymous table), and the grid builder drops
//! anonymous parts that hold only white space (`grid.rs`). Chrome never
//! boxes such text in the first place (`Text::TextLayoutObjectIsNeeded`);
//! the price is that real text between two orphan cells becomes a cell of
//! their row instead of splitting them into two tables.

use crate::layout::tree::{BoxId, BoxKind, BoxTree, LayoutBox};
use crate::style::{Display, Styles};

/// Completes the table structure of the whole tree. Iterative and linear:
/// each box's children are fixed once, and wrappers are visited like any
/// other box afterwards.
pub fn fix_up(tree: &mut BoxTree, styles: &mut Styles) {
    let Some(root) = tree.root() else {
        return;
    };
    let mut pending = vec![root];
    while let Some(parent) = pending.pop() {
        fix_children(tree, styles, parent);
        pending.extend(tree.children(parent));
    }
}

/// The anonymous box wrapped around a run of children that do not belong
/// where they are.
#[derive(Clone, Copy)]
enum Wrapper {
    Table,
    InlineTable,
    RowGroup,
    Row,
    Cell,
    /// An anonymous block around inline content among blocks (§9.2.1.1),
    /// in an anonymous cell the builder never saw.
    Block,
}

impl Wrapper {
    fn kind(self) -> BoxKind {
        match self {
            Wrapper::Table | Wrapper::InlineTable => BoxKind::Table,
            Wrapper::RowGroup => BoxKind::TableRowGroup,
            Wrapper::Row => BoxKind::TableRow,
            Wrapper::Cell => BoxKind::TableCell,
            Wrapper::Block => BoxKind::Block,
        }
    }

    fn display(self) -> Display {
        match self {
            Wrapper::Table => Display::Table,
            Wrapper::InlineTable => Display::InlineTable,
            Wrapper::RowGroup => Display::TableRowGroup,
            Wrapper::Row => Display::TableRow,
            Wrapper::Cell => Display::TableCell,
            Wrapper::Block => Display::Block,
        }
    }
}

fn fix_children(tree: &mut BoxTree, styles: &mut Styles, parent: BoxId) {
    let Some((kind, inline_content)) = tree.get(parent).map(|b| (b.kind, b.inline_content)) else {
        return;
    };
    match kind {
        BoxKind::Table => wrap_runs(
            tree,
            styles,
            parent,
            is_proper_table_child,
            Wrapper::RowGroup,
        ),
        BoxKind::TableRowGroup => wrap_runs(tree, styles, parent, is_row, Wrapper::Row),
        BoxKind::TableRow => wrap_runs(tree, styles, parent, is_cell, Wrapper::Cell),
        // Their other children generate nothing (§17.2.1, rule 1); the grid
        // reads only the columns.
        BoxKind::TableColumn | BoxKind::TableColumnGroup => {}
        BoxKind::Block | BoxKind::TableCell | BoxKind::TableCaption | BoxKind::Inline => {
            // A table inside inline content is inline-level, so the
            // container's children stay all inline (the box tree's
            // invariant); CSS 2.1 asks for that only inside inline boxes.
            let wrapper = if kind == BoxKind::Inline || inline_content {
                Wrapper::InlineTable
            } else {
                Wrapper::Table
            };
            wrap_runs(tree, styles, parent, is_not_table_part, wrapper);
        }
        BoxKind::Text | BoxKind::LineBreak | BoxKind::Replaced | BoxKind::Marker(_) => {}
    }
}

fn kind_of(tree: &BoxTree, id: BoxId) -> Option<BoxKind> {
    tree.get(id).map(|b| b.kind)
}

fn is_row(tree: &BoxTree, _: &Styles, id: BoxId) -> bool {
    kind_of(tree, id) == Some(BoxKind::TableRow)
}

fn is_cell(tree: &BoxTree, _: &Styles, id: BoxId) -> bool {
    kind_of(tree, id) == Some(BoxKind::TableCell)
}

fn is_proper_table_child(tree: &BoxTree, _: &Styles, id: BoxId) -> bool {
    matches!(
        kind_of(tree, id),
        Some(
            BoxKind::TableCaption
                | BoxKind::TableColumnGroup
                | BoxKind::TableColumn
                | BoxKind::TableRowGroup
        )
    )
}

/// Not a box that only makes sense inside a table.
fn is_not_table_part(tree: &BoxTree, styles: &Styles, id: BoxId) -> bool {
    !is_proper_table_child(tree, styles, id)
        && !matches!(
            kind_of(tree, id),
            Some(BoxKind::TableRow | BoxKind::TableCell)
        )
}

/// Whether `id` sits on a line rather than stacking as a block. Table
/// parts count as blocks: they end up in a block-level anonymous table.
fn is_inline_level(tree: &BoxTree, styles: &Styles, id: BoxId) -> bool {
    let Some(b) = tree.get(id) else {
        return false;
    };
    match b.kind {
        BoxKind::Text | BoxKind::LineBreak | BoxKind::Inline => true,
        BoxKind::Block | BoxKind::Table | BoxKind::Replaced => {
            styles.get(b.style).display.is_inline_level()
        }
        _ => false,
    }
}

fn is_block_level(tree: &BoxTree, styles: &Styles, id: BoxId) -> bool {
    !is_inline_level(tree, styles, id)
}

/// Wraps every maximal run of `parent`'s children for which `fits` is false
/// in a new anonymous `wrapper`. Costs the number of children.
fn wrap_runs(
    tree: &mut BoxTree,
    styles: &mut Styles,
    parent: BoxId,
    fits: fn(&BoxTree, &Styles, BoxId) -> bool,
    wrapper: Wrapper,
) {
    let Some(parent_style) = tree.get(parent).map(|b| b.style) else {
        return;
    };
    let mut next = tree.first_child(parent);
    while let Some(first) = next {
        if fits(tree, styles, first) {
            next = tree.next_sibling(first);
            continue;
        }
        let mut last = first;
        while let Some(after) = tree.next_sibling(last) {
            if fits(tree, styles, after) && !bridges(tree, styles, after, fits, wrapper) {
                break;
            }
            last = after;
        }
        next = tree.next_sibling(last);
        let style = styles.anonymous(parent_style, wrapper.display());
        let anonymous = tree.push(LayoutBox::new(wrapper.kind(), None, style));
        if !tree.wrap(parent, first, last, anonymous) {
            continue;
        }
        match wrapper {
            Wrapper::Cell => settle_block_container(tree, styles, anonymous),
            Wrapper::Block => {
                if let Some(b) = tree.get_mut(anonymous) {
                    b.inline_content = true;
                }
            }
            _ => {}
        }
    }
}

/// Whether `text` (a text box, or the anonymous block the builder put
/// around one among blocks) sits between two table parts that would
/// otherwise get a table each. White space there generates no box
/// (§17.2.1, rule 1.3), but the fix-up cannot tell it from text, so it
/// joins the run and the grid drops it if blank: `display: table-cell`
/// divs on separate source lines share one row, as in Chrome.
fn bridges(
    tree: &BoxTree,
    styles: &Styles,
    text: BoxId,
    fits: fn(&BoxTree, &Styles, BoxId) -> bool,
    wrapper: Wrapper,
) -> bool {
    let is_text = tree.get(text).is_some_and(|b| match b.kind {
        BoxKind::Text => true,
        BoxKind::Block => b.node.is_none() && b.inline_content,
        _ => false,
    });
    matches!(wrapper, Wrapper::Table | Wrapper::InlineTable)
        && is_text
        && tree
            .next_sibling(text)
            .is_some_and(|next| !fits(tree, styles, next))
}

/// Gives an anonymous cell the shape the builder gives every block
/// container: inline content flagged, or block content with its inline
/// runs in anonymous blocks (`table-cell-display-block`: a row of
/// inline-blocks, or blocks with text between them).
fn settle_block_container(tree: &mut BoxTree, styles: &mut Styles, cell: BoxId) {
    let has_block = tree
        .children(cell)
        .any(|child| is_block_level(tree, styles, child));
    if has_block {
        wrap_runs(tree, styles, cell, is_block_level, Wrapper::Block);
    } else if let Some(b) = tree.get_mut(cell) {
        b.inline_content = true;
    }
}
