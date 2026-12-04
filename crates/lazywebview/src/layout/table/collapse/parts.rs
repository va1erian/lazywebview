use super::edge::{Edge, Origin, Owner, Side};
use crate::layout::table::grid::Grid;
use crate::layout::tree::{BoxId, BoxKind, BoxTree};
use crate::style::{ComputedStyle, Styles};

/// A row group or column group, seen from one of its rows or columns:
/// its borders count only on the group's outer edges.
#[derive(Clone, Copy)]
pub(crate) struct Member<'a> {
    pub group: &'a ComputedStyle,
    pub first: bool,
    pub last: bool,
}

/// A column's `<col>` and `<colgroup>`.
#[derive(Clone, Copy, Default)]
pub(crate) struct ColumnParts<'a> {
    pub col: Option<&'a ComputedStyle>,
    pub group: Option<Member<'a>>,
}

/// The styles the edges are resolved from, gathered once: from the box
/// tree for layout, from the fragments for paint.
pub(crate) struct Parts<'a> {
    pub table: &'a ComputedStyle,
    pub rows: Vec<&'a ComputedStyle>,
    /// Per row: its row group.
    pub groups: Vec<Member<'a>>,
    pub columns: Vec<ColumnParts<'a>>,
    pub cells: Vec<&'a ComputedStyle>,
    /// Per slot, row by row: the index of the cell covering it.
    pub slots: Vec<Option<u32>>,
}

fn style<'a>(styles: &'a Styles, boxes: &BoxTree, id: BoxId) -> &'a ComputedStyle {
    match boxes.get(id) {
        Some(b) => styles.get(b.style),
        None => &ComputedStyle::INITIAL,
    }
}

impl<'a> Parts<'a> {
    pub(super) fn gather(
        styles: &'a Styles,
        boxes: &BoxTree,
        grid: &Grid,
        table: &'a ComputedStyle,
    ) -> Self {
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

    /// Folds in cell `index`'s border on `side`.
    fn add_cell(&self, edge: &mut Edge, index: Option<u32>, side: Side) {
        let owner = index.map_or(Owner::Nobody, Owner::Cell);
        edge.add(self.cell(index), side, Origin::Cell, owner);
    }

    /// The edge left of `column` (`column == columns` is the right edge)
    /// in `row`, or `None` inside a spanning cell.
    pub(super) fn vertical(&self, row: usize, column: usize) -> Option<Edge> {
        let count = self.columns.len();
        let left = column.checked_sub(1).and_then(|c| self.slot(row, c));
        let right = (column < count).then(|| self.slot(row, column)).flatten();
        if left.is_some() && left == right {
            return None;
        }
        let mut edge = Edge::default();
        self.add_cell(&mut edge, left, Side::Right);
        self.add_cell(&mut edge, right, Side::Left);
        let part =
            |edge: &mut Edge, style, side, origin| edge.add(style, side, origin, Owner::Part);
        if let Some(parts) = column.checked_sub(1).and_then(|c| self.columns.get(c)) {
            part(&mut edge, parts.col, Side::Right, Origin::Column);
            let group = parts.group.filter(|g| g.last).map(|g| g.group);
            part(&mut edge, group, Side::Right, Origin::ColumnGroup);
        }
        if let Some(parts) = self.columns.get(column) {
            part(&mut edge, parts.col, Side::Left, Origin::Column);
            let group = parts.group.filter(|g| g.first).map(|g| g.group);
            part(&mut edge, group, Side::Left, Origin::ColumnGroup);
        }
        let side = match (column == 0, column == count) {
            (true, _) => Some(Side::Left),
            (_, true) => Some(Side::Right),
            _ => None,
        };
        if let Some(side) = side {
            edge.add(Some(self.table), side, Origin::Table, Owner::Table);
            part(&mut edge, self.rows.get(row).copied(), side, Origin::Row);
            let group = self.groups.get(row).map(|g| g.group);
            part(&mut edge, group, side, Origin::RowGroup);
        }
        Some(edge)
    }

    /// The edge above `row` (`row == rows` is the bottom edge) in
    /// `column`, or `None` inside a spanning cell.
    pub(super) fn horizontal(&self, row: usize, column: usize) -> Option<Edge> {
        let count = self.rows.len();
        let above = row.checked_sub(1).and_then(|r| self.slot(r, column));
        let below = (row < count).then(|| self.slot(row, column)).flatten();
        if above.is_some() && above == below {
            return None;
        }
        let mut edge = Edge::default();
        self.add_cell(&mut edge, above, Side::Bottom);
        self.add_cell(&mut edge, below, Side::Top);
        let part =
            |edge: &mut Edge, style, side, origin| edge.add(style, side, origin, Owner::Part);
        if let Some(r) = row.checked_sub(1) {
            part(
                &mut edge,
                self.rows.get(r).copied(),
                Side::Bottom,
                Origin::Row,
            );
            let group = self.groups.get(r).filter(|g| g.last).map(|g| g.group);
            part(&mut edge, group, Side::Bottom, Origin::RowGroup);
        }
        part(
            &mut edge,
            self.rows.get(row).copied(),
            Side::Top,
            Origin::Row,
        );
        let group = self.groups.get(row).filter(|g| g.first).map(|g| g.group);
        part(&mut edge, group, Side::Top, Origin::RowGroup);
        let side = match (row == 0, row == count) {
            (true, _) => Some(Side::Top),
            (_, true) => Some(Side::Bottom),
            _ => None,
        };
        if let Some(side) = side {
            edge.add(Some(self.table), side, Origin::Table, Owner::Table);
            if let Some(parts) = self.columns.get(column) {
                part(&mut edge, parts.col, side, Origin::Column);
                let group = parts.group.map(|g| g.group);
                part(&mut edge, group, side, Origin::ColumnGroup);
            }
        }
        Some(edge)
    }
}
