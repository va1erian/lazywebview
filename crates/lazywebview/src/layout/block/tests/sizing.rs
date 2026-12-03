//! `sizing.rs`: widths, margins, contributions and heights of single boxes.

use crate::dom::known;
use crate::layout::block::fixture::{Page, TestHost, box_of, percent, px, sides};
use crate::layout::block::sizing::{self, Frame};
use crate::layout::context::{Sizing, Space};
use crate::style::computed::{LengthAuto, LengthPercentage, MaxSize};
use crate::style::{BoxSizing, ComputedStyle, Display, Float};

fn space(width: f32, sizing: Sizing) -> Space {
    Space {
        containing_width: width,
        available_width: width,
        containing_height: None,
        sizing,
    }
}

/// The frame of a `div` styled `style` in `body`, in `space`.
fn frame_of(style: impl FnOnce(&mut ComputedStyle), space: Space) -> Frame {
    let mut page = Page::new();
    let body = page.body;
    let div = page.element(body, known::DIV, style);
    page.with_context(&mut TestHost::default(), |cx| {
        let id = box_of(cx.boxes, div);
        sizing::frame(cx, id, space)
    })
}

#[test]
fn stretch_fills_the_line_and_auto_margins_share_the_rest() {
    let frame = frame_of(
        |s| s.padding = sides(LengthPercentage::px(4.0)),
        space(784.0, Sizing::Stretch),
    );
    assert_eq!(frame.width, 784.0);
    assert_eq!(frame.content_width(), 776.0);
    let centred = frame_of(
        |s| {
            s.width = px(300.0);
            s.margin.left = LengthAuto::Auto;
            s.margin.right = LengthAuto::Auto;
        },
        space(784.0, Sizing::Stretch),
    );
    assert_eq!(
        (centred.width, centred.margin.left, centred.margin.right),
        (300.0, 242.0, 242.0)
    );
}

#[test]
fn auto_margins_never_push_an_overflowing_box_left() {
    let frame = frame_of(
        |s| {
            s.width = px(900.0);
            s.margin.left = LengthAuto::Auto;
            s.margin.right = LengthAuto::Auto;
        },
        space(784.0, Sizing::Stretch),
    );
    assert_eq!((frame.width, frame.margin.left), (900.0, 0.0));
}

#[test]
fn min_width_wins_over_max_width_and_border_box_never_shrinks_below_its_edges() {
    let frame = frame_of(
        |s| {
            s.min_width = px(500.0);
            s.max_width = MaxSize::Length(LengthPercentage::px(200.0));
        },
        space(784.0, Sizing::Stretch),
    );
    assert_eq!(frame.width, 500.0);
    let tiny = frame_of(
        |s| {
            s.width = px(10.0);
            s.box_sizing = BoxSizing::BorderBox;
            s.padding = sides(LengthPercentage::px(10.0));
            s.border_width = sides(5.0);
        },
        space(784.0, Sizing::Stretch),
    );
    assert_eq!((tiny.width, tiny.content_width()), (30.0, 0.0));
}

#[test]
fn exact_sizing_ignores_the_style() {
    let frame = frame_of(
        |s| {
            s.width = px(300.0);
            s.min_width = px(500.0);
            s.margin.left = LengthAuto::Auto;
        },
        space(784.0, Sizing::Exact(77.0)),
    );
    assert_eq!((frame.width, frame.margin.left), (77.0, 0.0));
}

#[test]
fn fit_content_shrinks_to_the_content_and_floats_drop_auto_margins() {
    let mut page = Page::new();
    let body = page.body;
    let float = page.element(body, known::DIV, |s| {
        s.float = Float::Left;
        s.padding = sides(LengthPercentage::px(5.0));
        s.margin.left = LengthAuto::Auto;
    });
    page.element(float, known::DIV, |s| {
        s.width = px(120.0);
        s.margin.right = px(10.0);
    });
    page.element(float, known::DIV, |s| s.width = percent(50.0));
    page.with_context(&mut TestHost::default(), |cx| {
        let id = box_of(cx.boxes, float);
        let widths = cx.intrinsic_widths(id);
        assert_eq!((widths.min, widths.max), (140.0, 140.0));
        let frame = sizing::frame(cx, id, space(784.0, Sizing::FitContent));
        assert_eq!((frame.width, frame.margin.left), (140.0, 0.0));
        let narrow = sizing::frame(cx, id, space(100.0, Sizing::FitContent));
        assert_eq!(narrow.width, 140.0, "never narrower than min-content");
    });
}

#[test]
fn contributions_apply_width_min_max_and_margins() {
    let mut page = Page::new();
    let body = page.body;
    let fixed = page.element(body, known::DIV, |s| {
        s.width = px(100.0);
        s.max_width = MaxSize::Length(LengthPercentage::px(80.0));
        s.margin = sides(px(3.0));
        s.padding = sides(LengthPercentage {
            px: 2.0,
            percent: 10.0,
        });
    });
    let table = page.element(body, known::TABLE, |s| s.width = px(10.0));
    page.with_context(&mut TestHost::default(), |cx| {
        let fixed = sizing::contribution(cx, box_of(cx.boxes, fixed));
        // 100 clamped to 80, plus 2 + 2 padding (the percentage counts as
        // 0), plus 3 + 3 margins.
        assert_eq!((fixed.min, fixed.max), (90.0, 90.0));
        let table = sizing::contribution(cx, box_of(cx.boxes, table));
        assert_eq!((table.min, table.max), (10.0, 10.0));
    });
}

#[test]
fn heights_resolve_percentages_only_against_a_definite_height() {
    let mut style = ComputedStyle::INITIAL;
    style.display = Display::Block;
    style.height = percent(50.0);
    assert_eq!(sizing::definite_height(&style, None, 4.0), None);
    assert_eq!(
        sizing::definite_height(&style, Some(200.0), 4.0),
        Some(104.0)
    );
    assert_eq!(sizing::used_height(&style, None, 4.0, 30.0), 34.0);
    style.min_height = px(150.0);
    style.max_height = MaxSize::Length(LengthPercentage::px(120.0));
    assert_eq!(
        sizing::used_height(&style, Some(200.0), 0.0, 0.0),
        150.0,
        "min wins"
    );
    style.box_sizing = BoxSizing::BorderBox;
    style.height = px(2.0);
    style.min_height = LengthAuto::Auto;
    style.max_height = MaxSize::None;
    assert_eq!(sizing::used_height(&style, None, 10.0, 0.0), 10.0);
}

#[test]
fn hostile_lengths_give_finite_non_negative_sizes() {
    let wild = LengthPercentage {
        px: f32::NAN,
        percent: f32::INFINITY,
    };
    let frame = frame_of(
        |s| {
            s.width = LengthAuto::Length(wild);
            s.min_width = px(f32::INFINITY);
            s.margin = sides(px(f32::NEG_INFINITY));
            s.padding = sides(LengthPercentage::px(-50.0));
            s.border_width = sides(f32::NAN);
        },
        space(f32::MAX, Sizing::Stretch),
    );
    for value in [
        frame.width,
        frame.margin.left,
        frame.margin.right,
        frame.padding.top,
    ] {
        assert!(value.is_finite(), "{frame:?}");
    }
    assert!(frame.width >= 0.0 && frame.padding.left == 0.0 && frame.border.top == 0.0);
    let mut style = ComputedStyle::INITIAL;
    style.height = LengthAuto::Length(wild);
    style.min_height = px(f32::NAN);
    let height = sizing::used_height(&style, Some(f32::INFINITY), f32::NAN, f32::INFINITY);
    assert!(height.is_finite() && height >= 0.0);
}

/// A cell is as tall as the row C3 gives it in `containing_height`, and
/// at least its own `height`.
#[test]
fn a_cell_is_as_tall_as_its_row_and_at_least_its_height() {
    let mut page = Page::new();
    let body = page.body;
    let table = page.element(body, known::TABLE, |_| {});
    let row = page.element(table, known::TR, |_| {});
    let short = page.element(row, known::TD, |s| s.height = px(40.0));
    let tall = page.element(row, known::TD, |s| s.height = px(120.0));
    let heights = page.with_context(&mut TestHost::default(), |cx| {
        [short, tall].map(|cell| {
            let id = box_of(cx.boxes, cell);
            let space = Space {
                containing_height: Some(100.0),
                ..space(200.0, Sizing::Exact(100.0))
            };
            cx.layout(id, space).size.height
        })
    });
    assert_eq!(heights, [100.0, 120.0]);
}
