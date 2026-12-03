//! Row heights (CSS 2.1 §17.5.3, CSS Tables 3 §3.10, as LayoutNG does
//! it): each row is as tall as its own `height`, its one-row cells and the
//! baseline its baseline-aligned cells share; a cell spanning rows that
//! needs more grows them; a table `height` beyond the rows grows them too.

use std::ops::Range;

use super::cell::{Align, LaidCell};
use super::grid::Grid;

/// One row being sized.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Row {
    pub height: f32,
    /// The deepest baseline of its baseline-aligned cells, from its top.
    pub ascent: Option<f32>,
    /// The most any of those cells needs below that baseline.
    descent: f32,
    /// A `height` of its own or of one of its cells fixed it: it grows
    /// only when no auto row can.
    pub fixed: bool,
    /// A percentage `height`, of the table's.
    pub percent: Option<f32>,
}

impl Row {
    pub fn new(height: f32, fixed: bool, percent: Option<f32>) -> Self {
        Row {
            height: height.max(0.0),
            fixed,
            percent,
            ..Row::default()
        }
    }
}

/// What sizes the rows beyond their cells.
pub struct Constraints<'a> {
    /// Per cell: whether its own `height` is fixed.
    pub fixed_cells: &'a [bool],
    /// Vertical border spacing.
    pub spacing: f32,
    /// The height the rows must fill, spacing excluded, if the table has
    /// one.
    pub target: Option<f32>,
    /// What a row's percentage `height` is a percentage of.
    pub percent_base: Option<f32>,
}

/// Sizes `rows` for `grid`'s `cells`.
pub fn size(rows: &mut [Row], grid: &Grid, cells: &[LaidCell], constraints: &Constraints<'_>) {
    for ((cell, laid), &fixed) in grid.cells.iter().zip(cells).zip(constraints.fixed_cells) {
        let Some(row) = rows.get_mut(cell.row) else {
            continue;
        };
        // A spanning cell shares its first row's baseline
        // (probed: a rowspan cell aligned with a 40 px glyph beside it).
        if laid.align == Align::Baseline {
            row.ascent = Some(row.ascent.map_or(laid.baseline, |a| a.max(laid.baseline)));
            if cell.row_span == 1 {
                row.descent = row.descent.max(laid.min_height - laid.baseline);
            }
        }
        if cell.row_span == 1 {
            row.height = row.height.max(laid.min_height);
            row.fixed |= fixed;
        }
    }
    for row in rows.iter_mut() {
        row.height = row.height.max(row.ascent.unwrap_or(0.0) + row.descent);
        if let (Some(percent), Some(base)) = (row.percent, constraints.percent_base) {
            row.height = row.height.max(base * percent / 100.0);
        }
    }
    let mut spanning: Vec<usize> = (0..grid.cells.len())
        .filter(|&i| grid.cells.get(i).is_some_and(|c| c.row_span > 1))
        .collect();
    spanning.sort_by_key(|&i| grid.cells.get(i).map_or(0, |c| c.row_span));
    for index in spanning {
        if let (Some(cell), Some(laid)) = (grid.cells.get(index), cells.get(index)) {
            grow(rows, cell.rows(), laid.min_height, constraints.spacing);
        }
    }
    if let Some(target) = constraints.target {
        grow(rows, 0..rows.len(), target, 0.0);
    }
}

/// Makes `rows[range]` and the spacing between them at least `needed`.
fn grow(rows: &mut [Row], range: Range<usize>, needed: f32, spacing: f32) {
    let Some(rows) = rows.get_mut(range) else {
        return;
    };
    let inner = spacing * rows.len().saturating_sub(1) as f32;
    let have: f32 = rows.iter().map(|r| r.height).sum::<f32>() + inner;
    if needed > have {
        distribute(rows, needed - have);
    }
}

/// Spreads `excess` over `rows`: first over auto rows with content, by
/// height (`table-height-percent`: the one row without a `height` takes
/// all of it); then over empty auto rows equally; then over fixed rows by
/// height (probed); then over all equally.
fn distribute(rows: &mut [Row], excess: f32) {
    let auto = |r: &Row| !r.fixed && r.percent.is_none();
    let groups: [&dyn Fn(&Row) -> bool; 4] = [
        &|r| auto(r) && r.height > 0.0,
        &auto,
        &|r| r.height > 0.0,
        &|_| true,
    ];
    for takes in groups {
        let count = rows.iter().filter(|r| takes(r)).count();
        if count == 0 {
            continue;
        }
        let total: f32 = rows.iter().filter(|r| takes(r)).map(|r| r.height).sum();
        for row in rows.iter_mut().filter(|r| takes(r)) {
            row.height += if total > 0.0 {
                excess * row.height / total
            } else {
                excess / count as f32
            };
        }
        return;
    }
}

/// Where `cell`'s content goes down in a box `height` tall in a row whose
/// baseline is `ascent`.
pub fn content_offset(laid: &LaidCell, height: f32, ascent: Option<f32>) -> f32 {
    let room = (height - laid.content_height).max(0.0);
    match laid.align {
        Align::Top => 0.0,
        Align::Middle => room / 2.0,
        Align::Bottom => room,
        Align::Baseline => (ascent.unwrap_or(laid.baseline) - laid.baseline).clamp(0.0, room),
    }
}
