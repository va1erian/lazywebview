//! `border-collapse`: `table-border-collapse` and probed pages.

use super::*;

fn side(
    style: ComputedStyle,
    change: impl FnOnce(&mut Edges<f32>, &mut Edges<LineStyle>),
) -> ComputedStyle {
    style.with(|s| change(&mut s.border_width, &mut s.border_style))
}

#[test]
fn collapsed_borders_split_between_neighbours() {
    let mut page = Page::new();
    let t = page.element(page.body, known::TABLE, &[], table().collapse().border(3.0));
    let (tbody, tr1) = page.group_and_row(t);
    let padded = cell().padding(6.0);
    let a = page.cell(tr1, &[], padded.border(1.0), words("a"));
    let b = page.cell(tr1, &[], padded.border(5.0), words("b"));
    let tr2 = page.element(tbody, known::TR, &[], row());
    let dashed = side(padded, |w, s| {
        w.bottom = 2.0;
        s.bottom = LineStyle::Dashed;
    });
    let c = page.cell(tr2, &[], dashed, words("c"));
    let d = page.cell(tr2, &[], padded, words("d"));
    let separate = table()
        .border(1.0)
        .with(|s| s.inherited.border_spacing = [6.0, 2.0]);
    let second = page.element(page.body, known::TABLE, &[], separate);
    let (second_body, second_tr) = page.group_and_row(second);
    let e = page.cell(second_tr, &[], cell().border(1.0), words("e"));
    let f = page.cell(second_tr, &[], cell().border(1.0), words("f"));
    let r = page.render(&[(t, 8.0), (second, 77.0)]);
    assert_box(&r, t, [8.0, 8.0, 69.0, 69.0]);
    // What each box paints: half of every edge it won (the table's 3 px
    // beats a's 1 px but loses to b's 5 px), 0 where a neighbour won.
    let painted = |node| r.edges.get(&node).map(|e| e.border);
    let sides = |top, right, bottom, left| {
        Some(Edges {
            top,
            right,
            bottom,
            left,
        })
    };
    assert_eq!(painted(t), sides(1.5, 1.5, 1.5, 1.5));
    assert_eq!(painted(a), sides(0.0, 0.0, 0.5, 0.0));
    assert_eq!(painted(b), sides(2.5, 2.5, 2.5, 2.5));
    assert_box(&r, tbody, [9.5, 10.5, 65.0, 65.0]);
    assert_box(&r, tr1, [9.5, 10.5, 65.0, 33.0]);
    assert_box(&r, a, [9.5, 10.5, 32.0, 33.0]);
    assert_word(&r, a, [17.0, 19.5]);
    assert_box(&r, b, [41.5, 10.5, 33.0, 33.0]);
    assert_word(&r, b, [50.0, 19.0]);
    assert_box(&r, tr2, [9.5, 43.5, 65.0, 32.0]);
    assert_box(&r, c, [9.5, 43.5, 32.0, 32.0]);
    assert_word(&r, c, [17.0, 51.0]);
    assert_box(&r, d, [41.5, 43.5, 33.0, 32.0]);
    assert_word(&r, d, [47.5, 52.0]);
    assert_box(&r, second, [8.0, 77.0, 60.0, 26.0]);
    assert_box(&r, second_body, [15.0, 80.0, 46.0, 20.0]);
    assert_box(&r, e, [15.0, 80.0, 20.0, 20.0]);
    assert_box(&r, f, [41.0, 80.0, 20.0, 20.0]);
}

/// Probed: the table's side is half the widest edge of any row.
#[test]
fn the_widest_row_sets_the_table_border() {
    let mut page = Page::new();
    let t = page.element(page.body, known::TABLE, &[], table().collapse());
    let (tbody, tr1) = page.group_and_row(t);
    let a = page.cell(tr1, &[], cell().border(2.0), words("a"));
    let tr2 = page.element(tbody, known::TR, &[], row());
    let b = page.cell(tr2, &[], cell().border(6.0), words("b"));
    let r = page.render(&[(t, 332.0)]);
    assert_box(&r, t, [8.0, 332.0, 30.0, 50.0]);
    assert_box(&r, tbody, [11.0, 333.0, 24.0, 46.0]);
    assert_box(&r, a, [11.0, 333.0, 24.0, 22.0]);
    assert_word(&r, a, [13.0, 335.0]);
    assert_box(&r, tr2, [11.0, 355.0, 24.0, 24.0]);
    assert_word(&r, b, [15.0, 359.0]);
}

/// Probed: `hidden` beats a wider border.
#[test]
fn hidden_suppresses_the_edge() {
    let mut page = Page::new();
    let t = page.element(page.body, known::TABLE, &[], table().collapse());
    let (tbody, tr) = page.group_and_row(t);
    let hidden = side(cell(), |w, s| {
        w.right = 0.0;
        s.right = LineStyle::Hidden;
    });
    let a = page.cell(tr, &[], hidden, words("a"));
    let b = page.cell(tr, &[], cell().border(4.0), words("b"));
    let r = page.render(&[(t, 8.0)]);
    assert_box(&r, t, [8.0, 8.0, 40.0, 26.0]);
    assert_box(&r, tbody, [8.0, 10.0, 38.0, 22.0]);
    assert_box(&r, a, [8.0, 10.0, 18.0, 22.0]);
    assert_word(&r, a, [9.0, 13.0]);
    assert_box(&r, b, [26.0, 10.0, 20.0, 22.0]);
    assert_word(&r, b, [27.0, 13.0]);
}

/// Probed: column groups and rows take part on their outer edges only.
#[test]
fn groups_and_rows_join_in() {
    let mut page = Page::new();
    let t = page.element(page.body, known::TABLE, &[], table().collapse().border(1.0));
    let group_style = display(Display::TableColumnGroup).border(5.0);
    let colgroup = page.element(t, known::COLGROUP, &[], group_style);
    let col1 = page.element(colgroup, known::COL, &[], display(Display::TableColumn));
    let col2 = page.element(colgroup, known::COL, &[], display(Display::TableColumn));
    let tbody = page.element(t, known::TBODY, &[], group());
    let tr1 = page.element(tbody, known::TR, &[], row().border(3.0));
    let a = page.cell(tr1, &[], cell(), words("a"));
    let b = page.cell(tr1, &[], cell(), words("b"));
    let tr2 = page.element(tbody, known::TR, &[], row());
    let c = page.cell(tr2, &[], cell(), words("c"));
    let d = page.cell(tr2, &[], cell(), words("d"));
    let r = page.render(&[(t, 34.0)]);
    assert_box(&r, t, [8.0, 34.0, 46.0, 49.0]);
    assert_box(&r, colgroup, [10.5, 36.5, 41.0, 44.0]);
    assert_box(&r, col1, [10.5, 36.5, 20.5, 44.0]);
    assert_box(&r, col2, [31.0, 36.5, 20.5, 44.0]);
    assert_box(&r, a, [10.5, 36.5, 20.5, 22.0]);
    assert_word(&r, a, [14.0, 40.0]);
    assert_word(&r, b, [32.0, 40.0]);
    assert_box(&r, tr2, [10.5, 58.5, 41.0, 22.0]);
    assert_word(&r, c, [14.0, 61.0]);
    assert_box(&r, d, [31.0, 58.5, 20.5, 22.0]);
}

/// Probed: a spanning cell's edge is the widest of its segments, and a
/// collapsing table has no padding or spacing.
#[test]
fn spans_take_their_widest_segment() {
    let mut page = Page::new();
    let t = page.element(page.body, known::TABLE, &[], table().collapse().border(2.0));
    let (tbody, tr1) = page.group_and_row(t);
    let bare = cell().padding(0.0).border(1.0);
    let wide = page.cell(tr1, &[(known::COLSPAN, "2")], bare, words("wide"));
    let tr2 = page.element(tbody, known::TR, &[], row());
    let a = page.cell(tr2, &[], bare, words("a"));
    let b = page.cell(tr2, &[], side(bare, |w, _| w.left = 7.0), words("b"));
    let padded = table().collapse().border(2.0).padding(10.0).spacing(10.0);
    let second = page.element(page.body, known::TABLE, &[], padded);
    let (second_body, second_tr) = page.group_and_row(second);
    page.cell(second_tr, &[], cell(), words("a"));
    let r = page.render(&[(t, 83.0), (second, 120.0)]);
    assert_box(&r, t, [8.0, 83.0, 68.0, 37.0]);
    assert_box(&r, wide, [9.0, 84.0, 66.0, 17.5]);
    assert_word(&r, wide, [10.0, 85.0]);
    assert_box(&r, a, [9.0, 101.5, 33.0, 17.5]);
    assert_box(&r, b, [42.0, 101.5, 33.0, 17.5]);
    assert_word(&r, b, [45.5, 102.0]);
    assert_box(&r, second, [8.0, 120.0, 22.0, 22.0]);
    assert_box(&r, second_body, [9.0, 121.0, 20.0, 20.0]);
}
