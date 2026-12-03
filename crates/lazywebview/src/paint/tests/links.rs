//! Link rectangles and the reading order.

use super::support::{TestPage, at};
use crate::display_list::{DisplayList, TextPosition};
use crate::dom::known;
use crate::geom::{Edges, Point, Rect};
use crate::layout::fragment::BoxEdges;
use crate::style::{Display, Float, Visibility};

/// Everything the list would copy, from its first character to its last.
fn copied(list: &DisplayList) -> String {
    let last = u32::try_from(list.reading_order().len().saturating_sub(1)).unwrap_or(0);
    let from = TextPosition { run: 0, offset: 0 };
    let to = TextPosition {
        run: last,
        offset: u32::MAX,
    };
    list.selected_text(from, to)
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn a_link_that_wraps_has_one_rectangle_per_line() {
    let mut page = TestPage::new();
    let href = [(known::HREF, "https://example.test/a?b=1&c=2")];
    let anchor = page.element(page.body, known::A, &href);
    let plain = page.style(|_| {});
    let inline = page.display(Display::Inline);
    let go = page.text(plain, "go ");
    let to = page.text(inline, "to the");
    let first_piece = page.boxed(Some(anchor), inline, (96.0, 16.0), &[at(0.0, 0.0, to)]);
    let first = page.line(
        plain,
        150.0,
        false,
        &[at(0.0, 0.0, go), at(48.0, 0.0, first_piece)],
    );
    let end = page.text(inline, "end");
    let second_piece = page.boxed(Some(anchor), inline, (48.0, 16.0), &[at(0.0, 0.0, end)]);
    let second = page.line(plain, 48.0, false, &[at(0.0, 0.0, second_piece)]);
    let root = page.boxed(
        None,
        plain,
        (150.0, 32.0),
        &[at(0.0, 0.0, first), at(0.0, 16.0, second)],
    );
    let list = page.list(root);
    let links: Vec<(Rect, &str)> = list
        .links()
        .iter()
        .map(|l| (l.rect, list.text(&l.href)))
        .collect();
    assert_eq!(
        links,
        [
            (
                rect(48.0, 0.0, 96.0, 16.0),
                "https://example.test/a?b=1&c=2"
            ),
            (
                rect(0.0, 16.0, 48.0, 16.0),
                "https://example.test/a?b=1&c=2"
            ),
        ]
    );
    // Both pieces answer to a click, and the text before the link does not.
    assert_eq!(
        list.link_at(Point { x: 10.0, y: 20.0 }),
        Some("https://example.test/a?b=1&c=2")
    );
    assert_eq!(list.link_at(Point { x: 10.0, y: 5.0 }), None);
}

#[test]
fn an_image_inside_a_link_is_a_link_of_its_own_size() {
    let mut page = TestPage::new();
    let anchor = page.element(page.body, known::A, &[(known::HREF, "u")]);
    let img = page.element(anchor, known::IMG, &[(known::SRC, "pic.png")]);
    let plain = page.style(|_| {});
    let inline = page.display(Display::Inline);
    // The anchor's box is only as tall as its text; the image is taller.
    let picture = page.boxed(Some(img), inline, (40.0, 60.0), &[]);
    let anchor_box = page.boxed(Some(anchor), inline, (40.0, 16.0), &[at(0.0, 0.0, picture)]);
    let line = page.line(plain, 40.0, false, &[at(0.0, 44.0, anchor_box)]);
    let root = page.boxed(None, plain, (40.0, 60.0), &[at(0.0, 0.0, line)]);
    let list = page.list(root);
    let rects: Vec<Rect> = list.links().iter().map(|l| l.rect).collect();
    assert_eq!(
        rects,
        [rect(0.0, 44.0, 40.0, 16.0), rect(0.0, 44.0, 40.0, 60.0)]
    );
}

#[test]
fn a_block_link_covers_its_block_children_and_a_hidden_link_nothing() {
    let mut page = TestPage::new();
    let anchor = page.element(page.body, known::A, &[(known::HREF, "block")]);
    let plain = page.style(|_| {});
    let hidden = page.style(|s| s.inherited.visibility = Visibility::Hidden);
    let inner = page.boxed(None, plain, (50.0, 10.0), &[]);
    let outer = page.boxed(Some(anchor), plain, (100.0, 30.0), &[at(5.0, 5.0, inner)]);
    let gone_anchor = page.element(page.body, known::A, &[(known::HREF, "gone")]);
    let gone = page.boxed(Some(gone_anchor), hidden, (10.0, 10.0), &[]);
    let root = page.boxed(
        None,
        plain,
        (100.0, 50.0),
        &[at(0.0, 0.0, outer), at(0.0, 30.0, gone)],
    );
    let list = page.list(root);
    let rects: Vec<Rect> = list.links().iter().map(|l| l.rect).collect();
    assert_eq!(
        rects,
        [rect(0.0, 0.0, 100.0, 30.0), rect(5.0, 5.0, 50.0, 10.0)]
    );
}

#[test]
fn links_are_in_document_order_so_the_later_one_wins() {
    let mut page = TestPage::new();
    let outer_anchor = page.element(page.body, known::A, &[(known::HREF, "outer")]);
    let plain = page.style(|_| {});
    let float = page.style(|s| s.float = Float::Left);
    let inner_anchor = page.element(page.body, known::A, &[(known::HREF, "inner")]);
    // The float is painted first but comes after the outer block in the
    // document, and sits on top of it.
    let float_box = page.boxed(Some(inner_anchor), float, (20.0, 20.0), &[]);
    let outer = page.boxed(Some(outer_anchor), plain, (100.0, 40.0), &[]);
    let root = page.boxed(
        None,
        plain,
        (100.0, 40.0),
        &[at(0.0, 0.0, outer), at(0.0, 0.0, float_box)],
    );
    let list = page.list(root);
    assert_eq!(list.link_at(Point { x: 5.0, y: 5.0 }), Some("inner"));
    assert_eq!(list.link_at(Point { x: 50.0, y: 30.0 }), Some("outer"));
}

/// A block with one line of text per entry of `lines`; `forced` ends the
/// line with a break.
fn paragraph(
    page: &mut TestPage,
    margin: f32,
    lines: &[(&str, bool)],
) -> crate::layout::fragment::FragmentId {
    let plain = page.style(|_| {});
    let kids: Vec<_> = lines
        .iter()
        .map(|(string, forced)| {
            let text = page.text(plain, string);
            page.line(plain, 100.0, *forced, &[at(0.0, 0.0, text)])
        })
        .collect();
    let children: Vec<_> = kids
        .iter()
        .enumerate()
        .map(|(i, k)| at(0.0, 16.0 * i as f32, *k))
        .collect();
    let margins = Edges {
        top: margin,
        right: 0.0,
        bottom: margin,
        left: 0.0,
    };
    let edges = BoxEdges {
        margin: margins,
        ..BoxEdges::default()
    };
    page.boxed_with(
        None,
        plain,
        (100.0, 16.0 * lines.len() as f32),
        edges,
        &children,
    )
}

fn page_of(blocks: Vec<crate::layout::fragment::FragmentId>, page: &mut TestPage) -> DisplayList {
    let plain = page.style(|_| {});
    let kids: Vec<_> = blocks.iter().map(|b| at(0.0, 0.0, *b)).collect();
    let root = page.boxed(None, plain, (100.0, 100.0), &kids);
    page.list(root)
}

#[test]
fn copied_text_gets_a_space_for_a_soft_wrap_and_a_newline_for_a_break() {
    let mut page = TestPage::new();
    let block = paragraph(
        &mut page,
        0.0,
        &[("alpha", false), ("beta", true), ("gamma", false)],
    );
    let list = page_of(vec![block], &mut page);
    assert_eq!(copied(&list), "alpha beta\ngamma");
}

#[test]
fn copied_text_gets_a_line_between_blocks_and_a_blank_one_between_paragraphs() {
    let mut page = TestPage::new();
    let a = paragraph(&mut page, 0.0, &[("a", false)]);
    let b = paragraph(&mut page, 0.0, &[("b", false)]);
    let list = page_of(vec![a, b], &mut page);
    assert_eq!(copied(&list), "a\nb");
    let mut page = TestPage::new();
    let a = paragraph(&mut page, 16.0, &[("a", false)]);
    let b = paragraph(&mut page, 16.0, &[("b", false)]);
    let list = page_of(vec![a, b], &mut page);
    assert_eq!(copied(&list), "a\n\nb");
}

#[test]
fn copied_text_puts_a_tab_between_cells_and_a_newline_between_rows() {
    let mut page = TestPage::new();
    let plain = page.style(|_| {});
    let row = page.display(Display::TableRow);
    let cell = page.display(Display::TableCell);
    let mut cell_with = |page: &mut TestPage, string: &str| {
        let text = page.text(plain, string);
        let line = page.line(plain, 32.0, false, &[at(0.0, 0.0, text)]);
        page.boxed(None, cell, (32.0, 16.0), &[at(0.0, 0.0, line)])
    };
    let c1 = cell_with(&mut page, "c1");
    let c2 = cell_with(&mut page, "c2");
    let c3 = cell_with(&mut page, "c3");
    let first = page.boxed(
        None,
        row,
        (64.0, 16.0),
        &[at(0.0, 0.0, c1), at(32.0, 0.0, c2)],
    );
    let second = page.boxed(None, row, (64.0, 16.0), &[at(0.0, 0.0, c3)]);
    let table = page.display(Display::Table);
    let table_box = page.boxed(
        None,
        table,
        (64.0, 32.0),
        &[at(0.0, 0.0, first), at(0.0, 16.0, second)],
    );
    let list = page_of(vec![table_box], &mut page);
    assert_eq!(copied(&list), "c1\tc2\nc3");
}

#[test]
fn reading_order_is_document_order_though_a_float_paints_first() {
    let mut page = TestPage::new();
    let plain = page.style(|_| {});
    let float = page.style(|s| s.float = Float::Right);
    let one = paragraph(&mut page, 0.0, &[("one", false)]);
    let in_float = page.text(plain, "float");
    let float_line = page.line(plain, 80.0, false, &[at(0.0, 0.0, in_float)]);
    let float_box = page.boxed(None, float, (80.0, 16.0), &[at(0.0, 0.0, float_line)]);
    let two = paragraph(&mut page, 0.0, &[("two", false)]);
    let list = page_of(vec![one, float_box, two], &mut page);
    let painted: Vec<&str> = list
        .items()
        .iter()
        .filter_map(|item| match item {
            crate::display_list::Item::Text { text, .. } => Some(list.text(text)),
            _ => None,
        })
        .collect();
    assert_eq!(painted, ["float", "one", "two"]);
    assert_eq!(copied(&list), "one\nfloat\ntwo");
}
