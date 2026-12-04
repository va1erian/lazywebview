//! Row heights, row order and baselines measured in Chrome on scratch
//! pages (`border=1` tables, the harness's fixed font).

use super::*;

/// A `<td>` of a `border=1` table holding `text` (`\n` is a `<br>`).
fn td(page: &mut Page, tr: NodeId, style: ComputedStyle, text: &str) -> NodeId {
    page.cell(tr, &[], style.border(1.0), words(text))
}

fn bordered(page: &mut Page) -> NodeId {
    page.element(page.body, known::TABLE, &[], table().border(1.0))
}

/// What a rowspan needs beyond its rows goes evenly to rows without a
/// height, else to all of them.
#[test]
fn a_rowspan_grows_the_rows_it_spans() {
    let mut page = Page::new();
    let mut tables = Vec::new();
    for height in [None, Some(30.0)] {
        let t = bordered(&mut page);
        let (tbody, first) = page.group_and_row(t);
        let tall = [(known::ROWSPAN, "2")];
        page.cell(first, &tall, cell().border(1.0), words("a\nb\nc\nd"));
        let x_style = height.map_or(cell(), |h| cell().height(h));
        let x = td(&mut page, first, x_style, "x");
        let second = page.element(tbody, known::TR, &[], row());
        let y = td(&mut page, second, cell(), "y");
        tables.push((t, first, x, second, y));
    }
    let r = page.render(&[(tables[0].0, 126.0), (tables[1].0, 200.0)]);
    let (even, first, x, second, y) = tables[0];
    assert_box(&r, even, [8.0, 126.0, 48.0, 74.0]);
    assert_box(&r, first, [11.0, 129.0, 42.0, 33.0]);
    assert_word(&r, x, [35.0, 137.5]);
    assert_box(&r, second, [11.0, 164.0, 42.0, 33.0]);
    assert_box(&r, y, [33.0, 164.0, 20.0, 33.0]);
    let (_, first, x, second, _) = tables[1];
    assert_box(&r, first, [11.0, 203.0, 42.0, 34.0]);
    assert_box(&r, x, [33.0, 203.0, 20.0, 34.0]);
    assert_box(&r, second, [11.0, 239.0, 42.0, 32.0]);
}

/// Empty rows keep their spacing; an empty table is its borders.
#[test]
fn empty_rows_and_tables() {
    let mut page = Page::new();
    let t = bordered(&mut page);
    let (tbody, before) = page.group_and_row(t);
    let middle = page.element(tbody, known::TR, &[], row());
    td(&mut page, middle, cell(), "a");
    let after = page.element(tbody, known::TR, &[], row());
    let empty = bordered(&mut page);
    let r = page.render(&[(t, 408.0), (empty, 438.0)]);
    assert_box(&r, t, [8.0, 408.0, 26.0, 30.0]);
    assert_box(&r, before, [11.0, 411.0, 20.0, 0.0]);
    assert_box(&r, middle, [11.0, 413.0, 20.0, 20.0]);
    assert_box(&r, after, [11.0, 435.0, 20.0, 0.0]);
    assert_box(&r, empty, [8.0, 438.0, 2.0, 2.0]);
}

/// The header group goes first and the footer group last wherever they
/// are; `rowspan=0` reaches the end of its group.
#[test]
fn header_first_footer_last_and_rowspan_zero() {
    let mut page = Page::new();
    let t = bordered(&mut page);
    let footer_style = group().with(|s| s.display = Display::TableFooterGroup);
    let tfoot = page.element(t, known::TFOOT, &[], footer_style);
    let tr = page.element(tfoot, known::TR, &[], row());
    td(&mut page, tr, cell(), "foot");
    let tbody = page.element(t, known::TBODY, &[], group());
    let tr = page.element(tbody, known::TR, &[], row());
    let zero = page.cell(
        tr,
        &[(known::ROWSPAN, "0")],
        cell().border(1.0),
        words("zero"),
    );
    let b1 = td(&mut page, tr, cell(), "b1");
    let tr = page.element(tbody, known::TR, &[], row());
    let b2 = td(&mut page, tr, cell(), "b2");
    let header_style = group().with(|s| s.display = Display::TableHeaderGroup);
    let thead = page.element(t, known::THEAD, &[], header_style);
    let tr = page.element(thead, known::TR, &[], row());
    td(&mut page, tr, cell(), "head");
    let r = page.render(&[(t, 96.0)]);
    assert_box(&r, t, [8.0, 96.0, 112.0, 92.0]);
    assert_box(&r, thead, [11.0, 99.0, 106.0, 20.0]);
    assert_box(&r, tbody, [11.0, 121.0, 106.0, 42.0]);
    assert_box(&r, zero, [11.0, 121.0, 68.0, 42.0]);
    assert_word(&r, zero, [13.0, 134.0]);
    assert_box(&r, b1, [81.0, 121.0, 36.0, 20.0]);
    assert_box(&r, b2, [81.0, 143.0, 36.0, 20.0]);
    assert_box(&r, tfoot, [11.0, 165.0, 106.0, 20.0]);
}

/// A table's height goes to its rows: by their heights when they all have
/// one, else to the non-empty auto rows; a percentage row takes its share
/// of the height less the spacing.
#[test]
fn a_tall_table_shares_its_height() {
    let mut page = Page::new();
    let tall = table().border(1.0).height(150.0);
    let fixed = page.element(page.body, known::TABLE, &[], tall);
    let (tbody, fixed_a) = page.group_and_row(fixed);
    let a = td(&mut page, fixed_a, cell().height(20.0), "a");
    let fixed_b = page.element(tbody, known::TR, &[], row());
    td(&mut page, fixed_b, cell().height(30.0), "b");
    let auto = page.element(page.body, known::TABLE, &[], tall);
    let (tbody, auto_a) = page.group_and_row(auto);
    td(&mut page, auto_a, cell(), "a");
    let auto_b = page.element(tbody, known::TR, &[], row());
    td(&mut page, auto_b, cell(), "b\nb");
    let auto_empty = page.element(tbody, known::TR, &[], row());
    td(&mut page, auto_empty, cell(), "");
    let percent = page.element(page.body, known::TABLE, &[], tall);
    let tbody = page.element(percent, known::TBODY, &[], group());
    let half = row().with(|s| {
        s.height = LengthAuto::Length(LengthPercentage {
            px: 0.0,
            percent: 50.0,
        })
    });
    let percent_a = page.element(tbody, known::TR, &[], half);
    td(&mut page, percent_a, cell(), "a");
    let percent_b = page.element(tbody, known::TR, &[], row());
    td(&mut page, percent_b, cell(), "b");
    let r = page.render(&[(fixed, 188.0), (auto, 338.0), (percent, 488.0)]);
    assert_box(&r, fixed, [8.0, 188.0, 26.0, 150.0]);
    assert_box(&r, fixed_a, [11.0, 191.0, 20.0, 58.75]);
    assert_word(&r, a, [13.0, 212.38]);
    assert_box(&r, fixed_b, [11.0, 251.75, 20.0, 83.25]);
    assert_box(&r, auto_a, [11.0, 341.0, 20.0, 46.66]);
    assert_box(&r, auto_b, [11.0, 389.66, 20.0, 84.0]);
    assert_box(&r, auto_empty, [11.0, 475.66, 20.0, 9.34]);
    assert_box(&r, percent_a, [11.0, 491.0, 20.0, 72.0]);
    assert_box(&r, percent_b, [11.0, 565.0, 20.0, 70.0]);
}

/// Without a table height a percentage row is auto: a rowspan's surplus
/// splits evenly (probed).
#[test]
fn a_percentage_row_in_an_auto_table_is_auto() {
    let mut page = Page::new();
    let t = bordered(&mut page);
    let tbody = page.element(t, known::TBODY, &[], group());
    let half = row().with(|s| {
        s.height = LengthAuto::Length(LengthPercentage {
            px: 0.0,
            percent: 50.0,
        })
    });
    let first = page.element(tbody, known::TR, &[], half);
    td(&mut page, first, cell(), "a");
    let tall = [(known::ROWSPAN, "2")];
    page.cell(first, &tall, cell().border(1.0), words("a\nb\nc\nd\ne\nf"));
    let second = page.element(tbody, known::TR, &[], row());
    td(&mut page, second, cell(), "b");
    let r = page.render(&[(t, 8.0)]);
    assert_box(&r, t, [8.0, 8.0, 48.0, 106.0]);
    assert_box(&r, first, [11.0, 11.0, 42.0, 49.0]);
    assert_box(&r, second, [11.0, 62.0, 42.0, 49.0]);
}

/// Baseline-aligned cells share their row's baseline, a rowspan cell its
/// first row's; the table's baseline is its first row's.
#[test]
fn baseline_cells_line_up() {
    let mut page = Page::new();
    let inline_table = table()
        .border(1.0)
        .with(|s| s.display = Display::InlineTable);
    let inline = page.element(page.body, known::TABLE, &[], inline_table);
    let (_, tr) = page.group_and_row(inline);
    let baseline = cell().valign(VerticalAlign::Baseline).border(1.0);
    let small = page.cell(tr, &[], baseline, words("a"));
    let big_style = baseline.font_size(32.0);
    let big = page.cell(tr, &[], big_style, sized_words(&[("B", 32.0)]));
    let spanning = bordered(&mut page);
    let (tbody, first) = page.group_and_row(spanning);
    let x = page.cell(first, &[(known::ROWSPAN, "2")], baseline, words("x"));
    let huge = page.cell(
        first,
        &[],
        baseline.font_size(40.0),
        sized_words(&[("Y", 40.0)]),
    );
    let second = page.element(tbody, known::TR, &[], row());
    let z = td(&mut page, second, cell(), "z");
    let r = page.render(&[(inline, 686.0), (spanning, 856.0)]);
    assert_box(&r, inline, [8.0, 686.0, 64.0, 42.0]);
    assert_box(&r, small, [11.0, 689.0, 20.0, 36.0]);
    assert_word(&r, small, [13.0, 704.0]);
    assert_box(&r, big, [33.0, 689.0, 36.0, 36.0]);
    assert_word(&r, big, [35.0, 691.0]);
    let first_baseline = r.laid.first().and_then(|l| l.baselines).map(|b| b.first);
    assert!(
        first_baseline.is_some_and(|b| (b - 30.8).abs() <= 0.5),
        "{first_baseline:?}"
    );
    assert_box(&r, spanning, [8.0, 856.0, 72.0, 72.0]);
    assert_box(&r, x, [11.0, 859.0, 20.0, 66.0]);
    assert_word(&r, x, [13.0, 880.0]);
    assert_box(&r, first, [11.0, 859.0, 66.0, 44.0]);
    assert_box(&r, huge, [33.0, 859.0, 44.0, 44.0]);
    assert_word(&r, huge, [35.0, 861.0]);
    assert_box(&r, z, [33.0, 905.0, 44.0, 20.0]);
}

/// Cells outside any table share an anonymous one, which has no spacing.
#[test]
fn orphan_cells_line_up_in_a_row() {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, &[], block());
    let cell_style = display(Display::TableCell);
    let first = page.element(div, known::SPAN, &[], cell_style.border(1.0));
    let second = page.element(div, known::SPAN, &[], cell_style);
    page.content(Target::Node(first), words("c1"));
    page.content(Target::Node(second), words("c2"));
    let r = page.render_at(
        &[(Target::TableOf(first), Point { x: 8.0, y: 838.0 })],
        784.0,
    );
    assert_box(&r, first, [8.0, 838.0, 34.0, 18.0]);
    assert_word(&r, first, [9.0, 839.0]);
    assert_box(&r, second, [42.0, 838.0, 32.0, 18.0]);
    assert_word(&r, second, [42.0, 839.0]);
}

/// Probed: a cell's percentage height makes its row a percentage row,
/// which takes what the other rows leave; a table's `min-height` grows its
/// rows like a `height`.
#[test]
fn cell_percentages_and_table_min_height() {
    let mut page = Page::new();
    let full = page.element(
        page.body,
        known::TABLE,
        &[],
        table().border(1.0).height(300.0),
    );
    let (tbody, first) = page.group_and_row(full);
    let percent = cell().with(|s| {
        s.height = LengthAuto::Length(LengthPercentage {
            px: 0.0,
            percent: 100.0,
        })
    });
    td(&mut page, first, percent, "a");
    let second = page.element(tbody, known::TR, &[], row());
    td(&mut page, second, cell(), "b");
    let at_least = table()
        .border(1.0)
        .with(|s| s.min_height = LengthAuto::Length(LengthPercentage::px(200.0)));
    let min = page.element(page.body, known::TABLE, &[], at_least);
    let (_, only) = page.group_and_row(min);
    let a = td(&mut page, only, cell(), "a");
    let r = page.render(&[(full, 34.0), (min, 334.0)]);
    assert_box(&r, full, [8.0, 34.0, 26.0, 300.0]);
    assert_box(&r, first, [11.0, 37.0, 20.0, 272.0]);
    assert_box(&r, second, [11.0, 311.0, 20.0, 20.0]);
    assert_box(&r, min, [8.0, 334.0, 26.0, 200.0]);
    assert_box(&r, a, [11.0, 337.0, 20.0, 194.0]);
    assert_word(&r, a, [13.0, 426.0]);
}

/// Probed: after the second layout, a row's baseline follows the content a
/// percentage height moved; content that outgrows its row overflows it.
#[test]
fn the_second_layout_moves_baselines_not_rows() {
    let mut page = Page::new();
    let percent_child = |page: &mut Page, cell: NodeId, percent: f32| {
        let style =
            block().with(|s| s.height = LengthAuto::Length(LengthPercentage { px: 0.0, percent }));
        page.element(cell, known::DIV, &[], style);
    };
    let tall = page.element(
        page.body,
        known::TABLE,
        &[],
        table().border(1.0).height(200.0),
    );
    let (_, tr) = page.group_and_row(tall);
    let baseline = cell().valign(VerticalAlign::Baseline).border(1.0);
    let pushed = page.element(tr, known::TD, &[], baseline);
    percent_child(&mut page, pushed, 50.0);
    let text = |s: &str| match words(s) {
        StandIn::Text(pieces) => pieces,
        _ => Vec::new(),
    };
    page.content(
        Target::Node(pushed),
        StandIn::Below {
            percent: 50.0,
            text: text("a"),
        },
    );
    let beside = page.cell(tr, &[], baseline, words("b"));
    let short = page.element(
        page.body,
        known::TABLE,
        &[],
        table().border(1.0).height(100.0),
    );
    let (_, tr) = page.group_and_row(short);
    let full = page.element(tr, known::TD, &[], cell().border(1.0));
    percent_child(&mut page, full, 100.0);
    page.content(
        Target::Node(full),
        StandIn::Below {
            percent: 100.0,
            text: text("text"),
        },
    );
    let r = page.render(&[(tall, 634.0), (short, 534.0)]);
    assert_box(&r, pushed, [11.0, 637.0, 20.0, 194.0]);
    assert_word(&r, pushed, [13.0, 734.0]);
    assert_word(&r, beside, [35.0, 734.0]);
    assert_box(&r, short, [8.0, 534.0, 74.0, 100.0]);
    assert_box(&r, full, [11.0, 537.0, 68.0, 94.0]);
    assert_word(&r, full, [13.0, 629.0]);
}

/// With block layout's own content (no stand-in): a cell with a `height`
/// still centres what its content needs, not its whole height.
#[test]
fn block_layout_cells_centre_their_content() {
    let mut page = Page::new();
    let t = page.element(page.body, known::TABLE, &[], table());
    let (_, tr) = page.group_and_row(t);
    let square = block().width(16.0).height(16.0);
    let tall = page.element(tr, known::TD, &[], cell().height(60.0));
    let centred = page.element(tall, known::DIV, &[], square);
    let bottom = cell().valign(VerticalAlign::Bottom);
    let short = page.element(tr, known::TD, &[], bottom);
    let low = page.element(short, known::DIV, &[], square);
    let r = page.render(&[(t, 8.0)]);
    assert_box(&r, tall, [10.0, 10.0, 18.0, 62.0]);
    assert_box(&r, centred, [11.0, 33.0, 16.0, 16.0]);
    assert_box(&r, short, [30.0, 10.0, 18.0, 62.0]);
    assert_box(&r, low, [31.0, 55.0, 16.0, 16.0]);
}
