//! Column constraints: what each column needs, from its cells' intrinsic
//! widths and the widths cells and `<col>`s ask for (Chrome's
//! `ComputeColumnInlineConstraints`), and the table's min-/max-content
//! widths that follow.

use super::distribute;
use super::grid::Grid;
use crate::layout::context::IntrinsicWidths;
use crate::limits::{MAX_COORDINATE, clamp_px};
use crate::style::computed::{LengthAuto, LengthPercentage};

/// What one column needs in automatic layout.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Column {
    /// Border-box widths: its cells' min-content (and what spanning cells
    /// distributed to it), and its max-content or fixed width.
    pub min: f32,
    pub max: f32,
    /// Its share of the table's assignable width, 0–100.
    pub percent: Option<f32>,
    /// A cell or `<col>` gave it a fixed width: in distribution it is a
    /// "fixed" column, and its `max` is that width.
    pub constrained: bool,
    /// No cell starts in it and no `<col>` defines it: it only exists
    /// because a cell spans it. It gets no width and no border spacing, so
    /// `<td colspan=3>` alone is one column wide (probed).
    pub mergeable: bool,
}

/// What one cell asks of the columns it spans, by Chrome's
/// `CreateCellInlineConstraint`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CellConstraint {
    pub min: f32,
    pub max: f32,
    pub percent: Option<f32>,
    pub constrained: bool,
}

/// One column in fixed layout: a length plus a percentage of the
/// assignable width, or nothing (`specified` false: an auto column).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FixedColumn {
    pub length: f32,
    pub percent: f32,
    pub specified: bool,
}

impl Column {
    /// Folds in a cell that spans only this column (LayoutNG's
    /// `Column::Encompass`): the first cell with a fixed width makes the
    /// column fixed, and from then on only fixed cells raise its maximum.
    fn encompass(&mut self, cell: &CellConstraint) {
        self.min = self.min.max(cell.min);
        match (self.constrained, cell.constrained) {
            (true, true) | (false, false) => self.max = self.max.max(cell.max),
            (false, true) => {
                self.max = cell.max;
                self.constrained = true;
            }
            (true, false) => {}
        }
        self.max = self.max.max(self.min);
        if let Some(percent) = cell.percent {
            self.percent = Some(self.percent.map_or(percent, |p| p.max(percent)));
        }
    }
}

/// The columns of an automatically laid-out table. `defined` is each
/// defined column's `width` from its `<col>` (or `<colgroup>`); `cells`
/// runs parallel to `grid.cells`.
pub fn auto(
    grid: &Grid,
    defined: &[LengthAuto],
    cells: &[CellConstraint],
    spacing: f32,
) -> Vec<Column> {
    let mut columns = vec![Column::default(); grid.columns];
    for (column, width) in columns.iter_mut().zip(defined) {
        match *width {
            LengthAuto::Length(length) if length.is_absolute() => {
                column.max = clamp_px(length.px).max(0.0);
                column.constrained = true;
            }
            LengthAuto::Length(length) => column.percent = Some(length.percent.max(0.0)),
            LengthAuto::Auto => {}
        }
    }
    let mut starts = vec![false; grid.columns];
    for (cell, constraint) in grid.cells.iter().zip(cells) {
        if let Some(start) = starts.get_mut(cell.column) {
            *start = true;
        }
        if cell.column_span == 1
            && let Some(column) = columns.get_mut(cell.column)
        {
            column.encompass(constraint);
        }
    }
    for (index, (column, start)) in columns.iter_mut().zip(&starts).enumerate() {
        column.mergeable = !start && index >= grid.defined_columns;
    }
    cap_percentages(&mut columns);
    let mut spanning: Vec<usize> = (0..grid.cells.len())
        .filter(|&i| grid.cells.get(i).is_some_and(|c| c.column_span > 1))
        .collect();
    spanning.sort_by_key(|&i| grid.cells.get(i).map_or(0, |c| c.column_span));
    let mut scratch = Vec::new();
    for index in spanning {
        if let (Some(cell), Some(constraint)) = (grid.cells.get(index), cells.get(index))
            && let Some(span) = columns.get_mut(cell.columns())
        {
            distribute_spanning(span, constraint, spacing, &mut scratch);
        }
    }
    cap_percentages(&mut columns);
    columns
}

/// Percentages add up to at most 100: each column keeps what the ones
/// before it left (probed: 70% and 60% become 70% and 30%). A column left
/// nothing is auto again (probed: five 50% columns fill the line, the last
/// three at their min-content).
fn cap_percentages(columns: &mut [Column]) {
    let mut left = 100.0_f32;
    for column in columns.iter_mut() {
        let capped = column.percent.map_or(0.0, |p| p.clamp(0.0, left));
        column.percent = None;
        if capped > 0.0 {
            column.percent = Some(capped);
            left -= capped;
        }
    }
}

/// Spreads a spanning cell's needs over its columns (LayoutNG's
/// `DistributeColspanCellToColumnsAuto`): its percentage over the columns
/// without one, by their max-content; its min- and max-content, less the
/// spacing between the columns, by the width distribution itself. Columns
/// stay auto even when the cell has a fixed width (probed).
fn distribute_spanning(
    span: &mut [Column],
    cell: &CellConstraint,
    spacing: f32,
    scratch: &mut Vec<f32>,
) {
    let real = span.iter().filter(|c| !c.mergeable).count();
    let inner_spacing = spacing * real.saturating_sub(1) as f32;
    if let Some(percent) = cell.percent {
        distribute_percent(span, percent);
    }
    scratch.clear();
    scratch.resize(span.len(), 0.0);
    distribute::auto((cell.min - inner_spacing).max(0.0), span, true, scratch);
    for (column, &size) in span.iter_mut().zip(scratch.iter()) {
        column.min = column.min.max(size);
    }
    distribute::auto(
        (cell.max - inner_spacing).max(0.0),
        span,
        cell.constrained,
        scratch,
    );
    for (column, &size) in span.iter_mut().zip(scratch.iter()) {
        column.max = column.max.max(size).max(column.min);
    }
}

/// What a spanning cell's percentage leaves after its columns' own goes to
/// the columns without one, by max-content (probed: 50% over columns 20
/// and 36 wide gives 17.9% and 32.1%).
fn distribute_percent(span: &mut [Column], percent: f32) {
    let taken: f32 = span.iter().filter_map(|c| c.percent).sum();
    let left = percent - taken;
    let open = span
        .iter()
        .filter(|c| c.percent.is_none() && !c.mergeable)
        .count();
    if left <= 0.0 || open == 0 {
        return;
    }
    let total_max: f32 = span
        .iter()
        .filter(|c| c.percent.is_none() && !c.mergeable)
        .map(|c| c.max)
        .sum();
    for column in span
        .iter_mut()
        .filter(|c| c.percent.is_none() && !c.mergeable)
    {
        column.percent = Some(if total_max > 0.0 {
            left * column.max / total_max
        } else {
            left / open as f32
        });
    }
}

/// The columns of a fixed-layout table: `<col>` widths, then the first
/// row's cells (a spanning cell's width, less the spacing inside the span,
/// split equally over the span: probed); everything else is auto. `first_row` gives each
/// first-row cell's width as a length plus a percentage.
pub fn fixed(
    grid: &Grid,
    defined: &[LengthAuto],
    first_row: &[(usize, usize, LengthPercentage)],
    spacing: f32,
) -> Vec<FixedColumn> {
    let mut columns = vec![FixedColumn::default(); grid.columns];
    for (column, width) in columns.iter_mut().zip(defined) {
        if let LengthAuto::Length(length) = *width {
            *column = FixedColumn {
                length: clamp_px(length.px).max(0.0),
                percent: length.percent.max(0.0),
                specified: true,
            };
        }
    }
    for &(start, span, width) in first_row {
        let Some(slots) = columns.get_mut(start..start + span) else {
            continue;
        };
        // Probed: beside a `<col>` that sizes one of its columns, the
        // other still gets only its share of the span.
        let share = span.max(1) as f32;
        let inside = spacing * span.saturating_sub(1) as f32;
        let length = (clamp_px(width.px) - inside).max(0.0) / share;
        for column in slots.iter_mut().filter(|c| !c.specified) {
            *column = FixedColumn {
                length,
                percent: width.percent.max(0.0) / share,
                specified: true,
            };
        }
    }
    columns
}

/// The grid's min- and max-content widths: its columns and the border
/// spacing around them (Chrome's `ComputeGridInlineMinMax`). A percentage
/// column needs the table wide enough that its percentage covers its
/// max-content, and the other columns need what the percentages leave.
pub fn grid_widths(columns: &[Column], spacing: f32) -> IntrinsicWidths {
    let real = columns.iter().filter(|c| !c.mergeable).count();
    let spacing = if real == 0 {
        0.0
    } else {
        spacing * (real + 1) as f32
    };
    let mut min = 0.0;
    let mut max = 0.0;
    let mut percent_left = 100.0_f32;
    let mut from_percent = 0.0_f32;
    let mut other_max = 0.0;
    for column in columns.iter().filter(|c| !c.mergeable) {
        min += column.min;
        max += column.max;
        match column.percent {
            Some(percent) => {
                if percent > 0.0 {
                    from_percent = from_percent.max(column.max * 100.0 / percent);
                }
                percent_left -= percent;
            }
            None => other_max += column.max,
        }
    }
    if other_max > 0.0 {
        // `table-auto-widths`-like auto tables with a 50% column: the rest
        // must fit in the other 50%. With nothing left it cannot, and the
        // table wants all the room there is.
        from_percent = from_percent.max(if percent_left > 0.0 {
            other_max * 100.0 / percent_left
        } else {
            MAX_COORDINATE
        });
    }
    IntrinsicWidths {
        min: clamp_px(min + spacing),
        max: clamp_px(max.max(from_percent) + spacing).max(clamp_px(min + spacing)),
    }
}

/// The fixed-layout grid's min-content width: its lengths and spacing
/// (fixed tables do not shrink their columns below their widths).
pub fn fixed_widths(columns: &[FixedColumn], spacing: f32) -> IntrinsicWidths {
    let spacing = if columns.is_empty() {
        0.0
    } else {
        spacing * (columns.len() + 1) as f32
    };
    let width = clamp_px(columns.iter().map(|c| c.length).sum::<f32>() + spacing);
    IntrinsicWidths {
        min: width,
        max: width,
    }
}
