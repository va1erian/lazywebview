//! Anonymous table boxes (CSS 2.1 §17.2.1): after the builder has made one
//! box per element, every table part ends up inside the structure layout
//! expects (a table's children are captions, columns and row groups, a row
//! group's are rows, a row's are cells), and every table part outside a
//! table gets an anonymous table around it. The builder runs this before it
//! wraps inline runs in anonymous blocks, so the anonymous cells made here
//! get theirs too.
//!
//! The builder keeps white-space-only text boxes, so a white-space-only
//! text box between two cells is wrapped in an anonymous cell like any
//! other stray content, and the grid builder drops anonymous parts that
//! hold only white space (`grid.rs`). Chrome never boxes such text in the
//! first place (`Text::TextLayoutObjectIsNeeded`). Outside a table, white
//! space between two table parts joins their anonymous table, while real
//! text splits them into two tables (`table-orphan-cells-text-between`).

use crate::dom::Document;
use crate::layout::tree::{BoxId, BoxKind, BoxTree, LayoutBox};
use crate::style::{Display, Styles, WhiteSpace};

/// Completes the table structure of the whole tree. Iterative and linear:
/// each box's children are fixed once, and wrappers are visited like any
/// other box afterwards.
pub fn fix_up(tree: &mut BoxTree, styles: &mut Styles, document: &Document) {
    let Some(root) = tree.root() else {
        return;
    };
    let mut pending = vec![root];
    while let Some(parent) = pending.pop() {
        fix_children(tree, styles, document, parent);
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
}

impl Wrapper {
    fn kind(self) -> BoxKind {
        match self {
            Wrapper::Table | Wrapper::InlineTable => BoxKind::Table,
            Wrapper::RowGroup => BoxKind::TableRowGroup,
            Wrapper::Row => BoxKind::TableRow,
            Wrapper::Cell => BoxKind::TableCell,
        }
    }

    fn display(self) -> Display {
        match self {
            Wrapper::Table => Display::Table,
            Wrapper::InlineTable => Display::InlineTable,
            Wrapper::RowGroup => Display::TableRowGroup,
            Wrapper::Row => Display::TableRow,
            Wrapper::Cell => Display::TableCell,
        }
    }
}

fn fix_children(tree: &mut BoxTree, styles: &mut Styles, document: &Document, parent: BoxId) {
    let Some(kind) = kind_of(tree, parent) else {
        return;
    };
    let mut wrap = |fits, wrapper| wrap_runs(tree, styles, document, parent, fits, wrapper);
    match kind {
        BoxKind::Table => wrap(is_proper_table_child, Wrapper::RowGroup),
        BoxKind::TableRowGroup => wrap(is_row, Wrapper::Row),
        BoxKind::TableRow => wrap(is_cell, Wrapper::Cell),
        // Their other children generate nothing (§17.2.1, rule 1); the grid
        // reads only the columns.
        BoxKind::TableColumn | BoxKind::TableColumnGroup => {}
        BoxKind::Block | BoxKind::TableCell | BoxKind::TableCaption | BoxKind::Inline => {
            // Inline-level only inside an inline box (§17.2.1, rule 3).
            let wrapper = if kind == BoxKind::Inline {
                Wrapper::InlineTable
            } else {
                Wrapper::Table
            };
            wrap(is_not_table_part, wrapper);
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

/// Wraps every maximal run of `parent`'s children for which `fits` is false
/// in a new anonymous `wrapper`. Costs the number of children.
fn wrap_runs(
    tree: &mut BoxTree,
    styles: &mut Styles,
    document: &Document,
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
            if fits(tree, styles, after) && !bridges(tree, styles, document, after, fits, wrapper) {
                break;
            }
            last = after;
        }
        next = tree.next_sibling(last);
        let style = styles.anonymous(parent_style, wrapper.display());
        let anonymous = tree.push(LayoutBox::new(wrapper.kind(), None, style));
        tree.wrap(parent, first, last, anonymous);
    }
}

/// Whether `text` is collapsible white space between two table parts that
/// would otherwise get a table each. It generates no box (§17.2.1, rule
/// 1.3), so it joins the run and the grid drops it: `display: table-cell`
/// divs on separate source lines share one row, as in Chrome.
fn bridges(
    tree: &BoxTree,
    styles: &Styles,
    document: &Document,
    text: BoxId,
    fits: fn(&BoxTree, &Styles, BoxId) -> bool,
    wrapper: Wrapper,
) -> bool {
    matches!(wrapper, Wrapper::Table | Wrapper::InlineTable)
        && is_collapsible_white_space(tree, styles, document, text)
        && tree
            .next_sibling(text)
            .is_some_and(|next| !fits(tree, styles, next))
}

fn is_collapsible_white_space(
    tree: &BoxTree,
    styles: &Styles,
    document: &Document,
    id: BoxId,
) -> bool {
    let Some(text) = tree.get(id).filter(|b| b.kind == BoxKind::Text) else {
        return false;
    };
    let collapses = matches!(
        styles.get(text.style).inherited.white_space,
        WhiteSpace::Normal | WhiteSpace::Nowrap | WhiteSpace::PreLine
    );
    let blank = text
        .node
        .and_then(|node| document.text(node))
        .is_some_and(|data| {
            data.chars()
                .all(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}'))
        });
    collapses && blank
}
