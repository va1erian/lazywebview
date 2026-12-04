//! Right-to-left lines, from `inline-rtl-inline-blocks` and
//! `inline-rtl-text` (800 px, fixed mode), and hostile ones.

use super::lay_out;
use crate::dom::known;
use crate::layout::block::fixture::{Page, on_render_stack, px};
use crate::style::{ComputedStyle, Direction, Display, TextAlign};

fn rtl(s: &mut ComputedStyle) {
    s.width = px(400.0);
    s.inherited.direction = Direction::Rtl;
}

fn inline_block(page: &mut Page, parent: crate::dom::NodeId, width: f32) -> crate::dom::NodeId {
    let block = page.element(parent, known::SPAN, |s| {
        s.display = Display::InlineBlock;
        s.width = px(width);
    });
    page.text(block, "a");
    block
}

#[test]
fn atomic_inlines_run_from_the_right() {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, rtl);
    let a = inline_block(&mut page, div, 60.0);
    let first = page.text(div, " ");
    let b = inline_block(&mut page, div, 60.0);
    page.text(div, " ");
    let c = inline_block(&mut page, div, 60.0);
    let laid = lay_out(&page, 800.0);
    laid.assert_box(a, [348.0, 8.0, 60.0, 16.0]);
    laid.assert_lines(first, &[[332.0, 8.0, 16.0, 16.0]]);
    laid.assert_box(b, [272.0, 8.0, 60.0, 16.0]);
    laid.assert_box(c, [196.0, 8.0, 60.0, 16.0]);
}

#[test]
fn latin_text_keeps_its_order_and_start_and_end_follow_the_direction() {
    let mut page = Page::new();
    let start = page.element(page.body, known::DIV, rtl);
    let text = page.text(start, "aaaa ");
    inline_block(&mut page, start, 20.0);
    let after = page.text(start, " bbbb");
    let end = page.element(page.body, known::DIV, |s| {
        rtl(s);
        s.inherited.text_align = TextAlign::End;
    });
    let left = page.text(end, "cc");
    let laid = lay_out(&page, 800.0);
    laid.assert_lines(text, &[[228.0, 8.0, 80.0, 16.0]]);
    laid.assert_lines(after, &[[328.0, 8.0, 80.0, 16.0]]);
    laid.assert_lines(left, &[[8.0, 24.0, 32.0, 16.0]]);
}

#[test]
fn an_inline_box_is_reordered_inside_unless_it_is_ltr() {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, rtl);
    let link = page.element(div, known::A, |_| {});
    let one = inline_block(&mut page, link, 30.0);
    let two = inline_block(&mut page, link, 50.0);
    page.text(div, " ");
    let isolate = page.element(div, known::SPAN, |s| s.inherited.direction = Direction::Ltr);
    let three = inline_block(&mut page, isolate, 20.0);
    let four = inline_block(&mut page, isolate, 40.0);
    let laid = lay_out(&page, 800.0);
    laid.assert_box(one, [378.0, 8.0, 30.0, 16.0]);
    laid.assert_box(two, [328.0, 8.0, 50.0, 16.0]);
    laid.assert_box(three, [252.0, 8.0, 20.0, 16.0]);
    laid.assert_box(four, [272.0, 8.0, 40.0, 16.0]);
}

/// Deep boxes, isolates and words on thousands of lines, past the fragment
/// budget too (where a line's boxes stop being balanced): ordering stays
/// linear in the pieces and never panics.
#[test]
fn deep_and_unbalanced_rtl_lines_stay_bounded() {
    on_render_stack(|| {
        let mut page = Page::new();
        let mut parent = page.element(page.body, known::DIV, |s| {
            rtl(s);
            s.width = px(100.0);
        });
        for depth in 0..250 {
            parent = page.element(parent, known::SPAN, |s| {
                if depth % 3 == 0 {
                    s.inherited.direction = Direction::Ltr;
                } else if depth % 3 == 1 {
                    s.inherited.direction = Direction::Rtl;
                }
            });
            page.text(parent, "a 1 \u{05D0} ");
        }
        let node = page.text(parent, &"a \u{05D0} 1 ".repeat(20_000));
        let started = std::time::Instant::now();
        let laid = lay_out(&page, 800.0);
        assert!(laid.all_finite());
        assert!(laid.line_count(node) > 1000);
        assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
    });
}

#[test]
fn numbers_reverse_unless_they_follow_latin() {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, rtl);
    let first = page.element(div, known::SPAN, |_| {});
    page.text(first, "12 ");
    let second = page.element(div, known::SPAN, |_| {});
    page.text(second, "34");
    let latin = page.element(page.body, known::DIV, rtl);
    let words = page.element(latin, known::SPAN, |_| {});
    page.text(words, "aa ");
    let number = page.element(latin, known::SPAN, |_| {});
    page.text(number, "34");
    let laid = lay_out(&page, 800.0);
    laid.assert_box(second, [328.0, 8.0, 32.0, 16.0]);
    laid.assert_box(first, [360.0, 8.0, 48.0, 16.0]);
    // After L a number is L (W7): logical order.
    laid.assert_box(words, [328.0, 24.0, 48.0, 16.0]);
    laid.assert_box(number, [376.0, 24.0, 32.0, 16.0]);
}

/// What is inside an `ltr` isolate does not decide the class of the box
/// around it: Hebrew after the isolate makes the box right-to-left.
#[test]
fn an_isolate_inside_a_box_is_neutral_for_it() {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, rtl);
    let outer = page.element(div, known::SPAN, |_| {});
    let isolate = page.element(outer, known::SPAN, |s| {
        s.inherited.direction = Direction::Ltr
    });
    page.text(isolate, "abc");
    page.text(outer, " \u{05D0}\u{05D1}\u{05D2}");
    let after = page.text(div, " x");
    let laid = lay_out(&page, 800.0);
    laid.assert_box(outer, [296.0, 8.0, 112.0, 16.0]);
    laid.assert_lines(after, &[[264.0, 8.0, 32.0, 16.0]]);
}
