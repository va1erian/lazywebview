//! Tables (track C3): CSS 2.1 §17, the HTML spec's table model, and what
//! Chrome's LayoutNG does where those are silent (Chrome is the oracle; a
//! comment names the fixture, or "probed" for behaviour measured in Chrome
//! on a scratch page, wherever a quirk is matched).
//!
//! - [`fix_up`] (`fixup.rs`) completes the box tree's table structure with
//!   anonymous boxes (§17.2.1).
//! - `grid.rs` places cells in slots: spans clamped by
//!   [`limits`](crate::limits), at most `MAX_TABLE_SLOTS`.
//! - `columns.rs` and `distribute.rs` size the columns, in automatic
//!   layout from each cell's intrinsic widths (never by laying it out) and
//!   in fixed layout from the `<col>`s and the first row; `collapse.rs`
//!   resolves collapsed borders.
//! - `lay_out.rs` lays each cell out **once**, at its final width with
//!   [`Sizing::Exact`](super::context::Sizing), through the layout context
//!   (`cell.rs`); `rows.rs` sizes the rows; `place.rs` pushes the
//!   fragments of cells (re-pushed with their content moved for
//!   `vertical-align`), rows, row groups, columns and the table.
//!
//! What a table computes before it knows its width (grid, collapsed
//! borders, column constraints) depends only on the tree, so it is
//! computed once per render and kept in the [`Cache`]; each table's own
//! intrinsic widths and layout are memoised by the context. Every cell is
//! therefore asked for its intrinsic widths once and laid out once per
//! distinct width: nested tables cost linear time in their depth.

mod cell;
pub(crate) mod collapse;
mod columns;
mod distribute;
mod fixup;
mod grid;
mod lay_out;
mod place;
mod rows;
#[cfg(test)]
mod stand_in;
#[cfg(test)]
mod tests;
mod width;

use std::collections::HashMap;
use std::ops::Range;

pub use fixup::fix_up;

use self::columns::{Column, FixedColumn};
use self::grid::Grid;
use super::context::{IntrinsicWidths, Laid, LayoutContext, Space};
use super::tree::{BoxId, BoxKind};
use crate::geom::Edges;
use crate::style::computed::{LengthAuto, LengthPercentage, MaxSize};
use crate::style::{BorderCollapse, BoxSizing, ComputedStyle, TableLayout};

/// C3's per-render memo: what each table computed before its width was
/// known.
#[derive(Debug, Default)]
pub struct Cache {
    tables: HashMap<BoxId, Prepared>,
    #[cfg(test)]
    stand_ins: stand_in::StandIns,
}

/// How the columns are sized.
#[derive(Debug)]
enum Columns {
    Auto(Vec<Column>),
    Fixed(Vec<FixedColumn>),
}

/// A table's width-independent part.
#[derive(Debug)]
struct Prepared {
    grid: Grid,
    collapse: bool,
    /// Each cell's border in the table's geometry (parallel to the grid's
    /// cells): its own, or half of each collapsed border.
    cell_borders: Vec<Edges<f32>>,
    /// The table's own border, likewise.
    border: Edges<f32>,
    /// The borders each cell and the table paint when collapsing: half of
    /// each edge they won, 0 where a neighbour won (what paint reads from
    /// the fragments). Empty when borders are separate: cells paint their
    /// `cell_borders`.
    painted_cells: Vec<Edges<f32>>,
    painted_border: Edges<f32>,
    /// Horizontal and vertical `border-spacing`; none when collapsing.
    spacing: [f32; 2],
    columns: Columns,
    /// The grid's min- and max-content widths, spacing included.
    grid_widths: IntrinsicWidths,
    /// The widest caption's min-content contribution: a table is never
    /// narrower (probed: a caption's long word widens the grid).
    caption_min: f32,
    /// The cells whose content has a percentage height that resolves
    /// against their row, which get the sanctioned second layout once
    /// their rows are sized.
    percent_content: Vec<bool>,
    /// The cells with an absolute `height`.
    fixed_cells: Vec<bool>,
    /// Each row's own height, before its cells are seen.
    rows: Vec<rows::Row>,
    /// See [`rows::Constraints::groups`].
    group_heights: Vec<(Range<usize>, f32)>,
}

impl Prepared {
    /// Whether column `index` takes width and spacing.
    fn is_real_column(&self, index: usize) -> bool {
        match &self.columns {
            Columns::Auto(columns) => columns.get(index).is_some_and(|c| !c.mergeable),
            Columns::Fixed(_) => true,
        }
    }

    /// The table's intrinsic widths with `extras` of horizontal borders
    /// and paddings.
    fn widths(&self, extras: f32) -> IntrinsicWidths {
        let min = (self.grid_widths.min + extras).max(self.caption_min);
        IntrinsicWidths {
            min,
            max: (self.grid_widths.max + extras).max(min),
        }
    }
}

/// The table's min-/max-content widths, from its columns'.
pub fn intrinsic_widths(cx: &mut LayoutContext<'_>, id: BoxId) -> IntrinsicWidths {
    let table = take_prepared(cx, id);
    let style = table_style(cx, id);
    let extras = if table.collapse {
        table.border.left + table.border.right
    } else {
        table.border.left
            + table.border.right
            + style.padding.left.resolve(0.0).max(0.0)
            + style.padding.right.resolve(0.0).max(0.0)
    };
    let widths = table.widths(extras);
    cx.table_cache.tables.insert(id, table);
    widths
}

/// Lays out a table box (with its captions) in `space`.
pub fn layout(cx: &mut LayoutContext<'_>, id: BoxId, space: Space) -> Laid {
    let table = take_prepared(cx, id);
    let laid = lay_out::table(cx, id, &table, space);
    cx.table_cache.tables.insert(id, table);
    laid
}

fn table_style<'a>(cx: &LayoutContext<'a>, id: BoxId) -> &'a ComputedStyle {
    let styles = cx.styles;
    cx.boxes
        .get(id)
        .map_or(&ComputedStyle::INITIAL, |b| styles.get(b.style))
}

/// The table's prepared part, out of the cache while the table uses it
/// (its cells may be tables that need the cache too).
fn take_prepared(cx: &mut LayoutContext<'_>, id: BoxId) -> Prepared {
    match cx.table_cache.tables.remove(&id) {
        Some(table) => table,
        None => prepare(cx, id),
    }
}

fn prepare(cx: &mut LayoutContext<'_>, id: BoxId) -> Prepared {
    let (document, styles, boxes) = (cx.document, cx.styles, cx.boxes);
    let style = table_style(cx, id);
    let grid = Grid::build(document, styles, boxes, id);
    let collapse = style.inherited.border_collapse == BorderCollapse::Collapse;
    let (cell_borders, border, painted_cells, painted_border) = if collapse {
        let resolved = collapse::resolve(styles, boxes, &grid, style);
        (
            resolved.cells,
            resolved.table,
            resolved.painted_cells,
            resolved.painted_table,
        )
    } else {
        let own = |cell: &grid::Cell| {
            boxes
                .get(cell.id)
                .map_or(Edges::default(), |b| styles.get(b.style).border_width)
        };
        let cells = grid.cells.iter().map(own).collect();
        (cells, style.border_width, Vec::new(), style.border_width)
    };
    let spacing = if collapse {
        [0.0, 0.0]
    } else {
        style.inherited.border_spacing.map(|s| s.max(0.0))
    };
    let defined = defined_widths(cx, &grid);
    let fixed = style.table_layout == TableLayout::Fixed && style.width != LengthAuto::Auto;
    let (columns, grid_widths) = if fixed {
        let first_row: Vec<_> = grid
            .cells
            .iter()
            .zip(&cell_borders)
            .filter(|(cell, _)| cell.row == 0)
            .filter_map(|(cell, &used)| {
                cell::fixed_width(cx, cell.id, used).map(|w| (cell.column, cell.column_span, w))
            })
            .collect();
        let columns = columns::fixed(&grid, &defined, &first_row, spacing[0]);
        let widths = columns::fixed_widths(&columns, spacing[0]);
        (Columns::Fixed(columns), widths)
    } else {
        let constraints: Vec<_> = grid
            .cells
            .iter()
            .zip(&cell_borders)
            .map(|(cell, &used)| cell::constraint(cx, cell.id, used))
            .collect();
        let columns = columns::auto(&grid, &defined, &constraints, spacing[0]);
        let widths = columns::grid_widths(&columns, spacing[0]);
        (Columns::Auto(columns), widths)
    };
    let caption_min = grid
        .captions
        .iter()
        .map(|&caption| caption_contribution(cx, caption))
        .fold(0.0, f32::max);
    let fixed_cells: Vec<bool> = grid
        .cells
        .iter()
        .map(|c| cell::has_fixed_height(cx, c.id))
        .collect();
    // Probed: a percentage height in a cell resolves against its row only
    // when the table has a `height` (even a percentage of nothing) or the
    // cell an absolute one; a row's `height`, a row group's, a sibling
    // cell's or the table's `min-height` leave it `auto`
    // (`inline-images-unloaded-percent-quirks`, `table-cell-percent-content`).
    let restricted = style.height != LengthAuto::Auto;
    let percent_content = grid
        .cells
        .iter()
        .zip(&fixed_cells)
        .map(|(c, &fixed)| (restricted || fixed) && has_percent_height_content(cx, c.id))
        .collect();
    let rows = lay_out::row_specs(cx, &grid);
    let group_heights = lay_out::group_heights(cx, &grid);
    Prepared {
        grid,
        collapse,
        cell_borders,
        border,
        painted_cells,
        painted_border,
        spacing,
        columns,
        grid_widths,
        caption_min,
        percent_content,
        fixed_cells,
        rows,
        group_heights,
    }
}

/// The least width a caption needs of its table (probed: its absolute
/// margins count, and its `width` widens the table): its border-box
/// `width`, or its min-content, at least its `min-width`, plus margins.
fn caption_contribution(cx: &mut LayoutContext<'_>, caption: BoxId) -> f32 {
    let min_content = cell::intrinsic_widths(cx, caption).min;
    let style = table_style(cx, caption);
    let padding = |l: LengthPercentage| l.resolve(0.0).max(0.0);
    let extras = style.border_width.left
        + style.border_width.right
        + padding(style.padding.left)
        + padding(style.padding.right);
    let absolute = |length: LengthAuto| match length {
        LengthAuto::Length(l) if l.is_absolute() => Some(match style.box_sizing {
            BoxSizing::BorderBox => l.px.max(extras),
            BoxSizing::ContentBox => l.px.max(0.0) + extras,
        }),
        _ => None,
    };
    let margin = |length: LengthAuto| match length {
        LengthAuto::Length(l) if l.is_absolute() => l.px,
        _ => 0.0,
    };
    let width = absolute(style.width).unwrap_or(min_content);
    let width = width.max(absolute(style.min_width).unwrap_or(0.0));
    (width + margin(style.margin.left) + margin(style.margin.right)).max(0.0)
}

/// The `width` each `<col>` or `<colgroup>` gives its columns; a `<col>`'s
/// own width wins over its group's.
fn defined_widths(cx: &LayoutContext<'_>, grid: &Grid) -> Vec<LengthAuto> {
    let mut widths = vec![LengthAuto::Auto; grid.defined_columns];
    for part in &grid.column_boxes {
        let width = table_style(cx, part.id).width;
        if width == LengthAuto::Auto {
            continue;
        }
        if let Some(slots) = widths.get_mut(part.columns.clone()) {
            slots.fill(width);
        }
    }
    widths
}

/// Whether anything in `cell`'s formatting context has a percentage
/// `height`, `min-height` or `max-height`. Nested tables are checked but
/// not entered: their cells answer for themselves, so every box is visited
/// by one cell only.
fn has_percent_height_content(cx: &LayoutContext<'_>, cell: BoxId) -> bool {
    let (styles, boxes) = (cx.styles, cx.boxes);
    let relative = |length: LengthAuto| matches!(length, LengthAuto::Length(l) if !l.is_absolute());
    let percent = |id: BoxId| {
        boxes.get(id).is_some_and(|b| {
            let style = styles.get(b.style);
            relative(style.height)
                || relative(style.min_height)
                || matches!(style.max_height, MaxSize::Length(l) if !l.is_absolute())
        })
    };
    let mut pending: Vec<BoxId> = boxes.children(cell).collect();
    while let Some(id) = pending.pop() {
        if percent(id) {
            return true;
        }
        if !matches!(boxes.get(id).map(|b| b.kind), Some(BoxKind::Table)) {
            pending.extend(boxes.children(id));
        }
    }
    false
}
