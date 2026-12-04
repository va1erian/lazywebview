//! `Range.getClientRects` for `pre-wrap` text and for spaces of no width,
//! rendered end to end. Each expectation is what Chrome reports for the
//! same page (fixture `inline-text-rects`, and the last test's own page);
//! a character is 16 px wide and a line fits ten.

use super::super::{Node, build_for_test};

fn text_rects(style: &str, content: &str) -> Vec<[f32; 4]> {
    let html =
        format!("<body style=\"margin:0\"><div style=\"width:160px;{style}\">{content}</div>");
    let dump = build_for_test(&html);
    let mut found = Vec::new();
    collect(dump.root.as_ref(), &mut found);
    found
}

fn collect(node: Option<&Node>, found: &mut Vec<[f32; 4]>) {
    match node {
        Some(Node::Element { kids, .. }) => kids.iter().for_each(|kid| collect(Some(kid), found)),
        Some(Node::Text { lines, .. }) => {
            found.extend(lines);
        }
        _ => {}
    }
}

fn xw(rects: &[[f32; 4]]) -> Vec<(f32, f32, f32)> {
    rects.iter().map(|r| (r[0], r[1], r[2])).collect()
}

#[test]
fn spaces_hanging_off_a_wrapped_line_are_their_own_rect() {
    let rects = text_rects("white-space:pre-wrap", "ab cd ef gh ij kl");
    assert_eq!(
        xw(&rects),
        [(0.0, 0.0, 128.0), (128.0, 0.0, 16.0), (0.0, 16.0, 128.0)]
    );
}

#[test]
fn leading_spaces_of_a_line_are_their_own_rect() {
    let rects = text_rects("white-space:pre-wrap", "  lead");
    assert_eq!(xw(&rects), [(0.0, 0.0, 32.0), (32.0, 0.0, 64.0)]);
}

#[test]
fn spaces_that_fit_at_the_end_of_the_paragraph_stay_with_the_word() {
    let rects = text_rects("white-space:pre-wrap", "ab   ");
    assert_eq!(xw(&rects), [(0.0, 0.0, 80.0)]);
}

#[test]
fn spaces_overhanging_the_end_of_the_paragraph_are_their_own_rect() {
    let rects = text_rects("white-space:pre-wrap", "ab cd ef gh   ");
    assert_eq!(
        xw(&rects),
        [(0.0, 0.0, 128.0), (128.0, 0.0, 16.0), (0.0, 16.0, 80.0)]
    );
    let rects = text_rects("white-space:pre-wrap", "abcd efgh   ");
    assert_eq!(xw(&rects), [(0.0, 0.0, 144.0), (144.0, 0.0, 48.0)]);
}

#[test]
fn spaces_before_a_preserved_newline_stay_with_the_word() {
    let rects = text_rects("white-space:pre-wrap", "x y  \nz");
    assert_eq!(
        xw(&rects),
        [(0.0, 0.0, 80.0), (80.0, 0.0, 0.0), (0.0, 16.0, 16.0)]
    );
}

#[test]
fn other_white_space_modes_keep_one_rect_per_fragment() {
    let rects = text_rects("white-space:break-spaces", "ab cd ef gh ij kl");
    assert_eq!(xw(&rects), [(0.0, 0.0, 144.0), (0.0, 16.0, 128.0)]);
    let rects = text_rects("white-space:pre", "  ab  ");
    assert_eq!(xw(&rects), [(0.0, 0.0, 96.0)]);
}

#[test]
fn a_tab_is_a_rect_of_its_own() {
    let rects = text_rects("white-space:pre", "a\tb");
    assert_eq!(
        xw(&rects),
        [(0.0, 0.0, 16.0), (16.0, 0.0, 112.0), (128.0, 0.0, 16.0)]
    );
}

/// A space of no width between inline-blocks is a 0 × 0 rectangle, but
/// not at the end of a line, where it collapses (m02 at 320 px).
#[test]
fn inline_block_row_at_font_size_zero() {
    let block = r#"<span style="display:inline-block;width:60px;height:10px"></span>"#;
    let rects = text_rects("font-size:0", &format!(" {block} {block} {block} "));
    assert_eq!(rects, [[60.0, 10.0, 0.0, 0.0]]);
}
