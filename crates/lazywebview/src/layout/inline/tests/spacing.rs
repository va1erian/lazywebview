//! `text-align`, `text-indent`, `letter-spacing`, `word-spacing` and
//! `text-transform`, from `inline-text-align-spacing` and
//! `inline-text-transform-spacing` (800 px, fixed mode).

use super::lay_out;
use crate::dom::known;
use crate::layout::block::fixture::{Page, px};
use crate::style::computed::LengthPercentage;
use crate::style::{ComputedStyle, TextAlign, TextTransform};

/// A 300 px wide div of `text` at (8, 8): its line rectangles.
fn lines(text: &str, style: impl FnOnce(&mut ComputedStyle)) -> Vec<[f32; 2]> {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, |s| {
        s.width = px(300.0);
        style(s);
    });
    let node = page.text(div, text);
    let laid = lay_out(&page, 800.0);
    let widths = laid.widths(node);
    let xs = laid.xs(node);
    xs.into_iter().zip(widths).map(|(x, w)| [x, w]).collect()
}

#[test]
fn center_and_right_align_the_line() {
    assert_eq!(
        lines("centre", |s| s.inherited.text_align = TextAlign::Center),
        [[110.0, 96.0]]
    );
    assert_eq!(
        lines("right", |s| s.inherited.text_align = TextAlign::Right),
        [[228.0, 80.0]]
    );
}

#[test]
fn justify_fills_every_line_but_the_last() {
    let text = "justify these words across the whole line box until the last line";
    let justified = lines(text, |s| s.inherited.text_align = TextAlign::Justify);
    assert_eq!(
        justified,
        [
            [8.0, 300.0],
            [8.0, 300.0],
            [8.0, 300.0],
            [8.0, 300.0],
            [8.0, 64.0]
        ]
    );
}

#[test]
fn indent_letter_and_word_spacing_with_uppercase() {
    let spaced = lines("spaced out text", |s| {
        s.inherited.letter_spacing = 2.0;
        s.inherited.word_spacing = 5.0;
        s.inherited.text_indent = LengthPercentage::px(20.0);
        s.inherited.text_transform = TextTransform::Uppercase;
    });
    assert_eq!(spaced, [[28.0, 280.0]]);
}

#[test]
fn letter_spacing_follows_every_character_the_last_included() {
    let upper = lines("upper straße", |s| {
        s.inherited.text_transform = TextTransform::Uppercase;
        s.inherited.letter_spacing = 2.0;
    });
    assert_eq!(upper, [[8.0, 234.0]]);
    let capital = lines("cap each word here", |s| {
        s.inherited.text_transform = TextTransform::Capitalize;
        s.inherited.letter_spacing = 1.0;
        s.inherited.word_spacing = 10.0;
    });
    assert_eq!(capital, [[8.0, 241.0], [8.0, 68.0]]);
    let lower = lines("LOWER Case", |s| {
        s.inherited.text_transform = TextTransform::Lowercase;
        s.inherited.letter_spacing = -1.0;
    });
    assert_eq!(lower, [[8.0, 150.0]]);
    let wide = lines("wide spaced uppercase wrap", |s| {
        s.inherited.text_transform = TextTransform::Uppercase;
        s.inherited.letter_spacing = 8.0;
        s.inherited.word_spacing = -4.0;
    });
    assert_eq!(wide, [[8.0, 260.0], [8.0, 216.0], [8.0, 96.0]]);
}

#[test]
fn spaced_text_centres_and_justifies() {
    let centred = lines("centred", |s| {
        s.inherited.letter_spacing = 3.0;
        s.inherited.text_align = TextAlign::Center;
    });
    assert_eq!(centred, [[91.5, 133.0]]);
    let justified = lines(
        "justified letter spaced text that wraps to a second and third line here",
        |s| {
            s.inherited.letter_spacing = 3.0;
            s.inherited.text_align = TextAlign::Justify;
        },
    );
    assert_eq!(
        justified,
        [
            [8.0, 171.0],
            [8.0, 300.0],
            [8.0, 300.0],
            [8.0, 300.0],
            [8.0, 285.0]
        ]
    );
}

#[test]
fn inline_boxes_wrap_between_words_and_keep_their_spaces() {
    let mut page = Page::new();
    let p = page.element(page.body, known::P, |s| s.width = px(300.0));
    let mut boxes = Vec::new();
    for (tag, word) in [
        (known::U, "under"),
        (known::S, "strike"),
        (known::A, "link"),
        (known::B, "bold"),
        (known::EM, "em"),
    ] {
        let element = page.element(p, tag, |_| {});
        page.text(element, word);
        page.text(p, " ");
        boxes.push(element);
    }
    let small = page.element(p, known::SMALL, |s| s.inherited.font_size = 40.0 / 3.0);
    page.text(small, "small");
    let laid = lay_out(&page, 800.0);
    let expected = [
        [8.0, 8.0, 80.0, 16.0],
        [104.0, 8.0, 96.0, 16.0],
        [216.0, 8.0, 64.0, 16.0],
        [8.0, 24.0, 64.0, 16.0],
        [88.0, 24.0, 32.0, 16.0],
    ];
    for (element, rect) in boxes.into_iter().zip(expected) {
        laid.assert_box(element, rect);
    }
    laid.assert_box(small, [136.0, 26.0, 66.66, 14.0]);
    laid.assert_box(p, [8.0, 8.0, 300.0, 32.0]);
}

#[test]
fn the_indent_counts_in_the_free_space_alignment_shares_out() {
    let indented = |align| {
        lines("ab", |s| {
            s.inherited.text_indent = LengthPercentage::px(20.0);
            s.inherited.text_align = align;
        })
    };
    assert_eq!(indented(TextAlign::Right), [[276.0, 32.0]]);
    assert_eq!(indented(TextAlign::Center), [[152.0, 32.0]]);
}

#[test]
fn a_negative_inline_margin_pulls_the_content_back() {
    let mut page = Page::new();
    let block = page.element(page.body, known::SPAN, |s| {
        s.display = crate::style::Display::InlineBlock;
    });
    page.text(block, "aa ");
    let span = page.element(block, known::SPAN, |s| s.margin.left = px(-32.0));
    let bb = page.text(span, "bb");
    let laid = lay_out(&page, 800.0);
    laid.assert_box(block, [8.0, 8.0, 48.0, 16.0]);
    laid.assert_lines(bb, &[[24.0, 8.0, 32.0, 16.0]]);
}
