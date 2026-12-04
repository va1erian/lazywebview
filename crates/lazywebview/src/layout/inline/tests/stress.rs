//! Hostile content: huge words and texts, deep nesting, and non-finite or
//! huge sizes and spacings. Layout must finish, stay finite, measure each
//! piece of text once, and not go quadratic.

use super::{FixedHost, lay_out, lay_out_with};
use crate::dom::known;
use crate::layout::block::fixture::{Page, on_render_stack, px};
use crate::style::computed::{LengthPercentage, LineHeight};
use crate::style::{ComputedStyle, Display, OverflowWrap, WhiteSpace, WordBreak};

fn paragraph(text: &str, style: impl FnOnce(&mut ComputedStyle)) -> (Page, crate::dom::NodeId) {
    let mut page = Page::new();
    let p = page.element(page.body, known::P, |s| {
        s.width = px(300.0);
        style(s);
    });
    let node = page.text(p, text);
    (page, node)
}

#[test]
fn a_100k_character_word_overflows_one_line_or_wraps_when_allowed() {
    let word = "x".repeat(100_000);
    let (page, node) = paragraph(&word, |_| {});
    let laid = lay_out(&page, 800.0);
    assert_eq!(laid.widths(node), [1_600_000.0]);
    let (page, node) = paragraph(&word, |s| {
        s.inherited.overflow_wrap = OverflowWrap::BreakWord
    });
    let laid = lay_out(&page, 800.0);
    assert_eq!(laid.line_count(node), 100_000_usize.div_ceil(18));
    let (page, node) = paragraph(&word, |s| s.inherited.word_break = WordBreak::BreakAll);
    let laid = lay_out(&page, 800.0);
    assert_eq!(laid.line_count(node), 100_000_usize.div_ceil(18));
}

#[test]
fn a_100k_word_text_wraps_in_linear_time() {
    let text = "ab ".repeat(100_000);
    let (page, node) = paragraph(&text, |_| {});
    let laid = lay_out(&page, 800.0);
    // "ab " is 48 px: six words fit 300 px once the last space hangs.
    assert_eq!(laid.line_count(node), 100_000_usize.div_ceil(6));
}

#[test]
fn text_is_measured_once_however_often_it_is_laid_out() {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, |s| s.width = px(200.0));
    let block = page.element(div, known::DIV, |s| s.display = Display::InlineBlock);
    let words = "word ".repeat(1000);
    page.text(block, &words);
    let mut host = FixedHost::default();
    let laid = lay_out_with(&page, 800.0, &mut host);
    assert!(laid.fragments > 1000);
    // The inline-block is sized (min- and max-content) and then laid out,
    // but each word and its trailing space are measured once, apart.
    assert_eq!(host.measured, 2 * 1000);
}

#[test]
fn spans_nested_deep_around_a_long_text_stay_bounded() {
    on_render_stack(|| {
        let mut page = Page::new();
        let mut parent = page.element(page.body, known::DIV, |s| s.width = px(100.0));
        for _ in 0..250 {
            parent = page.element(parent, known::SPAN, |s| {
                s.padding.left = LengthPercentage::px(1.0);
            });
        }
        let text = "a ".repeat(20_000);
        page.text(parent, &text);
        let laid = lay_out(&page, 800.0);
        assert!(laid.all_finite());
        // 250 boxes cut on each of thousands of lines would make millions
        // of fragments; the budget stops the lines first.
        assert!(laid.fragments < 2_000_000, "{} fragments", laid.fragments);
    });
}

#[test]
fn non_finite_and_huge_sizes_and_spacings_stay_finite() {
    let hostile: [fn(&mut ComputedStyle); 9] = [
        |s| s.inherited.font_size = f32::NAN,
        |s| s.inherited.font_size = f32::INFINITY,
        |s| s.inherited.font_size = 1e30,
        |s| s.inherited.letter_spacing = f32::NAN,
        |s| s.inherited.letter_spacing = -1e30,
        |s| s.inherited.word_spacing = f32::INFINITY,
        |s| s.inherited.line_height = LineHeight::Px(f32::NAN),
        |s| s.inherited.line_height = LineHeight::Number(1e30),
        |s| s.inherited.text_indent = LengthPercentage::px(-1e30),
    ];
    for style in hostile {
        for white_space in [WhiteSpace::Normal, WhiteSpace::Pre, WhiteSpace::PreWrap] {
            let mut page = Page::new();
            let p = page.element(page.body, known::P, |s| {
                s.width = px(300.0);
                s.inherited.white_space = white_space;
                s.inherited.overflow_wrap = OverflowWrap::Anywhere;
                style(s);
            });
            page.text(p, "some words\tand a tab\nand a newline ");
            let span = page.element(p, known::SPAN, style);
            page.text(span, "inside a span");
            page.element(p, known::BR, |_| {});
            page.text(p, "after");
            let laid = lay_out(&page, 800.0);
            assert!(laid.all_finite(), "{white_space:?}");
        }
    }
}

#[test]
fn a_zero_width_container_puts_each_word_on_its_own_line() {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, |s| s.width = px(0.0));
    let node = page.text(div, "one two three");
    let laid = lay_out(&page, 800.0);
    assert_eq!(laid.widths(node), [48.0, 48.0, 80.0]);
    laid.assert_box(div, [8.0, 8.0, 0.0, 48.0]);
}

#[test]
fn inline_blocks_shrink_to_their_max_content_or_min_content() {
    let mut page = Page::new();
    let wide = page.element(page.body, known::DIV, |s| s.width = px(400.0));
    let fits = page.element(wide, known::SPAN, |s| s.display = Display::InlineBlock);
    page.text(fits, "two  words ");
    let narrow = page.element(page.body, known::DIV, |s| s.width = px(0.0));
    let squeezed = page.element(narrow, known::SPAN, |s| s.display = Display::InlineBlock);
    page.text(squeezed, "a longest b");
    let laid = lay_out(&page, 800.0);
    laid.assert_box(fits, [8.0, 8.0, 144.0, 16.0]);
    laid.assert_box(squeezed, [8.0, 24.0, 112.0, 48.0]);
}

#[test]
fn text_past_the_fragment_budget_is_still_laid_out() {
    let mut page = Page::new();
    let mut parent = page.element(page.body, known::DIV, |s| s.width = px(0.0));
    for _ in 0..20 {
        parent = page.element(parent, known::SPAN, |_| {});
    }
    let node = page.text(parent, &"ab ".repeat(2000));
    let laid = lay_out(&page, 800.0);
    assert_eq!(laid.line_count(node), 2000);
}

#[test]
fn a_word_cut_anywhere_measures_each_distinct_character_once() {
    let word = "xy".repeat(50_000);
    let (page, node) = paragraph(&word, |s| {
        s.inherited.overflow_wrap = OverflowWrap::Anywhere
    });
    let mut host = FixedHost::default();
    let laid = lay_out_with(&page, 800.0, &mut host);
    assert_eq!(laid.line_count(node), 100_000_usize.div_ceil(18));
    // The word whole, then `x` and `y` alone.
    assert!(host.measured <= 4, "measured {} times", host.measured);
}

/// Past the budget the boxes open around the text are not carried from
/// line to line, so each of these lines costs its own pieces, not 250.
#[test]
fn lines_past_the_budget_cost_their_pieces_not_the_nesting_depth() {
    on_render_stack(|| {
        let mut page = Page::new();
        let mut parent = page.element(page.body, known::DIV, |s| s.width = px(0.0));
        for _ in 0..250 {
            parent = page.element(parent, known::SPAN, |_| {});
        }
        let node = page.text(parent, &"a ".repeat(50_000));
        let started = std::time::Instant::now();
        let laid = lay_out(&page, 800.0);
        let elapsed = started.elapsed();
        assert_eq!(laid.line_count(node), 50_000);
        assert!(laid.fragments < 2_000_000, "{} fragments", laid.fragments);
        // Under a second in a debug build; far above it if every line
        // carried the 250 boxes.
        assert!(elapsed.as_secs() < 20, "{elapsed:?}");
    });
}

/// The boxes after each break are read once: thousands of breaks each
/// followed by an empty box, and by boxes that hold content, stay linear.
#[test]
fn empty_boxes_after_thousands_of_breaks_stay_on_their_lines() {
    on_render_stack(|| {
        let mut page = Page::new();
        let div = page.element(page.body, known::DIV, |s| s.width = px(0.0));
        let mut last = None;
        for _ in 0..2_000 {
            page.text(div, "ab ");
            last = Some(page.element(div, known::SPAN, |s| {
                s.padding.left = LengthPercentage::px(4.0);
            }));
            let mut parent = div;
            for _ in 0..20 {
                parent = page.element(parent, known::B, |_| {});
            }
            page.text(parent, "cd ");
        }
        let laid = lay_out(&page, 800.0);
        assert!(laid.all_finite());
        let last = last.unwrap_or(div);
        // Line 2n holds `ab` and the span, line 2n + 1 `cd`.
        laid.assert_box(last, [40.0, 8.0 + 32.0 * 1_999.0, 4.0, 16.0]);
    });
}
