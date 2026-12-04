//! Break opportunities as Chrome takes them (800 px, fixed mode): the
//! first two read off `inline-break-space-before-punctuation` and
//! `inline-atomic-nbsp-breaks`; the keep-all ones are derived from the
//! rules `inline-break-keep-all` shows, on text of their own.

use super::lay_out;
use crate::dom::known;
use crate::layout::block::fixture::{Page, px};
use crate::style::computed::LengthPercentage;
use crate::style::{Display, TextAlign, WordBreak};

#[test]
fn a_space_before_punctuation_is_a_break() {
    let mut page = Page::new();
    let p = page.element(page.body, known::P, |s| s.width = px(160.0));
    let text = page.text(p, "aaaa bbbbb : dd");
    let laid = lay_out(&page, 800.0);
    laid.assert_lines(text, &[[8.0, 8.0, 160.0, 16.0], [8.0, 24.0, 64.0, 16.0]]);
}

#[test]
fn a_no_break_space_beside_an_inline_block_is_a_break() {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, |s| {
        s.width = px(200.0);
        s.inherited.text_align = TextAlign::Center;
    });
    let inline_block = |s: &mut crate::style::ComputedStyle| s.display = Display::InlineBlock;
    let first = page.element(div, known::SPAN, inline_block);
    page.text(first, "aaaa");
    let bar = page.text(div, "\u{a0}|\u{a0}");
    let second = page.element(div, known::SPAN, inline_block);
    page.text(second, "bbbbbb");
    page.text(div, "\u{a0}|\u{a0}");
    let third = page.element(div, known::SPAN, inline_block);
    page.text(third, "cc");
    let laid = lay_out(&page, 800.0);
    laid.assert_box(first, [52.0, 8.0, 64.0, 16.0]);
    laid.assert_lines(bar, &[[116.0, 8.0, 48.0, 16.0]]);
    laid.assert_box(second, [20.0, 24.0, 96.0, 16.0]);
    laid.assert_box(third, [164.0, 24.0, 32.0, 16.0]);
}

#[test]
fn keep_all_keeps_letters_together_across_inline_boxes() {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, |s| {
        s.width = px(120.0);
        s.inherited.word_break = WordBreak::KeepAll;
    });
    let before = page.text(div, "\u{6f22}\u{5b57}");
    let span = page.element(div, known::SPAN, |_| {});
    page.text(span, "\u{6f22}\u{5b57}");
    let after = page.text(div, "\u{6f22}\u{5b57}\u{6f22}\u{5b57}\u{3001}\u{6f22}");
    let laid = lay_out(&page, 800.0);
    laid.assert_lines(before, &[[8.0, 8.0, 32.0, 16.0]]);
    laid.assert_box(span, [40.0, 8.0, 32.0, 16.0]);
    laid.assert_lines(after, &[[72.0, 8.0, 80.0, 16.0], [8.0, 24.0, 16.0, 16.0]]);
}

#[test]
fn keep_all_sees_through_combining_marks() {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, |s| {
        s.width = px(40.0);
        s.inherited.word_break = WordBreak::KeepAll;
    });
    let text = page.text(div, "\u{6f22}\u{301}\u{5b57}\u{3002}\u{6f22}");
    let laid = lay_out(&page, 800.0);
    laid.assert_lines(text, &[[8.0, 8.0, 64.0, 16.0], [8.0, 24.0, 16.0, 16.0]]);
}

#[test]
fn keep_all_sees_through_a_mark_that_starts_an_inline_box() {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, |s| {
        s.width = px(40.0);
        s.inherited.word_break = WordBreak::KeepAll;
    });
    page.text(div, "\u{6f22}");
    let span = page.element(div, known::SPAN, |_| {});
    page.text(span, "\u{301}\u{5b57}\u{3002}");
    let after = page.text(div, "\u{6f22}");
    let laid = lay_out(&page, 800.0);
    laid.assert_box(span, [24.0, 8.0, 48.0, 16.0]);
    laid.assert_lines(after, &[[8.0, 24.0, 16.0, 16.0]]);
}

/// At a break, the boxes that open and close there with nothing in them
/// stay on the line, past its end; on a line already full, so do the start
/// edges of a box that holds content, before an empty box, and only the
/// content starts the next line (`inline-box-edge-at-full-line`).
#[test]
fn empty_boxes_at_a_break_stay_on_the_line() {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, |s| s.width = px(160.0));
    let padded = |s: &mut crate::style::ComputedStyle| {
        s.padding.left = LengthPercentage::px(4.0);
        s.padding.right = LengthPercentage::px(4.0);
    };
    page.text(div, "bbbbbbbbbb ");
    let empty = page.element(div, known::SPAN, padded);
    let full = page.element(div, known::A, padded);
    let inner = page.element(full, known::B, padded);
    let text = page.text(full, "cc");
    let laid = lay_out(&page, 800.0);
    laid.assert_box(empty, [168.0, 8.0, 8.0, 16.0]);
    laid.assert_box(full, [8.0, 8.0, 180.0, 32.0]);
    laid.assert_box(inner, [180.0, 8.0, 8.0, 16.0]);
    laid.assert_lines(text, &[[8.0, 24.0, 32.0, 16.0]]);
}
