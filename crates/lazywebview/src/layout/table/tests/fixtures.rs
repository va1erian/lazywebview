//! The structures of the `table-*` micro-fixtures, against their Chrome
//! references (`corpus/micro/ref/table-*.{800,480}.fixed.json`).

use super::*;
use crate::layout::table::stand_in::StandIn;
use crate::style::computed::LengthAuto;

struct AutoWidths {
    page: Page,
    tables: [NodeId; 3],
    groups: [NodeId; 3],
    cells: Vec<NodeId>,
}

/// `table-auto-widths`.
fn auto_widths() -> AutoWidths {
    let mut page = Page::new();
    let body = page.body;
    let mut cells = Vec::new();
    // <table border=1 cellspacing=0 cellpadding=4>
    let first = page.element(body, known::TABLE, &[], table().border(1.0).spacing(0.0));
    let (g1, tr) = page.group_and_row(first);
    let padded = cell().border(1.0).padding(4.0);
    for text in [
        "short",
        "a much longer cell with several words in it",
        "mid length",
    ] {
        cells.push(page.cell(tr, &[], padded, words(text)));
    }
    // <table border=1 width=300>
    let second = page.element(body, known::TABLE, &[], table().border(1.0).width(300.0));
    let (g2, tr) = page.group_and_row(second);
    for text in ["short", "a much longer cell with several words in it"] {
        cells.push(page.cell(tr, &[], cell().border(1.0), words(text)));
    }
    // <table border=1 width=100%>: a, width=100, width=30%
    let third = page.element(
        body,
        known::TABLE,
        &[],
        table().border(1.0).width_percent(100.0),
    );
    let (g3, tr) = page.group_and_row(third);
    cells.push(page.cell(tr, &[], cell().border(1.0), words("a")));
    cells.push(page.cell(tr, &[], cell().border(1.0).width(100.0), words("b")));
    cells.push(page.cell(tr, &[], cell().border(1.0).width_percent(30.0), words("c")));
    AutoWidths {
        page,
        tables: [first, second, third],
        groups: [g1, g2, g3],
        cells,
    }
}

#[test]
fn auto_widths_at_800() {
    let t = auto_widths();
    let r = t.page.render(&[
        (t.tables[0], 8.0),
        (t.tables[1], 52.0),
        (t.tables[2], 126.0),
    ]);
    assert_box(&r, t.tables[0], [8.0, 8.0, 784.0, 44.0]);
    assert_box(&r, t.groups[0], [9.0, 9.0, 782.0, 42.0]);
    assert_box(&r, t.cells[0], [9.0, 9.0, 90.0, 42.0]);
    assert_box(&r, t.cells[1], [99.0, 9.0, 539.59, 42.0]);
    assert_box(&r, t.cells[2], [638.59, 9.0, 152.41, 42.0]);
    assert_word(&r, t.cells[0], [14.0, 22.0]);
    assert_word(&r, t.cells[1], [104.0, 14.0]);
    assert_word(&r, t.cells[2], [643.59, 14.0]);
    assert_box(&r, t.tables[1], [8.0, 52.0, 300.0, 74.0]);
    assert_box(&r, t.groups[1], [11.0, 55.0, 294.0, 68.0]);
    assert_box(&r, t.cells[3], [11.0, 55.0, 84.0, 68.0]);
    assert_box(&r, t.cells[4], [97.0, 55.0, 208.0, 68.0]);
    assert_word(&r, t.cells[3], [13.0, 81.0]);
    assert_box(&r, t.tables[2], [8.0, 126.0, 784.0, 26.0]);
    assert_box(&r, t.groups[2], [11.0, 129.0, 778.0, 20.0]);
    assert_box(&r, t.cells[5], [11.0, 129.0, 437.81, 20.0]);
    assert_box(&r, t.cells[6], [450.81, 129.0, 104.0, 20.0]);
    assert_box(&r, t.cells[7], [556.81, 129.0, 232.19, 20.0]);
}

#[test]
fn auto_widths_at_480() {
    let t = auto_widths();
    let r = t.page.render_in(
        &[
            (t.tables[0], 8.0),
            (t.tables[1], 84.0),
            (t.tables[2], 158.0),
        ],
        464.0,
    );
    assert_box(&r, t.tables[0], [8.0, 8.0, 464.0, 76.0]);
    assert_box(&r, t.cells[0], [9.0, 9.0, 90.0, 74.0]);
    assert_box(&r, t.cells[1], [99.0, 9.0, 251.59, 74.0]);
    assert_box(&r, t.cells[2], [350.59, 9.0, 120.41, 74.0]);
    assert_box(&r, t.tables[1], [8.0, 84.0, 300.0, 74.0]);
    assert_box(&r, t.cells[4], [97.0, 87.0, 208.0, 68.0]);
    assert_box(&r, t.cells[5], [11.0, 161.0, 213.81, 20.0]);
    assert_box(&r, t.cells[6], [226.81, 161.0, 104.0, 20.0]);
    assert_box(&r, t.cells[7], [332.81, 161.0, 136.19, 20.0]);
}

#[test]
fn percent_columns_hold_even_when_empty() {
    let mut page = Page::new();
    let style = table().width(600.0).spacing(0.0);
    let t = page.element(page.body, known::TABLE, &[], style);
    let (tbody, tr1) = page.group_and_row(t);
    let half = cell().padding(0.0).width_percent(50.0);
    let empty = page.cell(tr1, &[], half, words(""));
    let text = page.cell(tr1, &[], half, words("text"));
    let tr2 = page.element(tbody, known::TR, &[], row());
    let image = StandIn::Fixed {
        min: 1.0,
        max: 1.0,
        height: 16.0,
        baseline: Some(12.8),
    };
    let img = page.cell(tr2, &[], half, image);
    let two = page.cell(tr2, &[], half, words("row two"));
    for width in [784.0, 464.0] {
        let r = page.render_in(&[(t, 8.0)], width);
        assert_box(&r, t, [8.0, 8.0, 600.0, 32.0]);
        assert_box(&r, tr1, [8.0, 8.0, 600.0, 16.0]);
        assert_box(&r, empty, [8.0, 8.0, 300.0, 16.0]);
        assert_box(&r, text, [308.0, 8.0, 300.0, 16.0]);
        assert_box(&r, tr2, [8.0, 24.0, 600.0, 16.0]);
        assert_box(&r, img, [8.0, 24.0, 300.0, 16.0]);
        assert_box(&r, two, [308.0, 24.0, 300.0, 16.0]);
    }
}

#[test]
fn min_content_wins_over_a_narrower_width() {
    let mut page = Page::new();
    let centred = table().width(600.0).spacing(0.0).with(|s| {
        s.margin.left = LengthAuto::Auto;
        s.margin.right = LengthAuto::Auto;
    });
    let outer = page.element(page.body, known::TABLE, &[], centred);
    let (tbody, tr) = page.group_and_row(outer);
    let (td, inner) = page.nesting_cell(tr, cell().padding(0.0), table().width(640.0).spacing(0.0));
    let (_, inner_tr) = page.group_and_row(inner);
    let text = words("a 640 wide table inside a 600 wide one");
    let inner_td = page.cell(inner_tr, &[], cell().padding(0.0), text);
    let r = page.render(&[(outer, 8.0)]);
    assert_box(&r, outer, [80.0, 8.0, 640.0, 16.0]);
    let margin = r.edges.get(&outer).map(|e| (e.margin.left, e.margin.right));
    assert_eq!(margin, Some((72.0, 72.0)));
    assert_box(&r, tbody, [80.0, 8.0, 640.0, 16.0]);
    assert_box(&r, td, [80.0, 8.0, 640.0, 16.0]);
    assert_box(&r, inner, [80.0, 8.0, 640.0, 16.0]);
    assert_box(&r, inner_td, [80.0, 8.0, 640.0, 16.0]);
    assert_word(&r, inner_td, [80.0, 8.0]);

    let narrow = page.render_in(&[(outer, 8.0)], 464.0);
    assert_box(&narrow, outer, [8.0, 8.0, 640.0, 16.0]);
    let margin = narrow
        .edges
        .get(&outer)
        .map(|e| (e.margin.left, e.margin.right));
    assert_eq!(margin, Some((0.0, -176.0)));
}

#[test]
fn spans_and_vertical_alignment() {
    let mut page = Page::new();
    let t = page.element(
        page.body,
        known::TABLE,
        &[],
        table().border(1.0).width(400.0),
    );
    let (tbody, tr1) = page.group_and_row(t);
    let padded = cell().border(1.0).padding(5.0);
    let rowspan = page.cell(tr1, &[(known::ROWSPAN, "2")], padded, words("rowspan"));
    let colspan = page.cell(tr1, &[(known::COLSPAN, "2")], padded, words("colspan"));
    let tr2 = page.element(tbody, known::TR, &[], row());
    let top_style = padded.valign(VerticalAlign::Top).height(80.0);
    let top = page.cell(tr2, &[], top_style, words("top"));
    let bottom_style = padded.valign(VerticalAlign::Bottom);
    let bottom = page.cell(tr2, &[], bottom_style, words("bottom"));
    let tr3 = page.element(tbody, known::TR, &[], row());
    let mixed = sized_words(&[("all", 16.0), ("three", 30.0)]);
    let baseline_style = padded.valign(VerticalAlign::Baseline);
    let all = page.cell(tr3, &[(known::COLSPAN, "3")], baseline_style, mixed);
    for width in [784.0, 464.0] {
        let r = page.render_in(&[(t, 8.0)], width);
        assert_box(&r, t, [8.0, 8.0, 400.0, 172.0]);
        assert_box(&r, tbody, [11.0, 11.0, 394.0, 166.0]);
        assert_box(&r, tr1, [11.0, 11.0, 394.0, 28.0]);
        assert_box(&r, rowspan, [11.0, 11.0, 165.61, 122.0]);
        assert_word(&r, rowspan, [17.0, 64.0]);
        assert_box(&r, colspan, [178.61, 11.0, 226.39, 28.0]);
        assert_box(&r, tr2, [11.0, 41.0, 394.0, 92.0]);
        assert_box(&r, top, [178.61, 41.0, 80.13, 92.0]);
        assert_word(&r, top, [184.61, 47.0]);
        assert_box(&r, bottom, [260.73, 41.0, 144.27, 92.0]);
        assert_word(&r, bottom, [266.73, 111.0]);
        assert_box(&r, tr3, [11.0, 135.0, 394.0, 42.0]);
        assert_box(&r, all, [11.0, 135.0, 394.0, 42.0]);
        assert_word(&r, all, [17.0, 152.0]);
    }
}

#[test]
fn table_height_goes_to_the_row_without_one() {
    let mut page = Page::new();
    let style = table().border(1.0).spacing(0.0).width(300.0).height(200.0);
    let t = page.element(page.body, known::TABLE, &[], style);
    let (tbody, tr1) = page.group_and_row(t);
    let fifty = page.cell(tr1, &[], cell().border(1.0).height(50.0), words("fifty"));
    let tr2 = page.element(tbody, known::TR, &[], row());
    let rest = page.cell(tr2, &[], cell().border(1.0), words("rest"));
    let tr3 = page.element(tbody, known::TR, &[], row());
    let tiny = cell().border(1.0).height(30.0).font_size(1.0);
    let thirty = page.cell(tr3, &[], tiny, sized_words(&[("x", 1.0)]));
    let second = page.element(
        page.body,
        known::TABLE,
        &[],
        table().border(1.0).width(300.0),
    );
    let tall_tbody = page.element(second, known::TBODY, &[], group());
    let tall = page.element(tall_tbody, known::TR, &[], row().height(60.0));
    let in_tall = page.cell(tall, &[], cell().border(1.0), words("row height"));
    let r = page.render(&[(t, 8.0), (second, 208.0)]);
    assert_box(&r, t, [8.0, 8.0, 300.0, 200.0]);
    assert_box(&r, tbody, [9.0, 9.0, 298.0, 198.0]);
    assert_box(&r, fifty, [9.0, 9.0, 298.0, 54.0]);
    assert_word(&r, fifty, [11.0, 28.0]);
    assert_box(&r, tr2, [9.0, 63.0, 298.0, 110.0]);
    assert_box(&r, rest, [9.0, 63.0, 298.0, 110.0]);
    assert_word(&r, rest, [11.0, 110.0]);
    assert_box(&r, thirty, [9.0, 173.0, 298.0, 34.0]);
    assert_word(&r, thirty, [11.0, 189.5]);
    assert_box(&r, second, [8.0, 208.0, 300.0, 66.0]);
    assert_box(&r, tall, [11.0, 211.0, 294.0, 60.0]);
    assert_box(&r, in_tall, [11.0, 211.0, 294.0, 60.0]);
    assert_word(&r, in_tall, [13.0, 233.0]);
}

#[test]
fn block_cells_stack_in_an_anonymous_cell() {
    let mut page = Page::new();
    let t = page.element(
        page.body,
        known::TABLE,
        &[],
        table().width(400.0).spacing(0.0),
    );
    let (tbody, tr1) = page.group_and_row(t);
    let stacked = block().width_percent(100.0);
    let one = page.element(tr1, known::TD, &[], stacked);
    page.text(tr1, " ");
    page.element(tr1, known::TD, &[], stacked);
    page.element(tr1, known::TD, &[], stacked);
    let tr2 = page.element(tbody, known::TR, &[], row());
    let alone = page.element(tr2, known::TD, &[], stacked);
    let fixed = |min, max, height| StandIn::Fixed {
        min,
        max,
        height,
        baseline: Some(12.8),
    };
    page.content(Target::ParentOf(one), fixed(112.0, 208.0, 48.0));
    page.content(Target::ParentOf(alone), fixed(96.0, 160.0, 16.0));
    let side = page.element(
        page.body,
        known::TABLE,
        &[],
        table().width(400.0).spacing(0.0),
    );
    let (_, side_tr) = page.group_and_row(side);
    let inline_block = display(Display::InlineBlock).width(100.0);
    let first = page.element(side_tr, known::TD, &[], inline_block);
    page.element(side_tr, known::TD, &[], inline_block);
    page.content(Target::ParentOf(first), fixed(100.0, 200.0, 32.0));
    let r = page.render(&[(t, 8.0), (side, 72.0)]);
    assert_box(&r, t, [8.0, 8.0, 400.0, 64.0]);
    assert_box(&r, tr1, [8.0, 8.0, 400.0, 48.0]);
    assert_box(&r, tr2, [8.0, 56.0, 400.0, 16.0]);
    let anonymous: Vec<[f32; 4]> = r
        .anonymous
        .iter()
        .map(|a| [a.x, a.y, a.width, a.height])
        .collect();
    assert_eq!(
        anonymous,
        [
            [8.0, 8.0, 400.0, 48.0],
            [8.0, 56.0, 400.0, 16.0],
            [8.0, 72.0, 400.0, 32.0]
        ]
    );
    assert_box(&r, side, [8.0, 72.0, 400.0, 32.0]);
    assert_box(&r, side_tr, [8.0, 72.0, 400.0, 32.0]);
}
