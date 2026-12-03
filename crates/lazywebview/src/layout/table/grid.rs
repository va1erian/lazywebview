//! The table grid, by the HTML spec's table model: the rows in visual
//! order, which slots each cell covers, and the columns `<col>` and
//! `<colgroup>` define.
//!
//! Bounded by construction: spans are clamped by `limits.rs`, a rowspan
//! stops at the end of its row group, and a cell that would take the grid
//! past [`MAX_TABLE_SLOTS`] is left out, so building costs at most the
//! slot count.

use std::ops::Range;

use crate::dom::{Document, known};
use crate::layout::tree::{BoxId, BoxKind, BoxTree};
use crate::limits::{MAX_COLSPAN, MAX_ROWSPAN, MAX_TABLE_SLOTS, clamp_span};
use crate::style::{Display, Styles};

/// A cell and the slots it covers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cell {
    pub id: BoxId,
    pub row: usize,
    pub column: usize,
    pub row_span: usize,
    pub column_span: usize,
}

impl Cell {
    pub fn rows(&self) -> Range<usize> {
        self.row..self.row + self.row_span
    }

    pub fn columns(&self) -> Range<usize> {
        self.column..self.column + self.column_span
    }
}

/// A row group and the rows it holds.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub id: BoxId,
    pub rows: Range<usize>,
}

/// A `<col>` or `<colgroup>` and the columns it covers.
#[derive(Debug, Clone, PartialEq)]
pub struct ColumnBox {
    pub id: BoxId,
    pub columns: Range<usize>,
    /// For a `<col>` inside a `<colgroup>`: the group's index in
    /// [`Grid::column_boxes`].
    pub group: Option<usize>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Grid {
    /// Row by row, in visual order.
    pub cells: Vec<Cell>,
    /// Row boxes, in visual order.
    pub rows: Vec<BoxId>,
    /// In visual order: the first header group, the body groups, the first
    /// footer group.
    pub groups: Vec<Group>,
    pub columns: usize,
    /// The leading columns that `<col>`/`<colgroup>` define.
    pub defined_columns: usize,
    pub column_boxes: Vec<ColumnBox>,
    pub captions: Vec<BoxId>,
}

impl Grid {
    pub fn build(document: &Document, styles: &Styles, boxes: &BoxTree, table: BoxId) -> Grid {
        let mut grid = Grid::default();
        let mut groups = Vec::new();
        let mut column_parts = Vec::new();
        for child in boxes.children(table) {
            match boxes.get(child).map(|b| b.kind) {
                Some(BoxKind::TableCaption) => grid.captions.push(child),
                Some(BoxKind::TableColumnGroup | BoxKind::TableColumn) => column_parts.push(child),
                Some(BoxKind::TableRowGroup) if !is_blank(document, boxes, child, 0) => {
                    groups.push(child);
                }
                _ => {}
            }
        }
        order_groups(styles, boxes, &mut groups);
        let row_count = groups
            .iter()
            .map(|&group| relevant(document, boxes, group).count())
            .sum::<usize>();
        let max_columns = MAX_TABLE_SLOTS / row_count.max(1);
        for part in column_parts {
            grid.add_columns(document, boxes, part, max_columns);
        }
        grid.defined_columns = grid.columns;
        let mut busy = Vec::new();
        for group in groups {
            let start = grid.rows.len();
            let end = start + relevant(document, boxes, group).count();
            for row in relevant(document, boxes, group) {
                grid.add_row(document, boxes, row, end, max_columns, &mut busy);
            }
            grid.groups.push(Group {
                id: group,
                rows: start..end,
            });
        }
        grid.columns = grid.columns.max(busy.len());
        grid
    }

    /// Places `row`'s cells in the first free slots, as the HTML table
    /// model does: `busy` holds, per column, the first row a rowspan above
    /// leaves free.
    fn add_row(
        &mut self,
        document: &Document,
        boxes: &BoxTree,
        row: BoxId,
        group_end: usize,
        max_columns: usize,
        busy: &mut Vec<usize>,
    ) {
        let r = self.rows.len();
        self.rows.push(row);
        let mut x = 0;
        for cell in relevant(document, boxes, row) {
            while busy.get(x).is_some_and(|&free| free > r) {
                x += 1;
            }
            let (column_span, row_span) = spans(document, boxes, cell, group_end - r);
            let end = x + column_span;
            if end > max_columns {
                // Past the slot budget: hostile input. The cell gets no box,
                // and nothing after it in the row fits either.
                break;
            }
            if busy.len() < end {
                busy.resize(end, 0);
            }
            // A cell may overlap a longer rowspan from above (the HTML
            // model allows it); the slots stay busy until both end.
            for slot in busy.iter_mut().take(end).skip(x) {
                *slot = (*slot).max(r + row_span);
            }
            self.cells.push(Cell {
                id: cell,
                row: r,
                column: x,
                row_span,
                column_span,
            });
            x = end;
        }
    }

    fn add_columns(&mut self, document: &Document, boxes: &BoxTree, part: BoxId, max: usize) {
        let first = self.columns;
        let index = self.column_boxes.len();
        self.column_boxes.push(ColumnBox {
            id: part,
            columns: first..first,
            group: None,
        });
        let is_group = boxes.get(part).map(|b| b.kind) == Some(BoxKind::TableColumnGroup);
        let mut has_columns = false;
        if is_group {
            for col in boxes.children(part) {
                if boxes.get(col).map(|b| b.kind) != Some(BoxKind::TableColumn) {
                    continue;
                }
                has_columns = true;
                let start = self.columns;
                self.columns = (start + column_span(document, boxes, col)).min(max);
                self.column_boxes.push(ColumnBox {
                    id: col,
                    columns: start..self.columns,
                    group: Some(index),
                });
            }
        }
        if !has_columns {
            self.columns = (first + column_span(document, boxes, part)).min(max);
        }
        if let Some(own) = self.column_boxes.get_mut(index) {
            own.columns = first..self.columns;
        }
    }
}

/// Moves the first header group to the front and the first footer group to
/// the back (HTML: `thead` and `tfoot` render first and last wherever they
/// are in the source; later ones are bodies).
fn order_groups(styles: &Styles, boxes: &BoxTree, groups: &mut Vec<BoxId>) {
    let display = |id: BoxId| boxes.get(id).map(|b| styles.get(b.style).display);
    if let Some(header) = groups
        .iter()
        .position(|&g| display(g) == Some(Display::TableHeaderGroup))
    {
        let group = groups.remove(header);
        groups.insert(0, group);
    }
    if let Some(footer) = groups
        .iter()
        .position(|&g| display(g) == Some(Display::TableFooterGroup))
    {
        let group = groups.remove(footer);
        groups.push(group);
    }
}

/// `parent`'s children that take part in the grid: anonymous parts that
/// hold only white space are left out (see `fixup.rs`).
fn relevant<'a>(
    document: &'a Document,
    boxes: &'a BoxTree,
    parent: BoxId,
) -> impl Iterator<Item = BoxId> + 'a {
    boxes
        .children(parent)
        .filter(move |&child| !is_blank(document, boxes, child, 0))
}

/// An anonymous box with nothing but white-space text inside. Anonymous
/// wrappers nest only a few deep (table, group, row, cell, block); `depth`
/// stops a broken tree from recursing further.
fn is_blank(document: &Document, boxes: &BoxTree, id: BoxId, depth: usize) -> bool {
    const MAX_ANONYMOUS_NESTING: usize = 8;
    let Some(b) = boxes.get(id) else {
        return true;
    };
    match b.kind {
        BoxKind::Text => b
            .node
            .and_then(|node| document.text(node))
            .is_none_or(|text| text.bytes().all(|c| c.is_ascii_whitespace())),
        _ if b.node.is_some() || depth >= MAX_ANONYMOUS_NESTING => false,
        _ => boxes
            .children(id)
            .all(|child| is_blank(document, boxes, child, depth + 1)),
    }
}

/// A cell's `colspan` and `rowspan`, the rowspan cut at the end of its row
/// group (`rows_left` rows, counting its own). Only `<td>` and `<th>` have
/// them.
fn spans(document: &Document, boxes: &BoxTree, cell: BoxId, rows_left: usize) -> (usize, usize) {
    let element = boxes
        .get(cell)
        .and_then(|b| b.node)
        .and_then(|node| document.element(node))
        .filter(|e| e.is_html(known::TD) || e.is_html(known::TH));
    let Some(element) = element else {
        return (1, 1);
    };
    let colspan =
        parse_span(element.attribute(known::COLSPAN)).map_or(1, |v| clamp_span(v, MAX_COLSPAN));
    let rowspan = match parse_span(element.attribute(known::ROWSPAN)) {
        // `rowspan=0`: to the end of the row group.
        Some(0) => rows_left,
        Some(v) => clamp_span(v, MAX_ROWSPAN) as usize,
        None => 1,
    };
    (colspan as usize, rowspan.clamp(1, rows_left.max(1)))
}

/// A `<col>`'s or `<colgroup>`'s `span`.
fn column_span(document: &Document, boxes: &BoxTree, part: BoxId) -> usize {
    let element = boxes
        .get(part)
        .and_then(|b| b.node)
        .and_then(|node| document.element(node))
        .filter(|e| e.is_html(known::COL) || e.is_html(known::COLGROUP));
    element
        .and_then(|e| parse_span(e.attribute(known::SPAN)))
        .map_or(1, |v| clamp_span(v, MAX_COLSPAN) as usize)
}

/// The HTML spec's "rules for parsing non-negative integers": leading
/// white space, an optional `+`, then digits up to the first non-digit.
/// Saturates instead of overflowing; the caller clamps.
fn parse_span(value: Option<&str>) -> Option<u32> {
    let value = value?.trim_start_matches(|c: char| c.is_ascii_whitespace());
    let value = value.strip_prefix('+').unwrap_or(value);
    let digits = value.bytes().take_while(u8::is_ascii_digit);
    let mut parsed: Option<u32> = None;
    for digit in digits {
        let so_far = parsed.unwrap_or(0);
        parsed = Some(
            so_far
                .saturating_mul(10)
                .saturating_add(u32::from(digit - b'0')),
        );
    }
    parsed
}

#[cfg(test)]
mod tests {
    use super::parse_span;

    #[test]
    fn spans_parse_like_html() {
        assert_eq!(parse_span(Some(" 3")), Some(3));
        assert_eq!(parse_span(Some("+2x")), Some(2));
        assert_eq!(parse_span(Some("0")), Some(0));
        assert_eq!(parse_span(Some("-1")), None);
        assert_eq!(parse_span(Some("")), None);
        assert_eq!(parse_span(None), None);
        assert_eq!(parse_span(Some("99999999999999")), Some(u32::MAX));
    }
}
