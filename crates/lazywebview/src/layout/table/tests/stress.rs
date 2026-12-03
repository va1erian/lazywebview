//! Hostile and huge tables: the layout stays linear, bounded and finite.

use super::*;
use crate::limits::{MAX_COORDINATE, MAX_TABLE_SLOTS};

/// Every box laid out is finite, not negative, and within the coordinate
/// limit.
fn assert_sane(r: &Rendered) {
    for (node, rect) in &r.boxes {
        let values = [rect.x, rect.y, rect.width, rect.height];
        let sane = values
            .iter()
            .all(|v| v.is_finite() && v.abs() <= MAX_COORDINATE)
            && rect.width >= 0.0
            && rect.height >= 0.0;
        assert!(sane, "{node:?} at {values:?}");
    }
}

/// `depth` tables, each the only content of the previous one's cell;
/// returns the tables and cells from the outside in.
fn nest(page: &mut Page, depth: usize) -> (Vec<NodeId>, Vec<NodeId>) {
    let mut tables = vec![page.element(page.body, known::TABLE, &[], table())];
    let mut cells = Vec::new();
    for _ in 1..depth {
        let Some(&outer) = tables.last() else {
            break;
        };
        let (_, tr) = page.group_and_row(outer);
        let (cell, inner) = page.nesting_cell(tr, cell(), table());
        cells.push(cell);
        tables.push(inner);
    }
    if let Some(&innermost) = tables.last() {
        let (_, tr) = page.group_and_row(innermost);
        cells.push(page.cell(tr, &[], cell(), words("x")));
    }
    (tables, cells)
}

/// Auto-width tables nested in auto-width cells: the case that is
/// exponential when a cell is laid out to measure it. Each cell is laid out
/// exactly once, and each level is 6 px (spacing and padding) wider than
/// the one inside it.
#[test]
fn nested_tables_lay_each_cell_out_once() {
    const DEPTH: usize = 60;
    let mut page = Page::new();
    let (tables, cells) = nest(&mut page, DEPTH);
    let r = page.render(&[(tables[0], 8.0)]);
    assert_sane(&r);
    assert_eq!(r.layouts.len(), DEPTH);
    assert!(
        r.layouts.values().all(|&count| count == 1),
        "{:?}",
        r.layouts
    );
    for (level, &table) in tables.iter().enumerate() {
        let width = 22.0 + 6.0 * (DEPTH - 1 - level) as f32;
        let offset = 2.0 * level as f32 + 1.0 * level as f32;
        assert_box(&r, table, [8.0 + offset, 8.0 + offset, width, width]);
    }
    assert_word(
        &r,
        cells[DEPTH - 1],
        [8.0 + 3.0 * DEPTH as f32, 8.0 + 3.0 * DEPTH as f32],
    );
}

/// Deeper than the box tree keeps: the tree is cut, and what is left is
/// still laid out at most once per cell.
#[test]
fn nesting_past_the_box_depth_limit_is_cut() {
    let mut page = Page::new();
    let (tables, _) = nest(&mut page, 200);
    let r = page.render(&[(tables[0], 8.0)]);
    assert_sane(&r);
    assert!(
        r.layouts.values().all(|&count| count == 1),
        "{:?}",
        r.layouts
    );
}

#[test]
fn a_thousand_rows_of_fifty_cells() {
    const ROWS: usize = 1000;
    const COLUMNS: usize = 50;
    let mut page = Page::new();
    let t = page.element(page.body, known::TABLE, &[], table());
    let tbody = page.element(t, known::TBODY, &[], group());
    let mut last = None;
    for _ in 0..ROWS {
        let tr = page.element(tbody, known::TR, &[], row());
        for _ in 0..COLUMNS {
            last = Some(page.cell(tr, &[], cell(), words("x")));
        }
    }
    let r = page.render(&[(t, 8.0)]);
    assert_eq!(r.layouts.len(), ROWS * COLUMNS);
    assert!(r.layouts.values().all(|&count| count == 1));
    let pitch = 20.0;
    let width = 2.0 + COLUMNS as f32 * pitch;
    let height = 2.0 + ROWS as f32 * pitch;
    assert_box(&r, t, [8.0, 8.0, width, height]);
    if let Some(last) = last {
        let x = 10.0 + (COLUMNS - 1) as f32 * pitch;
        let y = 10.0 + (ROWS - 1) as f32 * pitch;
        assert_box(&r, last, [x, y, 18.0, 18.0]);
    }
}

/// Spans past the limits are clamped, a rowspan stops at its group's end,
/// and columns only spanned take no room (probed).
#[test]
fn absurd_spans_are_clamped() {
    let mut page = Page::new();
    let t = page.element(page.body, known::TABLE, &[], table());
    let (_, tr) = page.group_and_row(t);
    let spans = [(known::COLSPAN, "4294967296"), (known::ROWSPAN, "65534")];
    let huge = page.cell(tr, &spans, cell(), words("x"));
    let r = page.render(&[(t, 8.0)]);
    assert_box(&r, t, [8.0, 8.0, 22.0, 22.0]);
    assert_box(&r, huge, [10.0, 10.0, 18.0, 18.0]);
}

/// A grid past `MAX_TABLE_SLOTS` drops the cells that do not fit rather
/// than allocating for them.
#[test]
fn the_slot_budget_holds() {
    let rows = MAX_TABLE_SLOTS / 1000 + 1;
    let mut page = Page::new();
    let t = page.element(page.body, known::TABLE, &[], table());
    let tbody = page.element(t, known::TBODY, &[], group());
    let mut spanning = Vec::new();
    for _ in 0..rows {
        let tr = page.element(tbody, known::TR, &[], row());
        spanning.push(page.cell(tr, &[(known::COLSPAN, "1000")], cell(), words("x")));
    }
    let r = page.render(&[(t, 8.0)]);
    assert_sane(&r);
    assert!(spanning.iter().all(|cell| !r.boxes.contains_key(cell)));
}

/// Widths no page means: infinite, NaN, a column of `f32::MAX`.
#[test]
fn absurd_widths_stay_finite() {
    let mut page = Page::new();
    let mut tables = Vec::new();
    for width in [f32::MAX, f32::INFINITY, f32::NAN, -1e30] {
        let t = page.element(page.body, known::TABLE, &[], table().width(width));
        let (_, tr) = page.group_and_row(t);
        page.cell(tr, &[], cell().width(width), words("x"));
        page.cell(tr, &[], cell().width_percent(width), words("y"));
        tables.push((t, 8.0));
    }
    let r = page.render(&tables);
    assert_sane(&r);
}

/// Percentages summing far past 100% in an auto table (probed): the first
/// two share the line less the others' min-content.
#[test]
fn percentages_past_100_fill_the_line() {
    let mut page = Page::new();
    let t = page.element(page.body, known::TABLE, &[], table());
    let (_, tr) = page.group_and_row(t);
    let cells: Vec<NodeId> = (0..5)
        .map(|_| page.cell(tr, &[], cell().width_percent(50.0), words("x")))
        .collect();
    let r = page.render(&[(t, 8.0)]);
    assert_sane(&r);
    assert_box(&r, t, [8.0, 8.0, 784.0, 22.0]);
    let expected = [
        [10.0, 359.0],
        [371.0, 359.0],
        [732.0, 18.0],
        [752.0, 18.0],
        [772.0, 18.0],
    ];
    for (&cell, [x, width]) in cells.iter().zip(expected) {
        assert_box(&r, cell, [x, 10.0, width, 18.0]);
    }
}

/// A zero-width table holds its content (probed); in a zero-width
/// container it overflows rather than going negative.
#[test]
fn zero_width_tables() {
    let mut page = Page::new();
    let zero = page.element(page.body, known::TABLE, &[], table().width(0.0));
    let (_, tr) = page.group_and_row(zero);
    let cell = page.cell(tr, &[], cell(), words("abc"));
    let empty = page.element(page.body, known::TABLE, &[], table().width(0.0));
    for width in [784.0, 0.0] {
        let r = page.render_in(&[(zero, 8.0), (empty, 30.0)], width);
        assert_sane(&r);
        assert_box(&r, zero, [8.0, 8.0, 54.0, 22.0]);
        assert_box(&r, cell, [10.0, 10.0, 50.0, 18.0]);
        assert_box(&r, empty, [8.0, 30.0, 0.0, 0.0]);
    }
}
