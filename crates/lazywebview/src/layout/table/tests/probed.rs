//! Column and table widths measured in Chrome on scratch pages: the
//! `border=1` tables of the HTML presentational hints, the fixed font of
//! the harness.

use super::*;
use crate::style::computed::MaxSize;

/// `<table border=1>`.
fn bordered() -> ComputedStyle {
    table().border(1.0)
}

/// A `<td>` of a `border=1` table holding `text`.
fn td(page: &mut Page, tr: NodeId, attributes: &[(LocalName, &str)], text: &str) -> NodeId {
    page.cell(tr, attributes, cell().border(1.0), words(text))
}

#[test]
fn a_lone_spanning_cell_makes_one_column() {
    let mut page = Page::new();
    let t = page.element(page.body, known::TABLE, &[], bordered());
    let (_, tr) = page.group_and_row(t);
    let x = td(&mut page, tr, &[(known::COLSPAN, "3")], "x");
    let r = page.render(&[(t, 8.0)]);
    assert_box(&r, t, [8.0, 8.0, 26.0, 26.0]);
    assert_box(&r, x, [11.0, 11.0, 20.0, 20.0]);
}

#[test]
fn a_wide_spanning_cell_widens_its_columns_by_their_max() {
    let mut page = Page::new();
    let t = page.element(page.body, known::TABLE, &[], bordered());
    let (tbody, tr) = page.group_and_row(t);
    let wide = td(&mut page, tr, &[(known::COLSPAN, "3")], "xxxxxxxxxxxxxxxx");
    let tr = page.element(tbody, known::TR, &[], row());
    let a = td(&mut page, tr, &[], "a");
    let b = td(&mut page, tr, &[], "bbb");
    let c = td(&mut page, tr, &[], "c c");
    let r = page.render(&[(t, 34.0)]);
    assert_box(&r, t, [8.0, 34.0, 266.0, 48.0]);
    assert_box(&r, wide, [11.0, 37.0, 260.0, 20.0]);
    assert_box(&r, a, [11.0, 59.0, 41.28, 20.0]);
    assert_box(&r, b, [54.28, 59.0, 107.34, 20.0]);
    assert_box(&r, c, [163.63, 59.0, 107.38, 20.0]);
    assert_word(&r, c, [165.63, 61.0]);
}

/// Percentages past 100% are cut; fixed widths alone share the surplus by
/// their widths.
#[test]
fn percentages_cap_at_100_and_fixed_columns_share() {
    let mut page = Page::new();
    let wide = bordered().width(400.0).spacing(0.0);
    let over = page.element(page.body, known::TABLE, &[], wide);
    let (_, tr) = page.group_and_row(over);
    let style = cell().border(1.0);
    let a = page.cell(tr, &[], style.width_percent(70.0), words("a"));
    let b = page.cell(tr, &[], style.width_percent(60.0), words("b"));
    let c = td(&mut page, tr, &[], "c");
    let fixed = page.element(page.body, known::TABLE, &[], wide);
    let (_, tr) = page.group_and_row(fixed);
    let d = page.cell(tr, &[], style.width(50.0), words("a"));
    let e = page.cell(tr, &[], style.width(100.0), words("b"));
    let r = page.render(&[(over, 82.0), (fixed, 104.0)]);
    assert_box(&r, over, [8.0, 82.0, 400.0, 22.0]);
    assert_box(&r, a, [9.0, 83.0, 264.16, 20.0]);
    assert_box(&r, b, [273.16, 83.0, 113.84, 20.0]);
    assert_box(&r, c, [387.0, 83.0, 20.0, 20.0]);
    assert_box(&r, d, [9.0, 105.0, 136.02, 20.0]);
    assert_box(&r, e, [145.02, 105.0, 261.98, 20.0]);
}

/// The caption is as wide as the table and inside its box; its long word
/// would widen the grid.
#[test]
fn captions_sit_above_the_grid() {
    let mut page = Page::new();
    let t = page.element(page.body, known::TABLE, &[], bordered());
    let caption = page.element(t, known::CAPTION, &[], display(Display::TableCaption));
    page.content(Target::Node(caption), words("cap tion"));
    let (tbody, tr) = page.group_and_row(t);
    td(&mut page, tr, &[], "x");
    let r = page.render(&[(t, 274.0)]);
    assert_box(&r, t, [8.0, 274.0, 64.0, 58.0]);
    assert_box(&r, caption, [8.0, 274.0, 64.0, 32.0]);
    assert_box(&r, tbody, [11.0, 309.0, 58.0, 20.0]);
}

/// An auto table with a percentage column grows so the percentage holds.
#[test]
fn a_percentage_column_widens_an_auto_table() {
    let mut page = Page::new();
    let t = page.element(page.body, known::TABLE, &[], bordered());
    let (_, tr) = page.group_and_row(t);
    let style = cell().border(1.0);
    let a = page.cell(tr, &[], style.width_percent(50.0), words("a"));
    let b = td(&mut page, tr, &[], "bb");
    let r = page.render(&[(t, 382.0)]);
    assert_box(&r, t, [8.0, 382.0, 80.0, 26.0]);
    assert_box(&r, a, [11.0, 385.0, 36.0, 20.0]);
    assert_box(&r, b, [49.0, 385.0, 36.0, 20.0]);
}

/// A table's `width` is a minimum, never narrower than its content.
#[test]
fn a_narrow_width_loses_to_the_content() {
    let mut page = Page::new();
    let t = page.element(page.body, known::TABLE, &[], bordered().width(10.0));
    let (_, tr) = page.group_and_row(t);
    let cell = td(&mut page, tr, &[], "abcdef");
    let r = page.render(&[(t, 440.0)]);
    assert_box(&r, t, [8.0, 440.0, 106.0, 26.0]);
    assert_box(&r, cell, [11.0, 443.0, 100.0, 20.0]);
}

/// A spanning cell's width (fixed, then percent) spread over the columns
/// it spans; the columns themselves stay auto.
#[test]
fn spanning_widths_spread_over_their_columns() {
    let mut page = Page::new();
    let fixed = page.element(page.body, known::TABLE, &[], bordered().width(500.0));
    let (tbody, tr) = page.group_and_row(fixed);
    let span = [(known::COLSPAN, "2")];
    let style = cell().border(1.0);
    let a = page.cell(tr, &span, style.width(300.0), words("a"));
    let b = td(&mut page, tr, &[], "b");
    let tr = page.element(tbody, known::TR, &[], row());
    let fixed_row = [
        ("c", 11.0, 229.78),
        ("d", 242.78, 229.78),
        ("e", 474.56, 30.44),
    ]
    .map(|(text, x, width)| (td(&mut page, tr, &[], text), x, width));
    let percent = page.element(page.body, known::TABLE, &[], bordered().width(500.0));
    let (tbody, tr) = page.group_and_row(percent);
    let half = page.cell(tr, &span, style.width_percent(50.0), words("a"));
    let rest = td(&mut page, tr, &[], "b");
    let tr = page.element(tbody, known::TR, &[], row());
    let percent_row = [("c", 11.0, 87.5), ("dd", 100.5, 157.5), ("e", 260.0, 245.0)]
        .map(|(text, x, width)| (td(&mut page, tr, &[], text), x, width));
    let r = page.render(&[(fixed, 466.0), (percent, 514.0)]);
    assert_box(&r, a, [11.0, 469.0, 461.56, 20.0]);
    assert_box(&r, b, [474.56, 469.0, 30.44, 20.0]);
    for (cell, x, width) in fixed_row {
        assert_box(&r, cell, [x, 491.0, width, 20.0]);
    }
    assert_box(&r, half, [11.0, 517.0, 247.0, 20.0]);
    assert_box(&r, rest, [260.0, 517.0, 245.0, 20.0]);
    for (cell, x, width) in percent_row {
        assert_box(&r, cell, [x, 539.0, width, 20.0]);
    }
}

/// `min-width` widens; `max-width` never squeezes below min-content; an
/// over-wide centred table keeps its left edge and overflows to the right.
#[test]
fn min_and_max_width_and_overflowing_centred_tables() {
    let mut page = Page::new();
    let at_least =
        bordered().with(|s| s.min_width = LengthAuto::Length(LengthPercentage::px(300.0)));
    let min = page.element(page.body, known::TABLE, &[], at_least);
    let (_, tr) = page.group_and_row(min);
    let a = td(&mut page, tr, &[], "a");
    let at_most = bordered().with(|s| s.max_width = MaxSize::Length(LengthPercentage::px(100.0)));
    let max = page.element(page.body, known::TABLE, &[], at_most);
    let (_, tr) = page.group_and_row(max);
    let long = td(&mut page, tr, &[], "aaaaaaaaaa aaaaaa");
    let centred = bordered().width(900.0).with(|s| {
        s.margin.left = LengthAuto::Auto;
        s.margin.right = LengthAuto::Auto;
    });
    let wide = page.element(page.body, known::TABLE, &[], centred);
    let (_, tr) = page.group_and_row(wide);
    td(&mut page, tr, &[], "a");
    let right_fixed =
        centred.with(|s| s.margin.right = LengthAuto::Length(LengthPercentage::px(10.0)));
    let pushed = page.element(page.body, known::TABLE, &[], right_fixed);
    let (_, tr) = page.group_and_row(pushed);
    td(&mut page, tr, &[], "a");
    let r = page.render(&[(min, 744.0), (max, 770.0), (wide, 812.0), (pushed, 838.0)]);
    assert_box(&r, min, [8.0, 744.0, 300.0, 26.0]);
    assert_box(&r, a, [11.0, 747.0, 294.0, 20.0]);
    assert_box(&r, max, [8.0, 770.0, 170.0, 42.0]);
    assert_box(&r, long, [11.0, 773.0, 164.0, 36.0]);
    assert_box(&r, wide, [8.0, 812.0, 900.0, 26.0]);
    let margin = r.edges.get(&wide).map(|e| (e.margin.left, e.margin.right));
    assert_eq!(margin, Some((0.0, -116.0)));
    let margin = r
        .edges
        .get(&pushed)
        .map(|e| (e.margin.left, e.margin.right));
    assert_eq!(margin, Some((0.0, 10.0)));
}

/// Probed: a fixed left margin and an auto right one on an over-wide table
/// report the over-constrained right margin.
#[test]
fn an_overflowing_table_reports_its_right_margin() {
    let mut page = Page::new();
    let style = bordered().width(900.0).with(|s| {
        s.margin.left = LengthAuto::Length(LengthPercentage::px(10.0));
        s.margin.right = LengthAuto::Auto;
    });
    let t = page.element(page.body, known::TABLE, &[], style);
    let (_, tr) = page.group_and_row(t);
    td(&mut page, tr, &[], "a");
    let r = page.render(&[(t, 8.0)]);
    assert_box(&r, t, [18.0, 8.0, 900.0, 26.0]);
    let margin = r.edges.get(&t).map(|e| (e.margin.left, e.margin.right));
    assert_eq!(margin, Some((10.0, -126.0)));
}

/// Probed: `max-width` alone caps a cell's max-content but leaves its
/// column auto, sharing the table's extra width.
#[test]
fn max_width_leaves_a_column_auto() {
    let mut page = Page::new();
    let mut tables = Vec::new();
    for (max, text) in [(100.0, "aaa bbb"), (200.0, "aaa bbb ccc ddd eee")] {
        let t = page.element(page.body, known::TABLE, &[], bordered().width(400.0));
        let (_, tr) = page.group_and_row(t);
        let capped = cell()
            .border(1.0)
            .with(|s| s.max_width = MaxSize::Length(LengthPercentage::px(max)));
        let first = page.cell(tr, &[], capped, words(text));
        let second = td(&mut page, tr, &[], "c");
        tables.push((t, first, second));
    }
    let r = page.render(&[(tables[0].0, 8.0), (tables[1].0, 34.0)]);
    assert_box(&r, tables[0].1, [11.0, 11.0, 328.77, 20.0]);
    assert_box(&r, tables[0].2, [341.77, 11.0, 63.23, 20.0]);
    assert_box(&r, tables[1].1, [11.0, 37.0, 357.0, 20.0]);
    assert_box(&r, tables[1].2, [370.0, 37.0, 35.0, 20.0]);
}

/// Probed: a table's height leaves its captions out; a caption's margins
/// and `width` widen the table.
#[test]
fn captions_with_heights_margins_and_widths() {
    let mut page = Page::new();
    let caption_style = display(Display::TableCaption);
    let mut tables = Vec::new();
    let styles = [
        (bordered().height(200.0), caption_style, "cap"),
        (
            bordered(),
            caption_style.with(|s| {
                s.margin.left = LengthAuto::Length(LengthPercentage::px(30.0));
                s.margin.right = LengthAuto::Length(LengthPercentage::px(30.0));
            }),
            "supercal",
        ),
        (bordered(), caption_style.width(400.0), "c"),
    ];
    for (table_style, caption_style, text) in styles {
        let t = page.element(page.body, known::TABLE, &[], table_style);
        let caption = page.element(t, known::CAPTION, &[], caption_style);
        page.content(Target::Node(caption), words(text));
        let (tbody, tr) = page.group_and_row(t);
        td(&mut page, tr, &[], "a");
        tables.push((t, tbody));
    }
    let r = page.render(&[
        (tables[0].0, 8.0),
        (tables[1].0, 224.0),
        (tables[2].0, 266.0),
    ]);
    assert_box(&r, tables[0].0, [8.0, 8.0, 48.0, 216.0]);
    assert_box(&r, tables[0].1, [11.0, 27.0, 42.0, 194.0]);
    assert_box(&r, tables[1].0, [8.0, 224.0, 188.0, 42.0]);
    assert_box(&r, tables[1].1, [11.0, 243.0, 182.0, 20.0]);
    assert_box(&r, tables[2].0, [8.0, 266.0, 400.0, 42.0]);
    assert_box(&r, tables[2].1, [11.0, 285.0, 394.0, 20.0]);
}

/// Probed: a colspan overlapping a longer rowspan from above leaves the
/// rowspan's slots busy.
#[test]
fn an_overlapping_colspan_keeps_the_rowspan_slots() {
    let mut page = Page::new();
    let t = page.element(page.body, known::TABLE, &[], bordered());
    let (tbody, tr) = page.group_and_row(t);
    td(&mut page, tr, &[], "a");
    let tall = td(&mut page, tr, &[(known::ROWSPAN, "3")], "B");
    let tr = page.element(tbody, known::TR, &[], row());
    let wide = td(&mut page, tr, &[(known::COLSPAN, "2")], "c");
    let tr = page.element(tbody, known::TR, &[], row());
    td(&mut page, tr, &[], "d");
    let e = td(&mut page, tr, &[], "e");
    let r = page.render(&[(t, 308.0)]);
    assert_box(&r, t, [8.0, 308.0, 70.0, 70.0]);
    assert_box(&r, tall, [33.0, 311.0, 20.0, 64.0]);
    assert_box(&r, wide, [11.0, 333.0, 42.0, 20.0]);
    assert_box(&r, e, [55.0, 355.0, 20.0, 20.0]);
}

/// Probed (`table-cell-max-width`): `max-width` caps a cell's min-content
/// as well as its max-content, so its text overflows the column; a
/// `min-width` above it wins.
#[test]
fn cell_max_width_caps_min_content_and_min_width_wins() {
    let mut page = Page::new();
    let px = |s: &mut ComputedStyle, min: Option<f32>, max: f32| {
        s.max_width = MaxSize::Length(LengthPercentage::px(max));
        if let Some(min) = min {
            s.min_width = LengthAuto::Length(LengthPercentage::px(min));
        }
    };
    let mut cells = Vec::new();
    for (min, max) in [(None, 100.0), (Some(120.0), 80.0)] {
        let t = page.element(page.body, known::TABLE, &[], bordered());
        let (_, tr) = page.group_and_row(t);
        let style = cell().border(1.0).with(|s| px(s, min, max));
        cells.push((t, page.cell(tr, &[], style, words("aaaaaaaaaa bbb"))));
    }
    let r = page.render(&[(cells[0].0, 8.0), (cells[1].0, 50.0)]);
    assert_box(&r, cells[0].1, [11.0, 11.0, 104.0, 36.0]);
    assert_box(&r, cells[1].1, [11.0, 53.0, 124.0, 36.0]);
}

/// Probed (`table-max-height`): `max-height` holds a table's `height` down
/// but the rows never shrink for it, and alone it does nothing.
#[test]
fn table_max_height_only_caps_its_height() {
    let mut page = Page::new();
    let max = |s: &mut ComputedStyle| s.max_height = MaxSize::Length(LengthPercentage::px(100.0));
    let mut tables = Vec::new();
    for (style, rows) in [
        (bordered().height(200.0).with(max), 1),
        (
            bordered().with(|s| s.max_height = MaxSize::Length(LengthPercentage::px(20.0))),
            3,
        ),
        (bordered().height(50.0).with(max), 2),
    ] {
        let t = page.element(page.body, known::TABLE, &[], style);
        let (tbody, tr) = page.group_and_row(t);
        td(&mut page, tr, &[], "a");
        for _ in 1..rows {
            let tr = page.element(tbody, known::TR, &[], row());
            td(&mut page, tr, &[], "a");
        }
        tables.push(t);
    }
    let r = page.render(&[(tables[0], 8.0), (tables[1], 108.0), (tables[2], 178.0)]);
    assert_box(&r, tables[0], [8.0, 8.0, 26.0, 100.0]);
    assert_box(&r, tables[1], [8.0, 108.0, 26.0, 70.0]);
    assert_box(&r, tables[2], [8.0, 178.0, 26.0, 50.0]);
}
