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

use super::grid::Grid;
use crate::geom::Edges;
use crate::layout::tree::{BoxId, BoxKind, BoxTree};
use crate::style::{ComputedStyle, LineStyle, Styles};

/// The `used` borders: one per cell (parallel to [`Grid::cells`]) and the
/// table's.
pub struct Collapsed {
    pub cells: Vec<Edges<f32>>,
    pub table: Edges<f32>,
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

/// The candidates for one edge, folded as they come.
#[derive(Default, Clone, Copy)]
struct Edge {
    width: f32,
    hidden: bool,
}

impl Edge {
    fn add(&mut self, style: Option<&ComputedStyle>, side: Side) {
        let Some(style) = style else {
            return;
        };
        let (width, line) = match side {
            Side::Top => (style.border_width.top, style.border_style.top),
            Side::Right => (style.border_width.right, style.border_style.right),
            Side::Bottom => (style.border_width.bottom, style.border_style.bottom),
            Side::Left => (style.border_width.left, style.border_style.left),
        };
        self.hidden |= line == LineStyle::Hidden;
        self.width = self.width.max(width);
    }

    fn width(self) -> f32 {
        if self.hidden { 0.0 } else { self.width }
    }
}

/// A row group or column group, seen from one of its rows or columns:
/// its borders count only on the group's outer edges.
#[derive(Clone, Copy)]
struct Member<'a> {
    group: &'a ComputedStyle,
    first: bool,
    last: bool,
}

/// A column's `<col>` and `<colgroup>`.
#[derive(Clone, Copy, Default)]
struct ColumnParts<'a> {
    col: Option<&'a ComputedStyle>,
    group: Option<Member<'a>>,
}

/// The styles the edges are resolved from, gathered once.
struct Parts<'a> {
    table: &'a ComputedStyle,
    rows: Vec<&'a ComputedStyle>,
    /// Per row: its row group.
    groups: Vec<Member<'a>>,
    columns: Vec<ColumnParts<'a>>,
    cells: Vec<&'a ComputedStyle>,
    /// Per slot, row by row: the index of the cell covering it.
    slots: Vec<Option<u32>>,
}

fn style<'a>(styles: &'a Styles, boxes: &BoxTree, id: BoxId) -> &'a ComputedStyle {
    match boxes.get(id) {
        Some(b) => styles.get(b.style),
        None => &ComputedStyle::INITIAL,
    }
}

impl<'a> Parts<'a> {
    fn gather(styles: &'a Styles, boxes: &BoxTree, grid: &Grid, table: &'a ComputedStyle) -> Self {
        let mut groups = Vec::with_capacity(grid.rows.len());
        for group in &grid.groups {
            let group_style = style(styles, boxes, group.id);
            for row in group.rows.clone() {
                groups.push(Member {
                    group: group_style,
                    first: row == group.rows.start,
                    last: row + 1 == group.rows.end,
                });
            }
        }
        let mut columns = vec![ColumnParts::default(); grid.columns];
        for part in &grid.column_boxes {
            let part_style = style(styles, boxes, part.id);
            let is_group = boxes.get(part.id).map(|b| b.kind) == Some(BoxKind::TableColumnGroup);
            for column in part.columns.clone() {
                if let Some(slot) = columns.get_mut(column) {
                    if is_group {
                        slot.group = Some(Member {
                            group: part_style,
                            first: column == part.columns.start,
                            last: column + 1 == part.columns.end,
                        });
                    } else {
                        slot.col = Some(part_style);
                    }
                }
            }
        }
        let width = grid.columns;
        let mut slots = vec![None; grid.rows.len() * width];
        for (index, cell) in grid.cells.iter().enumerate() {
            for row in cell.rows() {
                let start = row * width + cell.column;
                if let Some(run) = slots.get_mut(start..start + cell.column_span) {
                    run.fill(u32::try_from(index).ok());
                }
            }
        }
        Parts {
            table,
            rows: grid
                .rows
                .iter()
                .map(|&row| style(styles, boxes, row))
                .collect(),
            groups,
            columns,
            cells: grid
                .cells
                .iter()
                .map(|c| style(styles, boxes, c.id))
                .collect(),
            slots,
        }
    }

    fn slot(&self, row: usize, column: usize) -> Option<u32> {
        self.slots
            .get(row * self.columns.len() + column)
            .copied()
            .flatten()
    }

    fn cell(&self, index: Option<u32>) -> Option<&'a ComputedStyle> {
        self.cells.get(index? as usize).copied()
    }

    /// The edge left of `column` (`column == columns` is the right edge)
    /// in `row`, or `None` inside a spanning cell.
    fn vertical(&self, row: usize, column: usize) -> Option<f32> {
        let count = self.columns.len();
        let left = column.checked_sub(1).and_then(|c| self.slot(row, c));
        let right = (column < count).then(|| self.slot(row, column)).flatten();
        if left.is_some() && left == right {
            return None;
        }
        let mut edge = Edge::default();
        edge.add(self.cell(left), Side::Right);
        edge.add(self.cell(right), Side::Left);
        if let Some(parts) = column.checked_sub(1).and_then(|c| self.columns.get(c)) {
            edge.add(parts.col, Side::Right);
            edge.add(parts.group.filter(|g| g.last).map(|g| g.group), Side::Right);
        }
        if let Some(parts) = self.columns.get(column) {
            edge.add(parts.col, Side::Left);
            edge.add(parts.group.filter(|g| g.first).map(|g| g.group), Side::Left);
        }
        let side = match (column == 0, column == count) {
            (true, _) => Some(Side::Left),
            (_, true) => Some(Side::Right),
            _ => None,
        };
        if let Some(side) = side {
            edge.add(Some(self.table), side);
            edge.add(self.rows.get(row).copied(), side);
            edge.add(self.groups.get(row).map(|g| g.group), side);
        }
        Some(edge.width())
    }

    /// The edge above `row` (`row == rows` is the bottom edge) in
    /// `column`, or `None` inside a spanning cell.
    fn horizontal(&self, row: usize, column: usize) -> Option<f32> {
        let count = self.rows.len();
        let above = row.checked_sub(1).and_then(|r| self.slot(r, column));
        let below = (row < count).then(|| self.slot(row, column)).flatten();
        if above.is_some() && above == below {
            return None;
        }
        let mut edge = Edge::default();
        edge.add(self.cell(above), Side::Bottom);
        edge.add(self.cell(below), Side::Top);
        if let Some(r) = row.checked_sub(1) {
            edge.add(self.rows.get(r).copied(), Side::Bottom);
            let group = self.groups.get(r).filter(|g| g.last);
            edge.add(group.map(|g| g.group), Side::Bottom);
        }
        edge.add(self.rows.get(row).copied(), Side::Top);
        let group = self.groups.get(row).filter(|g| g.first);
        edge.add(group.map(|g| g.group), Side::Top);
        let side = match (row == 0, row == count) {
            (true, _) => Some(Side::Top),
            (_, true) => Some(Side::Bottom),
            _ => None,
        };
        if let Some(side) = side {
            edge.add(Some(self.table), side);
            if let Some(parts) = self.columns.get(column) {
                edge.add(parts.col, side);
                edge.add(parts.group.map(|g| g.group), side);
            }
        }
        Some(edge.width())
    }
}

/// Resolves every collapsed edge of `grid`. Costs the slot count, which
/// the grid bounds.
pub fn resolve(styles: &Styles, boxes: &BoxTree, grid: &Grid, table: &ComputedStyle) -> Collapsed {
    let parts = Parts::gather(styles, boxes, grid, table);
    let half = |widths: &mut dyn Iterator<Item = Option<f32>>| {
        widths.flatten().fold(0.0_f32, f32::max) / 2.0
    };
    let cells = grid
        .cells
        .iter()
        .map(|cell| Edges {
            top: half(&mut cell.columns().map(|c| parts.horizontal(cell.row, c))),
            bottom: half(
                &mut cell
                    .columns()
                    .map(|c| parts.horizontal(cell.row + cell.row_span, c)),
            ),
            left: half(&mut cell.rows().map(|r| parts.vertical(r, cell.column))),
            right: half(
                &mut cell
                    .rows()
                    .map(|r| parts.vertical(r, cell.column + cell.column_span)),
            ),
        })
        .collect();
    let rows = grid.rows.len();
    let columns = grid.columns;
    let table = if rows == 0 || columns == 0 {
        Edges {
            top: table.border_width.top / 2.0,
            right: table.border_width.right / 2.0,
            bottom: table.border_width.bottom / 2.0,
            left: table.border_width.left / 2.0,
        }
    } else {
        Edges {
            top: half(&mut (0..columns).map(|c| parts.horizontal(0, c))),
            bottom: half(&mut (0..columns).map(|c| parts.horizontal(rows, c))),
            left: half(&mut (0..rows).map(|r| parts.vertical(r, 0))),
            right: half(&mut (0..rows).map(|r| parts.vertical(r, columns))),
        }
    };
    Collapsed { cells, table }
}
