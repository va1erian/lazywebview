//! White-space collapsing and line breaking, from `inline-white-space-modes`
//! and `inline-wrapping` (800 px, fixed mode). The dump unites a text
//! node's rectangles per line, so a preserved newline or tab Chrome reports
//! apart is part of its line's rectangle here.

use super::lay_out;
use crate::dom::{NodeId, known};
use crate::layout::block::fixture::{Page, px};
use crate::style::{OverflowWrap, WhiteSpace, WordBreak};

/// One 120 px wide, 12 px div of `text` under `white_space`, at (8, 8).
fn lay_mode(white_space: WhiteSpace, text: &str) -> (super::Laid, NodeId, NodeId) {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, |s| {
        s.width = px(120.0);
        s.inherited.font_size = 12.0;
        s.inherited.white_space = white_space;
    });
    let node = page.text(div, text);
    (lay_out(&page, 800.0), div, node)
}

#[track_caller]
fn assert_mode(white_space: WhiteSpace, text: &str, height: f32, lines: &[[f32; 3]]) {
    let (laid, div, node) = lay_mode(white_space, text);
    laid.assert_box(div, [8.0, 8.0, 120.0, height]);
    let lines: Vec<[f32; 4]> = lines.iter().map(|&[x, y, w]| [x, y, w, 12.0]).collect();
    laid.assert_lines(node, &lines);
}

#[test]
fn normal_collapses_spaces_tabs_and_newlines() {
    assert_mode(
        WhiteSpace::Normal,
        "a  b\n   c\td e f g h i j k",
        36.0,
        &[[8.0, 8.0, 108.0], [8.0, 20.0, 108.0], [8.0, 32.0, 12.0]],
    );
}

#[test]
fn pre_keeps_everything_and_steps_tabs_to_eight_spaces() {
    assert_mode(
        WhiteSpace::Pre,
        "a  b\n  c\td e f g h",
        24.0,
        &[[8.0, 8.0, 48.0], [8.0, 20.0, 204.0]],
    );
}

#[test]
fn pre_wrap_wraps_and_hangs_trailing_spaces() {
    assert_mode(
        WhiteSpace::PreWrap,
        "a  b\n  c\td e f g h i j k l m n",
        48.0,
        &[
            [8.0, 8.0, 48.0],
            [8.0, 20.0, 120.0],
            [8.0, 32.0, 120.0],
            [8.0, 44.0, 108.0],
        ],
    );
    assert_mode(
        WhiteSpace::PreWrap,
        "trailing spaces      end",
        36.0,
        &[[8.0, 8.0, 108.0], [8.0, 20.0, 144.0], [8.0, 32.0, 36.0]],
    );
}

#[test]
fn pre_line_keeps_newlines_only() {
    assert_mode(
        WhiteSpace::PreLine,
        "a  b\n  c\td e f g h i j k l m n",
        48.0,
        &[
            [8.0, 8.0, 36.0],
            [8.0, 20.0, 108.0],
            [8.0, 32.0, 108.0],
            [8.0, 44.0, 36.0],
        ],
    );
}

#[test]
fn nowrap_overflows_and_break_spaces_wraps_inside_spaces() {
    assert_mode(
        WhiteSpace::Nowrap,
        "no wrap at all here",
        12.0,
        &[[8.0, 8.0, 228.0]],
    );
    assert_mode(
        WhiteSpace::BreakSpaces,
        "spaces      kept",
        24.0,
        &[[8.0, 8.0, 120.0], [8.0, 20.0, 72.0]],
    );
}

fn lay_paragraph(
    width: f32,
    text: &str,
    style: impl FnOnce(&mut crate::style::ComputedStyle),
) -> Vec<f32> {
    let mut page = Page::new();
    let p = page.element(page.body, known::P, |s| {
        s.width = px(width);
        style(s);
    });
    let node = page.text(p, text);
    let laid = lay_out(&page, 800.0);
    laid.widths(node)
}

#[test]
fn words_break_like_chrome_at_hyphens_but_not_slashes_or_nbsp() {
    let widths = lay_paragraph(
        300.0,
        "The quick brown fox jumps over the lazy dog; a-hyphen-ated word, a/slash/path, \
         anunbreakablewordthatislongerthanthelineitisplacedonandoverflows \
         and\u{a0}no\u{a0}break here.",
        |_| {},
    );
    assert_eq!(widths, [240.0, 288.0, 192.0, 272.0, 208.0, 1024.0, 288.0]);
}

#[test]
fn break_all_and_overflow_wrap_cut_long_words() {
    let widths = lay_paragraph(200.0, "breakanywhereinthisverylongword ok", |s| {
        s.inherited.word_break = WordBreak::BreakAll;
    });
    assert_eq!(widths, [192.0, 192.0, 160.0]);
    let widths = lay_paragraph(200.0, "wrapanywhereinthisverylongwordifneeded ok", |s| {
        s.inherited.overflow_wrap = OverflowWrap::BreakWord;
    });
    assert_eq!(widths, [192.0, 192.0, 192.0, 80.0]);
    let widths = lay_paragraph(200.0, "this line never wraps at all whatever", |s| {
        s.inherited.white_space = WhiteSpace::Nowrap;
    });
    assert_eq!(widths, [592.0]);
}

#[test]
fn pre_tabs_stop_every_eight_spaces_from_the_line_start() {
    let widths = lay_paragraph(200.0, "pre   keeps\n  spaces\tand tabs", |s| {
        s.inherited.white_space = WhiteSpace::Pre;
    });
    assert_eq!(widths, [176.0, 384.0]);
}

#[test]
fn spaces_around_inline_boxes_collapse_across_them() {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, |_| {});
    let a = page.text(div, "a ");
    let span = page.element(div, known::SPAN, |_| {});
    let inner = page.text(span, " b ");
    let c = page.text(div, " c");
    let laid = lay_out(&page, 800.0);
    laid.assert_lines(a, &[[8.0, 8.0, 32.0, 16.0]]);
    laid.assert_lines(inner, &[[40.0, 8.0, 32.0, 16.0]]);
    laid.assert_lines(c, &[[72.0, 8.0, 16.0, 16.0]]);
    laid.assert_box(div, [8.0, 8.0, 784.0, 16.0]);
}

#[test]
fn white_space_only_content_makes_no_line() {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, |_| {});
    let span = page.element(div, known::SPAN, |_| {});
    page.text(span, "  \n\t ");
    let laid = lay_out(&page, 800.0);
    laid.assert_box(div, [8.0, 8.0, 784.0, 0.0]);
}

#[test]
fn an_overflowing_line_ends_at_a_preserved_tab() {
    let widths = lay_paragraph(50.0, "aaaaaaaa\tbb cc", |s| {
        s.inherited.white_space = WhiteSpace::PreWrap;
    });
    assert_eq!(widths.len(), 3, "{widths:?}");
}

#[test]
fn the_break_after_an_inline_block_is_its_parents_to_allow() {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, |s| s.width = px(50.0));
    for word in ["aa", "bb"] {
        let block = page.element(div, known::SPAN, |s| {
            s.display = crate::style::Display::InlineBlock;
            s.inherited.white_space = WhiteSpace::Nowrap;
        });
        page.text(block, word);
    }
    let laid = lay_out(&page, 800.0);
    laid.assert_box(div, [8.0, 8.0, 50.0, 32.0]);
}
