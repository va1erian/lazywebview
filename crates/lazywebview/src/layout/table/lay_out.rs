//! Laying a table out in a [`Space`]: its width, its columns' widths, its
//! captions, each cell once at its final width, the rows' heights, then
//! the fragments (`place.rs`).

use std::ops::Range;

use super::cell::{self, LaidCell};
use super::grid::Grid;
use super::place::{self, Placement};
use super::rows::{self, Constraints, Row};
use super::width;
use super::{Columns, Prepared, distribute, table_style};
use crate::geom::{Edges, Point};
use crate::layout::context::{Laid, LayoutContext, Sizing, Space};
use crate::layout::fragment::{BoxEdges, Child};
use crate::layout::tree::BoxId;
use crate::style::computed::{LengthAuto, LengthPercentage, MaxSize};
use crate::style::{BoxSizing, CaptionSide, ComputedStyle, Direction};

pub fn table(cx: &mut LayoutContext<'_>, id: BoxId, table: &Prepared, space: Space) -> Laid {
    let style = table_style(cx, id);
    let padding = if table.collapse {
        Edges::default()
    } else {
        resolve_edges(style, space.containing_width)
    };
    let border = table.border;
    let extras = border.left + border.right + padding.left + padding.right;
    let horizontal = width::resolve(cx, id, space, table.widths(extras), extras);
    let width = horizontal.width;
    let rtl = style.inherited.direction == Direction::Rtl;
    // Columns run from the start side: edges are computed from it and
    // mirrored when placed (`table-rtl-columns`).
    let start = if rtl {
        border.right + padding.right
    } else {
        border.left + padding.left
    };
    let (lefts, rights) = column_edges(table, width, start, extras);
    let mut kids = Vec::new();
    let grid_top = captions(cx, table, width, CaptionSide::Top, 0.0, &mut kids);
    let content_width = (width - extras).max(0.0);
    let mut cells: Vec<LaidCell> = Vec::with_capacity(table.grid.cells.len());
    for (cell, &used) in table.grid.cells.iter().zip(&table.cell_borders) {
        let span = span_width(&lefts, &rights, cell.columns());
        cells.push(cell::lay_out_cell(
            cx,
            cell.id,
            used,
            span,
            None,
            content_width,
        ));
    }
    let vertical = border.top + border.bottom + padding.top + padding.bottom;
    let specified = specified_height(style, &space, vertical);
    let row_count = table.grid.rows.len();
    let spacing = if row_count == 0 {
        0.0
    } else {
        table.spacing[1]
    };
    let mut rows = table.rows.clone();
    if specified.is_none() {
        // A percentage of an auto height does not apply: the row is auto.
        for row in &mut rows {
            row.percent = None;
        }
    }
    let constraints = Constraints {
        fixed_cells: &table.fixed_cells,
        spacing,
        target: specified.map(|h| h - vertical - spacing * (row_count + 1) as f32),
        // Probed: with two rows, `height=150` and 1 px borders, a 50% row
        // is 72 px: the base leaves out one spacing per row, not the outer
        // ones.
        percent_base: specified.map(|h| h - vertical - spacing * row_count as f32),
        groups: &table.group_heights,
    };
    rows::size(&mut rows, &table.grid, &cells, &constraints);
    let tops = row_tops(
        &rows,
        grid_top + border.top + padding.top + spacing,
        spacing,
    );
    if table.percent_content.contains(&true) {
        second_pass(
            cx,
            table,
            &lefts,
            &rights,
            &rows,
            &tops,
            content_width,
            &mut cells,
        );
        rows::rebaseline(&mut rows, &table.grid, &cells);
    }
    let rows_height: f32 =
        rows.iter().map(|r| r.height).sum::<f32>() + spacing * (row_count + 1) as f32;
    let grid_bottom = grid_top + (rows_height + vertical).max(specified.unwrap_or(0.0));
    let height = captions(
        cx,
        table,
        width,
        CaptionSide::Bottom,
        grid_bottom,
        &mut kids,
    );
    let outer_spacing = if lefts.is_empty() {
        0.0
    } else {
        table.spacing[0]
    };
    let placement = Placement {
        lefts: &lefts,
        rights: &rights,
        rows: &rows,
        tops: &tops,
        row_left: border.left + padding.left + outer_spacing,
        row_width: (width - extras - 2.0 * outer_spacing).max(0.0),
        grid_top: grid_top + border.top + padding.top,
        mirror: rtl.then_some(width),
    };
    let edges = BoxEdges {
        margin: horizontal.margin,
        border: table.painted_border,
        padding,
    };
    place::table(
        cx, id, table, &placement, &cells, kids, edges, width, height,
    )
}

/// A style's padding, percentages of `base`.
fn resolve_edges(style: &ComputedStyle, base: f32) -> Edges<f32> {
    Edges {
        top: style.padding.top.resolve(base).max(0.0),
        right: style.padding.right.resolve(base).max(0.0),
        bottom: style.padding.bottom.resolve(base).max(0.0),
        left: style.padding.left.resolve(base).max(0.0),
    }
}

/// Every column's left and right edge from the table's border-box left:
/// the widths distributed, border spacing between and around real
/// columns, none for mergeable ones.
fn column_edges(table: &Prepared, width: f32, start: f32, extras: f32) -> (Vec<f32>, Vec<f32>) {
    let count = table.grid.columns;
    let real = (0..count).filter(|&c| table.is_real_column(c)).count();
    let spacing = table.spacing[0];
    let around = if real == 0 {
        0.0
    } else {
        spacing * (real + 1) as f32
    };
    let assignable = (width - extras - around).max(0.0);
    let mut widths = vec![0.0; count];
    match &table.columns {
        Columns::Auto(columns) => distribute::auto(assignable, columns, true, &mut widths),
        Columns::Fixed(columns) => distribute::fixed(assignable, columns, &mut widths),
    }
    let mut lefts = Vec::with_capacity(count);
    let mut rights = Vec::with_capacity(count);
    let mut cursor = start + spacing;
    for (index, size) in widths.into_iter().enumerate() {
        if table.is_real_column(index) {
            lefts.push(cursor);
            rights.push(cursor + size);
            cursor += size + spacing;
        } else {
            let edge = (cursor - spacing).max(start);
            lefts.push(edge);
            rights.push(edge);
        }
    }
    (lefts, rights)
}

/// From the left of a span's first column to the right of its last.
fn span_width(lefts: &[f32], rights: &[f32], columns: Range<usize>) -> f32 {
    let left = lefts.get(columns.start).copied().unwrap_or(0.0);
    let right = columns
        .end
        .checked_sub(1)
        .and_then(|last| rights.get(last))
        .copied()
        .unwrap_or(left);
    (right - left).max(0.0)
}

/// Lays the captions on `side` out one under another from `top`, as wide
/// as the table (probed: the table's box includes them, its border is
/// around the grid only). Returns where the last one ends.
fn captions(
    cx: &mut LayoutContext<'_>,
    table: &Prepared,
    width: f32,
    side: CaptionSide,
    top: f32,
    kids: &mut Vec<Child>,
) -> f32 {
    let mut y = top;
    for &caption in &table.grid.captions {
        if table_style(cx, caption).inherited.caption_side != side {
            continue;
        }
        let laid = cell::lay_out(
            cx,
            caption,
            Space {
                containing_width: width,
                available_width: width,
                containing_height: None,
                sizing: Sizing::Stretch,
            },
        );
        y += laid.margin.top;
        kids.push(Child {
            offset: Point {
                x: laid.margin.left,
                y,
            },
            fragment: laid.fragment,
        });
        y += laid.size.height + laid.margin.bottom;
    }
    y.max(top)
}

/// The table's own height as a border-box height, if it has one: its
/// `height` held to `max-height`, then raised to `min-height` (probed:
/// `min-height` grows the rows; `max-height` only caps a `height`, the rows
/// never shrink for it, and alone it does nothing: `table-max-height`).
/// Each is absolute or a percentage of a definite containing height.
fn specified_height(style: &ComputedStyle, space: &Space, vertical: f32) -> Option<f32> {
    let resolve = |length: LengthPercentage| {
        let px = if length.is_absolute() {
            length.px
        } else {
            length.resolve(space.containing_height?)
        };
        Some(match style.box_sizing {
            BoxSizing::BorderBox => px.max(vertical),
            BoxSizing::ContentBox => px.max(0.0) + vertical,
        })
    };
    let length = |height: LengthAuto| match height {
        LengthAuto::Length(l) => resolve(l),
        LengthAuto::Auto => None,
    };
    let max = match style.max_height {
        MaxSize::Length(l) => resolve(l),
        MaxSize::None => None,
    };
    let height = match (length(style.height), max) {
        (Some(height), Some(max)) => Some(height.min(max)),
        (height, _) => height,
    };
    match (height, length(style.min_height)) {
        (Some(height), Some(min)) => Some(height.max(min)),
        (height, min) => height.or(min),
    }
}

/// Each row's own `height`, fixed when absolute, a percentage otherwise;
/// a one-row cell's percentage `height` is its row's too (probed:
/// `<td height=100%>` takes all the height the other rows leave).
pub(super) fn row_specs(cx: &LayoutContext<'_>, grid: &Grid) -> Vec<Row> {
    let mut rows: Vec<Row> = grid
        .rows
        .iter()
        .map(|&row| match table_style(cx, row).height {
            LengthAuto::Length(h) if h.is_absolute() => Row::new(h.px, true, None),
            LengthAuto::Length(h) => Row::new(0.0, false, Some(h.percent.max(0.0))),
            LengthAuto::Auto => Row::new(0.0, false, None),
        })
        .collect();
    for cell in grid.cells.iter().filter(|c| c.row_span == 1) {
        let LengthAuto::Length(height) = table_style(cx, cell.id).height else {
            continue;
        };
        if let Some(row) = rows.get_mut(cell.row)
            && !height.is_absolute()
        {
            let percent = height.percent.max(0.0);
            row.percent = Some(row.percent.map_or(percent, |p| p.max(percent)));
        }
    }
    rows
}

/// The rows of each row group with an absolute `height`, and that height,
/// which the rows and the spacing between them grow to fill (probed: a
/// percentage, and `box-sizing` with padding, change nothing:
/// `table-row-group-height`).
pub(super) fn group_heights(cx: &LayoutContext<'_>, grid: &Grid) -> Vec<(Range<usize>, f32)> {
    grid.groups
        .iter()
        .filter_map(|group| match table_style(cx, group.id).height {
            LengthAuto::Length(h) if h.is_absolute() => Some((group.rows.clone(), h.px)),
            _ => None,
        })
        .collect()
}

fn row_tops(rows: &[Row], first: f32, spacing: f32) -> Vec<f32> {
    let mut y = first;
    rows.iter()
        .map(|row| {
            let top = y;
            y += row.height + spacing;
            top
        })
        .collect()
}

/// The one sanctioned second layout: a cell whose content has percentage
/// heights that resolve against its row (`percent_content`) is laid out
/// again at its final height. The context's memo and per-box cap bound it.
#[allow(clippy::too_many_arguments)]
fn second_pass(
    cx: &mut LayoutContext<'_>,
    table: &Prepared,
    lefts: &[f32],
    rights: &[f32],
    rows: &[Row],
    tops: &[f32],
    content_width: f32,
    cells: &mut [LaidCell],
) {
    let grid = &table.grid;
    for (index, cell) in grid.cells.iter().enumerate() {
        if !table.percent_content.get(index).copied().unwrap_or(false) {
            continue;
        }
        let (Some(&used), Some(laid)) = (table.cell_borders.get(index), cells.get_mut(index))
        else {
            continue;
        };
        let height = place::span_height(rows, tops, cell.rows());
        let width = span_width(lefts, rights, cell.columns());
        *laid = cell::lay_out_cell(cx, cell.id, used, width, Some(height), content_width);
    }
}
