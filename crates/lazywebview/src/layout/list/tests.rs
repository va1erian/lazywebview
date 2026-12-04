use super::marker::{self, LaidMarker};
use super::*;
use crate::dom::known;
use crate::layout::block::fixture::{Page, TestHost, box_of, some};
use crate::layout::fragment::FragmentKind;
use crate::layout::tree::BoxKind;
use crate::style::ListStylePosition;

fn text(kind: ListStyleType, ordinal: i64) -> String {
    let mut out = String::new();
    marker_text(kind, ordinal, &mut out);
    out
}

#[test]
fn symbols_and_none() {
    assert_eq!(text(ListStyleType::Disc, 1), "\u{2022} ");
    assert_eq!(text(ListStyleType::Circle, -4), "\u{25E6} ");
    assert_eq!(text(ListStyleType::Square, i64::MAX), "\u{25AA} ");
    assert_eq!(text(ListStyleType::None, 3), "");
}

/// The inside markers of `block-lists-markers` and `block-nested-lists`,
/// whose widths Chrome's text positions show.
#[test]
fn counters_read_like_chromes() {
    assert_eq!(text(ListStyleType::Decimal, 8), "8. ");
    assert_eq!(text(ListStyleType::Decimal, 10), "10. ");
    assert_eq!(text(ListStyleType::Decimal, -2), "-2. ");
    assert_eq!(text(ListStyleType::LowerAlpha, 11), "k. ");
    assert_eq!(text(ListStyleType::UpperRoman, 12), "XII. ");
    assert_eq!(text(ListStyleType::LowerRoman, 3999), "mmmcmxcix. ");
    assert_eq!(text(ListStyleType::LowerRoman, 4000), "4000. ");
    assert_eq!(text(ListStyleType::UpperAlpha, 0), "0. ");
    assert_eq!(text(ListStyleType::LowerAlpha, -3), "-3. ");
}

#[test]
fn leading_zeros_and_greek_letters() {
    assert_eq!(text(ListStyleType::DecimalLeadingZero, 7), "07. ");
    assert_eq!(text(ListStyleType::DecimalLeadingZero, 0), "00. ");
    assert_eq!(text(ListStyleType::DecimalLeadingZero, 123), "123. ");
    assert_eq!(text(ListStyleType::DecimalLeadingZero, -4), "-4. ");
    assert_eq!(text(ListStyleType::LowerGreek, 1), "\u{3B1}. ");
    assert_eq!(text(ListStyleType::LowerGreek, 24), "\u{3C9}. ");
    assert_eq!(text(ListStyleType::LowerGreek, 25), "\u{3B1}\u{3B1}. ");
    assert_eq!(text(ListStyleType::LowerGreek, 0), "0. ");
    assert!(text(ListStyleType::LowerGreek, i64::MAX).ends_with(". "));
}

#[test]
fn alphabetic_is_bijective_base_26() {
    let cases = [
        (1, "a"),
        (26, "z"),
        (27, "aa"),
        (52, "az"),
        (53, "ba"),
        (702, "zz"),
        (703, "aaa"),
    ];
    for (ordinal, letters) in cases {
        assert_eq!(
            text(ListStyleType::LowerAlpha, ordinal),
            format!("{letters}. ")
        );
    }
    assert_eq!(text(ListStyleType::UpperAlpha, 28), "AB. ");
}

#[test]
fn roman_numerals_are_additive() {
    let cases = [
        (1, "i"),
        (4, "iv"),
        (9, "ix"),
        (14, "xiv"),
        (40, "xl"),
        (90, "xc"),
        (400, "cd"),
        (1994, "mcmxciv"),
    ];
    for (ordinal, numeral) in cases {
        assert_eq!(
            text(ListStyleType::LowerRoman, ordinal),
            format!("{numeral}. ")
        );
    }
}

#[test]
fn extreme_ordinals_fall_back_or_fit() {
    assert_eq!(
        text(ListStyleType::Decimal, i64::MIN),
        format!("{}. ", i64::MIN)
    );
    assert_eq!(
        text(ListStyleType::LowerRoman, i64::MIN),
        format!("{}. ", i64::MIN)
    );
    assert_eq!(text(ListStyleType::UpperRoman, 0), "0. ");
    assert_eq!(
        text(ListStyleType::LowerAlpha, i64::MIN),
        format!("{}. ", i64::MIN)
    );
    // Bijective base 26 needs fourteen letters past 26 + 26^2 + … + 26^13.
    let longest = text(ListStyleType::LowerAlpha, i64::MAX);
    assert_eq!(longest.len(), 14 + 2);
    assert!(
        longest
            .trim_end_matches(". ")
            .bytes()
            .all(|b| b.is_ascii_lowercase())
    );
}

/// Lays out the marker of a list item styled by `style` in a `ul`, in
/// LwFixed metrics, and hands back what it gave with the drawn text.
fn laid(style: impl FnOnce(&mut crate::style::ComputedStyle)) -> (LaidMarker, String) {
    let mut page = Page::new();
    let list = page.element(page.body, known::OL, |_| {});
    let item = page.element(list, known::LI, style);
    page.text(item, "item");
    page.with_context(&mut TestHost::default(), |cx| {
        let item = box_of(cx.boxes, item);
        let marker = some(cx.boxes.children(item).find(|&child| {
            matches!(
                cx.boxes.get(child).map(|b| b.kind),
                Some(BoxKind::Marker(_))
            )
        }));
        let laid = some(marker::layout(cx, marker));
        let fragment = some(cx.fragments.get(laid.fragment));
        let FragmentKind::Text { text, .. } = &fragment.kind else {
            panic!("a marker is text");
        };
        (laid, cx.fragments.text(text).to_owned())
    })
}

#[test]
fn an_outside_text_marker_ends_at_the_content_edge() {
    let (laid, drawn) = laid(|s| s.inherited.list_style_type = ListStyleType::Decimal);
    assert_eq!(drawn, "1. ");
    // LwFixed's 12.8 px ascent rounds to 13, as inline layout's does.
    assert_eq!(
        (laid.x, laid.width, laid.advance, laid.baseline, laid.height),
        (-48.0, 48.0, 0.0, 13.0, 16.0)
    );
    let child = marker::outside(&laid, 40.0, 13.0);
    assert_eq!((child.offset.x, child.offset.y), (-8.0, 0.0));
}

#[test]
fn an_outside_disc_is_centred_on_chromes_bullet() {
    let (laid, drawn) = laid(|_| {});
    assert_eq!(drawn, "\u{2022}");
    // The 16 px glyph centred on x −13 from the content edge.
    assert_eq!((laid.x, laid.advance), (-21.0, 0.0));
}

#[test]
fn inside_markers_take_room_on_the_line() {
    let (disc, _) = laid(|s| s.inherited.list_style_position = ListStylePosition::Inside);
    assert_eq!(disc.advance, 21.0);
    let (roman, drawn) = laid(|s| {
        s.inherited.list_style_position = ListStylePosition::Inside;
        s.inherited.list_style_type = ListStyleType::UpperRoman;
    });
    assert_eq!(drawn, "I. ");
    assert_eq!((roman.x, roman.advance), (0.0, 48.0));
}

#[test]
fn only_markers_with_text_are_laid_out() {
    let mut page = Page::new();
    let list = page.element(page.body, known::UL, |_| {});
    let item = page.element(list, known::LI, |s| {
        s.inherited.list_style_type = ListStyleType::None;
    });
    page.with_context(&mut TestHost::default(), |cx| {
        let item = box_of(cx.boxes, item);
        assert!(marker::layout(cx, item).is_none());
        assert!(cx.boxes.children(item).next().is_none());
    });
}
