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
/// table's; and the part of them each one paints (paint draws a box's
/// border from its fragment): its half of every edge it won, 0 where a
/// neighbour won.
pub struct Collapsed {
    pub cells: Vec<Edges<f32>>,
    pub table: Edges<f32>,
    pub painted_cells: Vec<Edges<f32>>,
    pub painted_table: Edges<f32>,
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

/// Who an edge's winning border belongs to.
#[derive(Default, Clone, Copy, PartialEq)]
enum Owner {
    #[default]
    Nobody,
    Cell(u32),
    Table,
    /// A row, row group, column or column group: paint draws none of them
    /// yet, so their winning borders are not drawn.
    Part,
}

/// Which kind of box a candidate border comes from, weakest first: on a
/// tie of width and style the stronger kind wins (§17.6.2.1, rule 4).
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Origin {
    Table,
    ColumnGroup,
    Column,
    RowGroup,
    Row,
    Cell,
}

/// The candidates for one edge, folded as they come: the winner so far.
#[derive(Clone, Copy)]
struct Edge {
    width: f32,
    rank: u8,
    origin: Origin,
    owner: Owner,
    hidden: bool,
}

impl Default for Edge {
    fn default() -> Self {
        Edge {
            width: 0.0,
            rank: 0,
            origin: Origin::Table,
            owner: Owner::Nobody,
            hidden: false,
        }
    }
}

/// How strongly a style wins a tie of widths (§17.6.2.1, rule 3).
fn rank(line: LineStyle) -> u8 {
    match line {
        LineStyle::None | LineStyle::Hidden => 0,
        LineStyle::Inset => 1,
        LineStyle::Groove => 2,
        LineStyle::Outset => 3,
        LineStyle::Ridge => 4,
        LineStyle::Dotted => 5,
        LineStyle::Dashed => 6,
        LineStyle::Solid => 7,
        LineStyle::Double => 8,
    }
}

impl Edge {
    /// Folds in `style`'s border on `side`. Candidates of the same kind
    /// come left or top first, which wins a full tie (rule 4).
    fn add(&mut self, style: Option<&ComputedStyle>, side: Side, origin: Origin, owner: Owner) {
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
        let candidate = (width, rank(line), origin);
        if width > 0.0 && candidate > (self.width, self.rank, self.origin) {
            *self = Edge {
                width,
                rank: rank(line),
                origin,
                owner,
                hidden: self.hidden,
            };
        }
    }

    fn width(self) -> f32 {
        if self.hidden { 0.0 } else { self.width }
    }

    /// Half the edge, if `owner` paints it.
    fn painted_by(self, owner: Owner) -> f32 {
        if self.owner == owner {
            self.width() / 2.0
        } else {
            0.0
        }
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

    /// Folds in cell `index`'s border on `side`.
    fn add_cell(&self, edge: &mut Edge, index: Option<u32>, side: Side) {
        let owner = index.map_or(Owner::Nobody, Owner::Cell);
        edge.add(self.cell(index), side, Origin::Cell, owner);
    }

    /// The edge left of `column` (`column == columns` is the right edge)
    /// in `row`, or `None` inside a spanning cell.
    fn vertical(&self, row: usize, column: usize) -> Option<Edge> {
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
    fn horizontal(&self, row: usize, column: usize) -> Option<Edge> {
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
