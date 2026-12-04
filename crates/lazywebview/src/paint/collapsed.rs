//! The borders of a `border-collapse: collapse` table (CSS 2.1 §17.6.2).
//!
//! Each edge has one winner, drawn at its full width centred on the grid
//! line, over every cell's background. The fragments cannot say who won:
//! a cell's border is half an edge and a row's or column's is none. So the
//! grid is read back from the boxes, which sit on its lines (a collapsed
//! table has no spacing), and the table track's own resolution picks the
//! winners.

use super::painter::{Painter, faded};
use super::scene::Scene;
use super::table::parts;
use crate::display_list::{BorderStyle, Item};
use crate::geom::{Edges, Rect, Size};
use crate::layout::table::collapse::{ColumnParts, Member, Parts, Segment, segments};
use crate::style::{ComputedStyle, Display, LineStyle, Visibility};

/// Boxes' edges agree to a tiny fraction of a px: they were summed from
/// different parents.
const EPSILON: f32 = 0.01;

struct Row<'a> {
    top: f32,
    bottom: f32,
    style: &'a ComputedStyle,
    /// How many row groups came before it, so that two rows are in one
    /// group when these are equal.
    group: usize,
    group_style: &'a ComputedStyle,
}

struct Cell<'a> {
    rect: Rect,
    row: usize,
    style: &'a ComputedStyle,
}

struct Column<'a> {
    left: f32,
    right: f32,
    style: &'a ComputedStyle,
    is_group: bool,
}

/// Draws the table at node `table`'s collapsed borders.
pub(super) fn paint(painter: &mut Painter<'_>, table: usize) {
    let scene = painter.scene;
    let Some(node) = scene.node(table) else {
        return;
    };
    if node.style.inherited.visibility != Visibility::Visible {
        return;
    }
    let opacity = node.opacity;
    let (xs, ys, grid) = gather(scene, node.style, table);
    let Some(parts) = grid else {
        return;
    };
    for segment in segments(&parts, &xs, &ys) {
        if let Some(item) = item(&segment, opacity) {
            painter.push(item);
        }
    }
}

/// How a collapsed edge is drawn. Chrome draws `inset`, `outset`, `groove`
/// and `ridge` as plain solid lines here, unshaded (`table-collapse-cellspacing`:
/// the `<table border=1>` cells' `inset` edges are pure black).
fn border_style(line: LineStyle) -> BorderStyle {
    match line {
        LineStyle::None | LineStyle::Hidden => BorderStyle::None,
        LineStyle::Dashed => BorderStyle::Dashed,
        LineStyle::Dotted => BorderStyle::Dotted,
        LineStyle::Double => BorderStyle::Double,
        _ => BorderStyle::Solid,
    }
}

/// One segment as a border of its own thickness with a single side, which
/// carries the dashes of its style.
fn item(segment: &Segment, opacity: f32) -> Option<Item> {
    let color = faded(segment.color, opacity);
    let style = border_style(segment.line);
    if color.a == 0 || style == BorderStyle::None {
        return None;
    }
    let mut widths = Edges::default();
    let mut colors = Edges::default();
    let mut styles = Edges::default();
    if segment.horizontal {
        (widths.top, colors.top, styles.top) = (segment.rect.height, color, style);
    } else {
        (widths.left, colors.left, styles.left) = (segment.rect.width, color, style);
    }
    Some(Item::Border {
        rect: segment.rect,
        radii: [Size::default(); 4],
        widths,
        colors,
        styles,
    })
}

/// The grid's column and row lines, and the styles on them; `None` when
/// the boxes make no grid.
fn gather<'a>(
    scene: &'a Scene<'a>,
    table_style: &'a ComputedStyle,
    table: usize,
) -> (Vec<f32>, Vec<f32>, Option<Parts<'a>>) {
    let mut rows: Vec<Row<'a>> = Vec::new();
    let mut cells: Vec<Cell<'a>> = Vec::new();
    let mut columns: Vec<Column<'a>> = Vec::new();
    let mut groups = 0;
    let mut group_style = &ComputedStyle::INITIAL;
    for (_, part) in parts(scene, table) {
        let rect = part.border_rect();
        match part.style.display {
            Display::TableRowGroup | Display::TableHeaderGroup | Display::TableFooterGroup => {
                groups += 1;
                group_style = part.style;
            }
            Display::TableRow => rows.push(Row {
                top: rect.y,
                bottom: rect.y + rect.height,
                style: part.style,
                group: groups,
                group_style,
            }),
            Display::TableCell => cells.push(Cell {
                rect,
                row: rows.len().saturating_sub(1),
                style: part.style,
            }),
            Display::TableColumn | Display::TableColumnGroup => columns.push(Column {
                left: rect.x,
                right: rect.x + rect.width,
                style: part.style,
                is_group: part.style.display == Display::TableColumnGroup,
            }),
            _ => {}
        }
    }
    let xs = lines(
        cells
            .iter()
            .flat_map(|c| [c.rect.x, c.rect.x + c.rect.width]),
    );
    let mut ys: Vec<f32> = rows.iter().map(|r| r.top).collect();
    ys.extend(rows.last().map(|r| r.bottom));
    if xs.len() < 2 || ys.len() < 2 {
        return (xs, ys, None);
    }
    let width = xs.len() - 1;
    let mut slots = vec![None; rows.len() * width];
    for (index, cell) in cells.iter().enumerate() {
        let columns = span(&xs, cell.rect.x, cell.rect.x + cell.rect.width);
        let ends = ys.partition_point(|&y| y < cell.rect.y + cell.rect.height - EPSILON);
        for row in cell.row..ends.max(cell.row + 1) {
            let start = row * width + columns.start;
            let run = slots.get_mut(start..start + columns.len());
            if let Some(run) = run {
                run.fill(u32::try_from(index).ok());
            }
        }
    }
    let parts = Parts {
        table: table_style,
        rows: rows.iter().map(|r| r.style).collect(),
        groups: members(&rows),
        columns: column_parts(&xs, &columns),
        cells: cells.iter().map(|c| c.style).collect(),
        slots,
    };
    (xs, ys, Some(parts))
}

/// `values` sorted, without repeats (to [`EPSILON`]).
fn lines(values: impl Iterator<Item = f32>) -> Vec<f32> {
    let mut lines: Vec<f32> = values.filter(|v| v.is_finite()).collect();
    lines.sort_by(f32::total_cmp);
    lines.dedup_by(|b, a| (*b - *a).abs() < EPSILON);
    lines
}

/// The columns, as indices into the grid, between `left` and `right`.
fn span(xs: &[f32], left: f32, right: f32) -> std::ops::Range<usize> {
    let start = xs.partition_point(|&x| x < left - EPSILON);
    let end = xs.partition_point(|&x| x < right - EPSILON);
    // A non-finite edge was dropped from `xs`; never run past the last column.
    start..end.min(xs.len().saturating_sub(1)).max(start)
}

/// Per row, its row group and whether it is the group's first or last.
fn members<'a>(rows: &[Row<'a>]) -> Vec<Member<'a>> {
    let same = |a: Option<&Row<'_>>, b: &Row<'_>| a.is_some_and(|a| a.group == b.group);
    rows.iter()
        .enumerate()
        .map(|(index, row)| Member {
            group: row.group_style,
            first: !same(index.checked_sub(1).and_then(|i| rows.get(i)), row),
            last: !same(rows.get(index + 1), row),
        })
        .collect()
}

/// Each grid column's `<col>` and `<colgroup>`.
fn column_parts<'a>(xs: &[f32], boxes: &[Column<'a>]) -> Vec<ColumnParts<'a>> {
    let mut parts = vec![ColumnParts::default(); xs.len().saturating_sub(1)];
    for column in boxes {
        let covered = span(xs, column.left, column.right);
        for index in covered.clone() {
            if let Some(slot) = parts.get_mut(index) {
                if column.is_group {
                    slot.group = Some(Member {
                        group: column.style,
                        first: index == covered.start,
                        last: index + 1 == covered.end,
                    });
                } else {
                    slot.col = Some(column.style);
                }
            }
        }
    }
    parts
}
