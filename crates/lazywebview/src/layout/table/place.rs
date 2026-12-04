//! The table's fragments, children first: each cell re-pushed at its row
//! height with its content moved for `vertical-align`, then rows, row
//! groups, `<col>`/`<colgroup>` boxes and the table, every one of which the
//! dump compares with Chrome's boxes. Each cell, row, row group and table
//! that is a containing block places its `absolute` boxes as it is pushed,
//! its geometry being final there.

use std::ops::Range;

use super::Prepared;
use super::cell::LaidCell;
use super::grid::Cell;
use super::rows::{Row, content_offset};
use crate::geom::{Edges, Point, Size};
use crate::layout::block::containing;
use crate::layout::context::{Baselines, Laid, LayoutContext};
use crate::layout::fragment::{BoxEdges, Child, FragmentId, FragmentKind};
use crate::layout::tree::BoxId;
use crate::style::StyleId;

/// Where everything goes, from the table's border-box top-left.
pub struct Placement<'a> {
    /// Each column's left and right edge.
    pub lefts: &'a [f32],
    pub rights: &'a [f32],
    pub rows: &'a [Row],
    /// Each row's top.
    pub tops: &'a [f32],
    /// Rows and row groups span the columns and the spacing between them.
    pub row_left: f32,
    pub row_width: f32,
    /// The top of the grid inside the table's border and padding.
    pub grid_top: f32,
    /// Right to left: the table's width, about which the column edges
    /// (measured from the right) are mirrored.
    pub mirror: Option<f32>,
}

/// From the top of a span's first row to the bottom of its last.
pub fn span_height(rows: &[Row], tops: &[f32], span: Range<usize>) -> f32 {
    let top = tops.get(span.start).copied().unwrap_or(0.0);
    let bottom = span
        .end
        .checked_sub(1)
        .and_then(|last| Some(tops.get(last)? + rows.get(last)?.height))
        .unwrap_or(top);
    (bottom - top).max(0.0)
}

impl Placement<'_> {
    fn column_span(&self, span: Range<usize>) -> (f32, f32) {
        let left = self.lefts.get(span.start).copied().unwrap_or(self.row_left);
        let right = span
            .end
            .checked_sub(1)
            .and_then(|last| self.rights.get(last))
            .copied()
            .unwrap_or(left);
        let width = (right - left).max(0.0);
        match self.mirror {
            Some(table) => (table - left - width, width),
            None => (left, width),
        }
    }

    fn rows_top(&self) -> f32 {
        self.tops.first().copied().unwrap_or(self.grid_top)
    }

    fn rows_height(&self) -> f32 {
        span_height(self.rows, self.tops, 0..self.rows.len())
    }
}

fn push_box(
    cx: &mut LayoutContext<'_>,
    id: BoxId,
    edges: BoxEdges,
    size: Size,
    kids: &[Child],
) -> FragmentId {
    let (node, style) = cx
        .boxes
        .get(id)
        .map_or((None, StyleId(0)), |b| (b.node, b.style));
    let kind = FragmentKind::Box {
        layout_box: id,
        edges,
    };
    cx.fragments.push(kind, node, style, size, kids)
}

/// Pushes every fragment of the table and returns its [`Laid`]. `kids`
/// holds the captions' already.
#[allow(clippy::too_many_arguments)]
pub fn table(
    cx: &mut LayoutContext<'_>,
    id: BoxId,
    table: &Prepared,
    p: &Placement<'_>,
    cells: &[LaidCell],
    mut kids: Vec<Child>,
    edges: BoxEdges,
    width: f32,
    height: f32,
) -> Laid {
    let rows = row_fragments(cx, table, p, cells);
    column_fragments(cx, table, p, &mut kids);
    // Probed (`table-empty-row-group`): a group without rows is zero high
    // where the previous group ended, before any border spacing.
    let mut group_end = p.grid_top;
    let mut group_kids = Vec::new();
    for group in &table.grid.groups {
        let (top, height) = if group.rows.is_empty() {
            (group_end, 0.0)
        } else {
            let top = p.tops.get(group.rows.start).copied().unwrap_or(group_end);
            (top, span_height(p.rows, p.tops, group.rows.clone()))
        };
        group_kids.clear();
        for (row, &fragment) in rows
            .iter()
            .enumerate()
            .take(group.rows.end)
            .skip(group.rows.start)
        {
            let row_top = p.tops.get(row).copied().unwrap_or(top);
            group_kids.push(Child {
                offset: Point {
                    x: 0.0,
                    y: row_top - top,
                },
                fragment,
            });
        }
        let size = Size {
            width: p.row_width,
            height,
        };
        containing::resolve_within(cx, group.id, Edges::default(), size, &mut group_kids, 0);
        let fragment = push_box(cx, group.id, BoxEdges::default(), size, &group_kids);
        kids.push(Child {
            offset: Point {
                x: p.row_left,
                y: top,
            },
            fragment,
        });
        group_end = top + height;
    }
    let size = Size { width, height };
    // Probed: a table's padding box holds its captions
    // (`block-absolute-positioned-table`).
    containing::resolve_within(cx, id, table.border, size, &mut kids, 0);
    let fragment = push_box(cx, id, edges, size, &kids);
    let first = p.rows.first().map(|_| row_baseline(table, p, cells, 0));
    let last = p
        .rows
        .len()
        .checked_sub(1)
        .map(|r| row_baseline(table, p, cells, r));
    Laid {
        fragment,
        size,
        margin: edges.margin,
        baselines: first
            .zip(last)
            .map(|(first, last)| Baselines { first, last }),
    }
}

/// One fragment per row, holding the cells that start in it.
fn row_fragments(
    cx: &mut LayoutContext<'_>,
    table: &Prepared,
    p: &Placement<'_>,
    cells: &[LaidCell],
) -> Vec<FragmentId> {
    let painted = if table.collapse {
        &table.painted_cells
    } else {
        &table.cell_borders
    };
    let mut placed = table
        .grid
        .cells
        .iter()
        .zip(cells.iter().zip(painted))
        .peekable();
    let mut row_kids = Vec::new();
    let mut content = Vec::new();
    let mut fragments = Vec::with_capacity(table.grid.rows.len());
    for (index, &row) in table.grid.rows.iter().enumerate() {
        row_kids.clear();
        while let Some((cell, (laid, &painted))) = placed.next_if(|(cell, _)| cell.row == index) {
            row_kids.push(cell_fragment(cx, cell, laid, painted, p, &mut content));
        }
        let size = Size {
            width: p.row_width,
            height: p.rows.get(index).map_or(0.0, |r| r.height),
        };
        containing::resolve_within(cx, row, Edges::default(), size, &mut row_kids, 0);
        fragments.push(push_box(cx, row, BoxEdges::default(), size, &row_kids));
    }
    fragments
}

/// Re-pushes a cell's fragment at its final size, its content moved from
/// block layout's geometry to the table's and down by its alignment, and
/// places the `absolute` boxes it is the containing block of against its
/// final padding box: those at their static position move with the
/// content (`block-absolute-cell-static-position`), those placed by an
/// inset do not (`block-absolute-positioned-cell`).
fn cell_fragment(
    cx: &mut LayoutContext<'_>,
    cell: &Cell,
    laid: &LaidCell,
    painted: Edges<f32>,
    p: &Placement<'_>,
    content: &mut Vec<Child>,
) -> Child {
    let (left, width) = p.column_span(cell.columns());
    let height = span_height(p.rows, p.tops, cell.rows());
    let ascent = p.rows.get(cell.row).and_then(|r| r.ascent);
    let down = content_offset(laid, height, ascent);
    let original = laid.laid.fragment;
    let mut edges = match cx.fragments.get(original).map(|f| &f.kind) {
        Some(FragmentKind::Box { edges, .. }) => *edges,
        _ => BoxEdges::default(),
    };
    edges.border = painted;
    content.clear();
    content.extend(cx.fragments.kids(original).iter().map(|kid| Child {
        offset: Point {
            x: kid.offset.x + laid.shift.x,
            y: kid.offset.y + laid.shift.y + down,
        },
        fragment: kid.fragment,
    }));
    let size = Size { width, height };
    containing::resolve_within(cx, cell.id, laid.border, size, content, 0);
    let fragment = push_box(cx, cell.id, edges, size, content);
    Child {
        offset: Point {
            x: left - p.row_left,
            y: 0.0,
        },
        fragment,
    }
}

/// `<colgroup>` and `<col>` boxes: across their columns and down all the
/// rows (`table-fixed-layout`).
fn column_fragments(
    cx: &mut LayoutContext<'_>,
    table: &Prepared,
    p: &Placement<'_>,
    kids: &mut Vec<Child>,
) {
    let parts = &table.grid.column_boxes;
    let top = p.rows_top();
    let height = p.rows_height();
    let mut cols = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        if part.group.is_some() {
            continue;
        }
        let (left, width) = p.column_span(part.columns.clone());
        cols.clear();
        for col in parts
            .iter()
            .skip(index + 1)
            .take_while(|c| c.group == Some(index))
        {
            let (col_left, col_width) = p.column_span(col.columns.clone());
            let size = Size {
                width: col_width,
                height,
            };
            let fragment = push_box(cx, col.id, BoxEdges::default(), size, &[]);
            cols.push(Child {
                offset: Point {
                    x: col_left - left,
                    y: 0.0,
                },
                fragment,
            });
        }
        let fragment = push_box(
            cx,
            part.id,
            BoxEdges::default(),
            Size { width, height },
            &cols,
        );
        kids.push(Child {
            offset: Point { x: left, y: top },
            fragment,
        });
    }
}

/// A row's baseline from the table's top: its baseline-aligned cells', or
/// with none, the bottom of the lowest content box among its cells (CSS
/// Tables 3; `table-display-values`, the inline table's baseline).
fn row_baseline(table: &Prepared, p: &Placement<'_>, cells: &[LaidCell], row: usize) -> f32 {
    let top = p.tops.get(row).copied().unwrap_or(p.grid_top);
    let height = p.rows.get(row).map_or(0.0, |r| r.height);
    if let Some(ascent) = p.rows.get(row).and_then(|r| r.ascent) {
        return top + ascent;
    }
    let lowest = table
        .grid
        .cells
        .iter()
        .zip(cells)
        .filter(|(cell, _)| cell.row == row && cell.row_span == 1)
        .map(|(_, laid)| height - laid.border.bottom - laid.padding_bottom)
        .fold(None, |lowest: Option<f32>, bottom| {
            Some(lowest.map_or(bottom, |l| l.max(bottom)))
        });
    top + lowest.unwrap_or(height)
}
