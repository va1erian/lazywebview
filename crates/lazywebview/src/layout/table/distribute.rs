//! Sharing a width among columns: CSS Tables 3's width distribution
//! algorithm as Chrome's LayoutNG implements it
//! (`DistributeInlineSizeToComputedInlineSizeAuto` / `…Fixed`).
//!
//! Auto layout tries the guesses in order — every column at its minimum;
//! percentage columns at their percentage; fixed columns at their width;
//! auto columns at their max-content — and interpolates inside the first
//! band that reaches the target. Above every guess the excess goes to auto
//! columns in proportion to their max-content, else to fixed ones, else to
//! percentage ones. The fixtures that pin each band are named where they
//! are handled. Mergeable columns (spanned only, `columns.rs`) take no part
//! and get 0.

use super::columns::{Column, FixedColumn};

/// The guesses, as in the spec.
const MIN: usize = 0;
const PERCENT: usize = 1;
const SPECIFIED: usize = 2;
const MAX: usize = 3;

#[derive(Default)]
struct Totals {
    guess: [f32; 4],
    /// How much each band grows its columns by, for interpolation.
    increase: [f32; 4],
    percent: f32,
    auto_max: f32,
    fixed_max: f32,
    percent_count: usize,
    fixed_count: usize,
    auto_count: usize,
}

/// A percentage column at `target`: never below its minimum.
fn percent_size(column: &Column, percent: f32, target: f32) -> f32 {
    column.min.max(target * percent / 100.0)
}

fn totals(columns: &[Column], target: f32) -> Totals {
    let mut t = Totals::default();
    for column in columns.iter().filter(|c| !c.mergeable) {
        t.guess[MIN] += column.min;
        if let Some(percent) = column.percent {
            let size = percent_size(column, percent, target);
            t.percent_count += 1;
            t.percent += percent;
            t.guess[PERCENT] += size;
            t.guess[SPECIFIED] += size;
            t.guess[MAX] += size;
            t.increase[PERCENT] += size - column.min;
        } else if column.constrained {
            t.fixed_count += 1;
            t.fixed_max += column.max;
            t.guess[PERCENT] += column.min;
            t.guess[SPECIFIED] += column.max;
            t.guess[MAX] += column.max;
            t.increase[SPECIFIED] += column.max - column.min;
        } else {
            t.auto_count += 1;
            t.auto_max += column.max;
            t.guess[PERCENT] += column.min;
            t.guess[SPECIFIED] += column.min;
            t.guess[MAX] += column.max;
            t.increase[MAX] += column.max - column.min;
        }
    }
    t
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Percent(f32),
    Fixed,
    Auto,
}

fn kind(column: &Column) -> Kind {
    match column.percent {
        Some(percent) => Kind::Percent(percent),
        None if column.constrained => Kind::Fixed,
        None => Kind::Auto,
    }
}

/// Widths for `columns` that add up to `target` (or to their minimums, if
/// those are more), into `out`, which is as long as `columns`.
/// `constrained_target` lets fixed columns grow past their width when
/// nothing else can (true for a table's own width; for a spanning cell,
/// whether the cell has a fixed width).
pub fn auto(target: f32, columns: &[Column], constrained_target: bool, out: &mut [f32]) {
    let t = totals(columns, target);
    let target = target.max(t.guess[MIN]);
    let band = [MIN, PERCENT, SPECIFIED, MAX]
        .into_iter()
        .find(|&band| t.guess[band] >= target);
    for (size, column) in out.iter_mut().zip(columns) {
        *size = if column.mergeable {
            0.0
        } else {
            size_in_band(column, band, target, &t, constrained_target)
        };
    }
}

/// One column's width when the target falls in `band` (`None`: above
/// every guess).
fn size_in_band(
    column: &Column,
    band: Option<usize>,
    target: f32,
    t: &Totals,
    constrained_target: bool,
) -> f32 {
    let at_percent = |percent| percent_size(column, percent, target);
    let share = |weight: f32, total: f32, count: usize, from: usize| {
        let excess = target - t.guess[from];
        if total > 0.0 {
            excess * weight / total
        } else {
            excess / count.max(1) as f32
        }
    };
    match (band, kind(column)) {
        (Some(MIN), _) => column.min,
        // `table-percent-columns`, and percentages over 100% (probed).
        (Some(PERCENT), Kind::Percent(percent)) => {
            let increase = at_percent(percent) - column.min;
            column.min + share(increase, t.increase[PERCENT], t.percent_count, MIN)
        }
        (Some(PERCENT), _) => column.min,
        (Some(SPECIFIED), Kind::Percent(percent)) => at_percent(percent),
        (Some(SPECIFIED), Kind::Fixed) => {
            let increase = column.max - column.min;
            column.min + share(increase, t.increase[SPECIFIED], t.fixed_count, PERCENT)
        }
        (Some(SPECIFIED), Kind::Auto) => column.min,
        (Some(_), Kind::Percent(percent)) => at_percent(percent),
        (Some(_), Kind::Fixed) => column.max,
        // `table-auto-widths`: between min- and max-content, auto columns
        // grow by their max − min.
        (Some(_), Kind::Auto) => {
            let increase = column.max - column.min;
            column.min + share(increase, t.increase[MAX], t.auto_count, SPECIFIED)
        }
        (None, kind) => above_max(column, kind, target, t, constrained_target),
    }
}

/// Past every guess: the excess goes to auto columns by max-content
/// (`table-spans-valign`), else to fixed columns by width (probed: only
/// fixed cells in a wider table), else to percentage columns by
/// percentage.
fn above_max(column: &Column, kind: Kind, target: f32, t: &Totals, constrained: bool) -> f32 {
    let excess = target - t.guess[MAX];
    let share = |weight: f32, total: f32, count: usize| {
        if total > 0.0 {
            excess * weight / total
        } else {
            excess / count.max(1) as f32
        }
    };
    let grows_fixed = t.auto_count == 0 && t.fixed_count > 0 && constrained;
    let grows_percent = t.auto_count == 0 && !grows_fixed && t.percent_count > 0;
    match kind {
        Kind::Auto => column.max + share(column.max, t.auto_max, t.auto_count),
        Kind::Fixed if grows_fixed => column.max + share(column.max, t.fixed_max, t.fixed_count),
        Kind::Fixed => column.max,
        Kind::Percent(percent) if grows_percent => {
            percent_size(column, percent, target) + share(percent, t.percent, t.percent_count)
        }
        Kind::Percent(percent) => percent_size(column, percent, target),
    }
}

/// Fixed layout (CSS 2.1 §17.5.2.1): columns keep the widths the `<col>`s
/// and first row gave them, auto columns share what is left equally
/// (`table-fixed-layout`), and when there are none the excess goes to the
/// sized columns in proportion to their widths (probed). Percentages are
/// cut down first if the widths do not fit.
pub fn fixed(target: f32, columns: &[FixedColumn], out: &mut [f32]) {
    let lengths: f32 = columns.iter().map(|c| c.length).sum();
    let percents: f32 = columns.iter().map(|c| c.percent * target / 100.0).sum();
    let scale = if lengths + percents > target && percents > 0.0 {
        ((target - lengths) / percents).max(0.0)
    } else {
        1.0
    };
    let size = |c: &FixedColumn| c.length + c.percent * target / 100.0 * scale;
    let specified: f32 = columns.iter().filter(|c| c.specified).map(size).sum();
    let autos = columns.iter().filter(|c| !c.specified).count();
    let excess = (target - specified).max(0.0);
    for (out, column) in out.iter_mut().zip(columns) {
        *out = match (column.specified, autos) {
            (false, _) => excess / autos.max(1) as f32,
            (true, 0) if specified > 0.0 => size(column) * (1.0 + excess / specified),
            (true, 0) => excess / columns.len().max(1) as f32,
            (true, _) => size(column),
        };
    }
}
