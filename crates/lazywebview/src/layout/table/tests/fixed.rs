//! `table-layout: fixed`: `table-fixed-layout` and probed pages.

use super::*;
use crate::style::TableLayout;

fn fixed_table(width: f32) -> ComputedStyle {
    table()
        .with(|s| s.table_layout = TableLayout::Fixed)
        .width(width)
        .border(1.0)
}

#[test]
fn first_row_and_cols_decide() {
    let mut page = Page::new();
    let t = page.element(
        page.body,
        known::TABLE,
        &[],
        fixed_table(400.0).spacing(0.0),
    );
    let (tbody, tr1) = page.group_and_row(t);
    let bordered = cell().border(1.0);
    let fixed = page.cell(tr1, &[], bordered.width(100.0), words("fixed"));
    let long = words("averyveryverylongunbreakablewordthatoverflows");
    let overflowing = page.cell(tr1, &[], bordered, long);
    let c = page.cell(tr1, &[], bordered, words("c"));
    let tr2 = page.element(tbody, known::TR, &[], row());
    let text = words("second row does not change widths at all");
    let second_row = page.cell(tr2, &[], bordered, text);
    let b = page.cell(tr2, &[], bordered, words("b"));
    let with_cols = page.element(page.body, known::TABLE, &[], fixed_table(300.0));
    let group_style = display(Display::TableColumnGroup);
    let colgroup = page.element(with_cols, known::COLGROUP, &[], group_style);
    let column = display(Display::TableColumn);
    let col1 = page.element(colgroup, known::COL, &[], column.width(50.0));
    let col2 = page.element(colgroup, known::COL, &[], column);
    let (_, tr) = page.group_and_row(with_cols);
    let a = page.cell(tr, &[], bordered, words("a"));
    let last = page.cell(tr, &[], bordered, words("b"));
    for width in [784.0, 464.0] {
        let r = page.render_in(&[(t, 8.0), (with_cols, 146.0)], width);
        assert_box(&r, t, [8.0, 8.0, 400.0, 138.0]);
        assert_box(&r, fixed, [9.0, 9.0, 104.0, 20.0]);
        assert_box(&r, overflowing, [113.0, 9.0, 147.0, 20.0]);
        assert_box(&r, c, [260.0, 9.0, 147.0, 20.0]);
        assert_box(&r, tr2, [9.0, 29.0, 398.0, 116.0]);
        assert_box(&r, second_row, [9.0, 29.0, 104.0, 116.0]);
        assert_word(&r, second_row, [11.0, 31.0]);
        assert_word(&r, b, [115.0, 79.0]);
        assert_box(&r, tbody, [9.0, 9.0, 398.0, 136.0]);
        assert_box(&r, with_cols, [8.0, 146.0, 300.0, 26.0]);
        assert_box(&r, colgroup, [11.0, 149.0, 294.0, 20.0]);
        assert_box(&r, col1, [11.0, 149.0, 50.0, 20.0]);
        assert_box(&r, col2, [63.0, 149.0, 242.0, 20.0]);
        assert_box(&r, a, [11.0, 149.0, 50.0, 20.0]);
        assert_box(&r, last, [63.0, 149.0, 242.0, 20.0]);
    }
}

/// Probed: a percentage in fixed layout is of the assignable width plus
/// the cell's padding and border; a spanning first-row cell without a
/// width leaves its columns auto.
#[test]
fn percentages_and_spans_in_the_first_row() {
    let mut page = Page::new();
    let t = page.element(
        page.body,
        known::TABLE,
        &[],
        fixed_table(400.0).spacing(0.0),
    );
    let (_, tr) = page.group_and_row(t);
    let bordered = cell().border(1.0);
    let a = page.cell(tr, &[], bordered.width_percent(20.0), words("a"));
    let b = page.cell(tr, &[(known::COLSPAN, "2")], bordered, words("b"));
    let c = page.cell(tr, &[], bordered.width(50.0), words("c"));
    let r = page.render(&[(t, 8.0)]);
    assert_box(&r, a, [9.0, 9.0, 83.59, 20.0]);
    assert_box(&r, b, [92.59, 9.0, 260.41, 20.0]);
    assert_box(&r, c, [353.0, 9.0, 54.0, 20.0]);
}

/// Probed: fixed widths wider than the table widen it; narrower ones
/// share the excess by width when no column is auto.
#[test]
fn fixed_widths_overflow_or_share() {
    let mut page = Page::new();
    let narrow = page.element(
        page.body,
        known::TABLE,
        &[],
        fixed_table(100.0).spacing(0.0),
    );
    let (_, tr) = page.group_and_row(narrow);
    let bordered = cell().border(1.0);
    let a = page.cell(tr, &[], bordered.width(80.0), words("a"));
    let b = page.cell(tr, &[], bordered.width(60.0), words("b"));
    let wide = page.element(
        page.body,
        known::TABLE,
        &[],
        fixed_table(300.0).spacing(0.0),
    );
    let (_, tr) = page.group_and_row(wide);
    let c = page.cell(tr, &[], bordered.width(100.0), words("a"));
    let d = page.cell(tr, &[], bordered.width(50.0), words("b"));
    let r = page.render(&[(narrow, 30.0), (wide, 52.0)]);
    assert_box(&r, narrow, [8.0, 30.0, 150.0, 22.0]);
    assert_box(&r, a, [9.0, 31.0, 84.0, 20.0]);
    assert_box(&r, b, [93.0, 31.0, 64.0, 20.0]);
    assert_box(&r, c, [9.0, 53.0, 196.14, 20.0]);
    assert_box(&r, d, [205.14, 53.0, 101.86, 20.0]);
}

/// Probed: a `<colgroup span=2>` with a width, then a group whose
/// `<col span=2>` has none.
#[test]
fn column_spans_and_group_widths() {
    let mut page = Page::new();
    let t = page.element(
        page.body,
        known::TABLE,
        &[],
        fixed_table(300.0).spacing(0.0),
    );
    let group_style = display(Display::TableColumnGroup);
    let span = [(known::SPAN, "2")];
    let sized = page.element(t, known::COLGROUP, &span, group_style.width(40.0));
    let open = page.element(t, known::COLGROUP, &[], group_style);
    let col = page.element(open, known::COL, &span, display(Display::TableColumn));
    let (_, tr) = page.group_and_row(t);
    let bordered = cell().border(1.0);
    let cells: Vec<NodeId> = ["a", "b", "c", "d"]
        .into_iter()
        .map(|text| page.cell(tr, &[], bordered, words(text)))
        .collect();
    let r = page.render(&[(t, 74.0)]);
    assert_box(&r, sized, [9.0, 75.0, 80.0, 20.0]);
    assert_box(&r, open, [89.0, 75.0, 218.0, 20.0]);
    assert_box(&r, col, [89.0, 75.0, 218.0, 20.0]);
    let expected = [[9.0, 40.0], [49.0, 40.0], [89.0, 109.0], [198.0, 109.0]];
    for (&cell, [x, width]) in cells.iter().zip(expected) {
        assert_box(&r, cell, [x, 75.0, width, 20.0]);
    }
}

/// Probed: a border-box percentage already holds the padding and border,
/// and a spanning width loses the spacing inside the span.
#[test]
fn border_box_percentages_and_spans_with_spacing() {
    let mut page = Page::new();
    let t = page.element(
        page.body,
        known::TABLE,
        &[],
        fixed_table(400.0).spacing(0.0),
    );
    let (_, tr) = page.group_and_row(t);
    let border_box = cell()
        .border(1.0)
        .padding(10.0)
        .width_percent(20.0)
        .with(|s| s.box_sizing = BoxSizing::BorderBox);
    let a = page.cell(tr, &[], border_box, words("a"));
    let b = page.cell(tr, &[], cell().border(1.0), words("b"));
    let spaced = page.element(page.body, known::TABLE, &[], fixed_table(400.0));
    let (tbody, tr) = page.group_and_row(spaced);
    let span = [(known::COLSPAN, "2")];
    let wide = page.cell(tr, &span, cell().border(1.0).width(200.0), words("a"));
    let c = page.cell(tr, &[], cell().border(1.0), words("c"));
    let tr = page.element(tbody, known::TR, &[], row());
    let below =
        [("d", 11.0, 101.0), ("e", 114.0, 101.0), ("f", 217.0, 188.0)].map(|(text, x, width)| {
            (
                page.cell(tr, &[], cell().border(1.0), words(text)),
                x,
                width,
            )
        });
    let r = page.render(&[(t, 60.0), (spaced, 100.0)]);
    assert_box(&r, a, [9.0, 61.0, 79.59, 38.0]);
    assert_box(&r, b, [88.59, 61.0, 318.41, 38.0]);
    assert_box(&r, wide, [11.0, 103.0, 204.0, 20.0]);
    assert_box(&r, c, [217.0, 103.0, 188.0, 20.0]);
    for (cell, x, width) in below {
        assert_box(&r, cell, [x, 125.0, width, 20.0]);
    }
}

/// Probed: a spanning first-row cell beside a `<col>` that sizes one of its
/// columns still gives the other only its share of the span.
#[test]
fn a_span_beside_a_sized_column_keeps_its_share() {
    let mut page = Page::new();
    let t = page.element(page.body, known::TABLE, &[], fixed_table(600.0));
    let column = display(Display::TableColumn);
    let sized = page.element(t, known::COL, &[], column.width(100.0));
    let shared = page.element(t, known::COL, &[], column);
    let rest = page.element(t, known::COL, &[], column);
    let (_, tr) = page.group_and_row(t);
    let span = [(known::COLSPAN, "2")];
    let a = page.cell(tr, &span, cell().border(1.0).width(300.0), words("a"));
    let b = page.cell(tr, &[], cell().border(1.0), words("b"));
    let r = page.render(&[(t, 8.0)]);
    assert_box(&r, sized, [11.0, 11.0, 100.0, 20.0]);
    assert_box(&r, shared, [113.0, 11.0, 151.0, 20.0]);
    assert_box(&r, rest, [266.0, 11.0, 339.0, 20.0]);
    assert_box(&r, a, [11.0, 11.0, 253.0, 20.0]);
    assert_box(&r, b, [266.0, 11.0, 339.0, 20.0]);
}
