//! `border-collapse: collapse` (CSS 2.1 §17.6.2): every edge between two
//! slots, or between a slot and the table's edge, gets one border, the
//! winner among the cells, rows, row groups, columns, column groups and
//! table that meet there. Layout needs only its width: `hidden` anywhere
//! suppresses the edge, otherwise the widest wins (style and source only
//! break ties between equal widths, which decides colour, not geometry).
//!
//! As in Chrome's LayoutNG (`table-border-collapse`): a cell's border is
//! half of each collapsed edge along its sides (the widest segment where it
//! spans), its box runs from mid-border to mid-border so the columns carry
//! those halves, and the table's own border is half the widest edge on
//! each side, over every row (probed: a 6 px border in the second row
//! makes the table's left border 3 px, not the first row's 1 px).

//! Paint draws every edge at its full width, centred on the grid line,
//! from the winners [`segments`] resolves over the grid it rebuilds from
//! the fragments: layout's geometry keeps the halves.

mod edge;
mod parts;
mod segments;

use self::edge::{Edge, Owner};
pub(crate) use self::parts::{ColumnParts, Member, Parts};
pub(crate) use self::segments::{Segment, segments};
use super::grid::Grid;
use crate::geom::Edges;
use crate::layout::tree::BoxTree;
use crate::style::{ComputedStyle, Styles};

/// The `used` borders: one per cell (parallel to [`Grid::cells`]) and the
/// table's; and the half of every edge each one won, 0 where a neighbour
/// (or a row or column) won, which is what its fragment reports.
pub struct Collapsed {
    pub cells: Vec<Edges<f32>>,
    pub table: Edges<f32>,
    pub painted_cells: Vec<Edges<f32>>,
    pub painted_table: Edges<f32>,
}

/// Resolves every collapsed edge of `grid`. Costs the slot count, which
/// the grid bounds.
pub fn resolve(styles: &Styles, boxes: &BoxTree, grid: &Grid, table: &ComputedStyle) -> Collapsed {
    let parts = Parts::gather(styles, boxes, grid, table);
    let mut cells = Vec::with_capacity(grid.cells.len());
    let mut painted_cells = Vec::with_capacity(grid.cells.len());
    for (index, cell) in grid.cells.iter().enumerate() {
        let owner = Owner::Cell(u32::try_from(index).unwrap_or(u32::MAX));
        let bottom = cell.row + cell.row_span;
        let right = cell.column + cell.column_span;
        let (used, painted) = sides(
            halves(cell.columns().map(|c| parts.horizontal(cell.row, c)), owner),
            halves(cell.rows().map(|r| parts.vertical(r, right)), owner),
            halves(cell.columns().map(|c| parts.horizontal(bottom, c)), owner),
            halves(cell.rows().map(|r| parts.vertical(r, cell.column)), owner),
        );
        cells.push(used);
        painted_cells.push(painted);
    }
    let rows = grid.rows.len();
    let columns = grid.columns;
    let (table, painted_table) = if rows == 0 || columns == 0 {
        let own = Edges {
            top: table.border_width.top / 2.0,
            right: table.border_width.right / 2.0,
            bottom: table.border_width.bottom / 2.0,
            left: table.border_width.left / 2.0,
        };
        (own, own)
    } else {
        sides(
            halves((0..columns).map(|c| parts.horizontal(0, c)), Owner::Table),
            halves((0..rows).map(|r| parts.vertical(r, columns)), Owner::Table),
            halves(
                (0..columns).map(|c| parts.horizontal(rows, c)),
                Owner::Table,
            ),
            halves((0..rows).map(|r| parts.vertical(r, 0)), Owner::Table),
        )
    };
    Collapsed {
        cells,
        table,
        painted_cells,
        painted_table,
    }
}

/// Half the widest of `edges` (the side's geometry), and half the widest
/// of those `owner` won (what it paints).
fn halves(edges: impl Iterator<Item = Option<Edge>>, owner: Owner) -> (f32, f32) {
    edges.flatten().fold((0.0, 0.0), |(used, painted), edge| {
        (
            used.max(edge.width() / 2.0),
            painted.max(edge.painted_by(owner)),
        )
    })
}

/// Four sides' `halves`, as the used and the painted edges.
fn sides(
    top: (f32, f32),
    right: (f32, f32),
    bottom: (f32, f32),
    left: (f32, f32),
) -> (Edges<f32>, Edges<f32>) {
    let used = Edges {
        top: top.0,
        right: right.0,
        bottom: bottom.0,
        left: left.0,
    };
    let painted = Edges {
        top: top.1,
        right: right.1,
        bottom: bottom.1,
        left: left.1,
    };
    (used, painted)
}
