//! Line heights, baselines, `vertical-align`, atomic inlines and `<br>`,
//! from `inline-line-height-valign`, `inline-valign-inline-block`,
//! `inline-block`, `inline-font-sizes`, `inline-images` and
//! `inline-br-runs` (800 px, fixed mode).

use super::{FixedHost, IMAGE, lay_out, lay_out_with};
use crate::dom::known;
use crate::geom::Size;
use crate::layout::block::fixture::{Page, px, sides};
use crate::style::computed::{LineHeight, VerticalAlign};
use crate::style::{Display, Overflow};

fn p_margins(s: &mut crate::style::ComputedStyle) {
    s.margin.top = px(16.0);
    s.margin.bottom = px(16.0);
}

#[test]
fn line_height_and_vertical_align_like_chrome() {
    let mut page = Page::new();
    let p = page.element(page.body, known::P, |s| {
        p_margins(s);
        s.inherited.line_height = LineHeight::Px(30.0);
    });
    let normal = page.text(p, "normal ");
    let big = page.element(p, known::SPAN, |s| s.inherited.font_size = 32.0);
    page.text(big, "big");
    page.text(p, " ");
    let sup = page.element(p, known::SPAN, |s| {
        s.inherited.font_size = 10.0;
        s.vertical_align = VerticalAlign::Super;
    });
    page.text(sup, "sup");
    page.text(p, " ");
    let sub = page.element(p, known::SUB, |s| {
        s.inherited.font_size = 16.0 / 1.2;
        s.vertical_align = VerticalAlign::Sub;
    });
    page.text(sub, "sub");
    page.text(p, " ");
    let mid = page.element(p, known::SPAN, |s| {
        s.inherited.font_size = 10.0;
        s.vertical_align = VerticalAlign::Middle;
    });
    page.text(mid, "mid");
    page.text(p, " ");
    let tall = page.element(p, known::SPAN, |s| {
        s.inherited.line_height = LineHeight::Px(60.0)
    });
    page.text(tall, "tall");
    let laid = lay_out(&page, 800.0);
    laid.assert_box(p, [8.0, 16.0, 784.0, 60.0]);
    laid.assert_lines(normal, &[[8.0, 38.0, 112.0, 16.0]]);
    laid.assert_box(big, [120.0, 25.0, 96.0, 32.0]);
    laid.assert_box(sup, [232.0, 36.67, 30.0, 10.0]);
    laid.assert_box(sub, [278.0, 44.19, 40.0, 14.0]);
    laid.assert_box(mid, [334.0, 39.59, 30.0, 10.0]);
    laid.assert_box(tall, [380.0, 38.0, 64.0, 16.0]);
}

#[test]
fn unitless_line_heights_floor_the_leading_and_accumulate_in_layout_units() {
    let mut page = Page::new();
    let p = page.element(page.body, known::P, |s| {
        p_margins(s);
        s.inherited.line_height = LineHeight::Number(1.2);
    });
    let first = page.text(p, "unitless");
    let br1 = page.element(p, known::BR, |_| {});
    let second = page.text(p, "second");
    let br2 = page.element(p, known::BR, |_| {});
    let br3 = page.element(p, known::BR, |_| {});
    let last = page.text(p, "after empty");
    let laid = lay_out(&page, 800.0);
    laid.assert_box(p, [8.0, 16.0, 784.0, 76.75]);
    laid.assert_lines(first, &[[8.0, 17.0, 128.0, 16.0]]);
    laid.assert_box(br1, [136.0, 17.0, 0.0, 16.0]);
    laid.assert_lines(second, &[[8.0, 36.19, 96.0, 16.0]]);
    laid.assert_box(br2, [104.0, 36.19, 0.0, 16.0]);
    laid.assert_box(br3, [8.0, 55.38, 0.0, 16.0]);
    laid.assert_lines(last, &[[8.0, 74.56, 176.0, 16.0]]);
}

#[test]
fn a_zero_line_height_makes_a_zero_high_line() {
    let mut page = Page::new();
    let p = page.element(page.body, known::P, |s| {
        p_margins(s);
        s.inherited.line_height = LineHeight::Px(0.0);
        s.inherited.font_size = 0.0;
    });
    let text = page.text(p, "invisible");
    let laid = lay_out(&page, 800.0);
    laid.assert_box(p, [8.0, 16.0, 784.0, 0.0]);
    laid.assert_lines(text, &[[8.0, 16.0, 0.0, 0.0]]);
}

#[test]
fn inline_blocks_align_by_every_vertical_align_value() {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, |s| s.width = px(500.0));
    let aligns = [
        (40.0, VerticalAlign::Baseline, [8.0, 18.0]),
        (20.0, VerticalAlign::Top, [48.0, 8.0]),
        (20.0, VerticalAlign::Middle, [88.0, 14.59]),
        (20.0, VerticalAlign::Bottom, [128.0, 38.0]),
        (20.0, VerticalAlign::TextTop, [168.0, 18.0]),
        (20.0, VerticalAlign::TextBottom, [208.0, 14.0]),
        (20.0, VerticalAlign::Px(10.0), [248.0, 8.0]),
        (20.0, VerticalAlign::Px(-10.0), [288.0, 28.0]),
    ];
    let mut spans = Vec::new();
    for (index, &(height, align, at)) in aligns.iter().enumerate() {
        let span = page.element(div, known::SPAN, |s| {
            s.display = Display::InlineBlock;
            s.width = px(40.0);
            s.height = px(height);
            s.vertical_align = align;
        });
        page.text(span, &(index + 1).to_string());
        spans.push((span, height, at));
    }
    let text = page.text(div, " text");
    let laid = lay_out(&page, 800.0);
    laid.assert_box(div, [8.0, 8.0, 500.0, 50.0]);
    for (span, height, [x, y]) in spans {
        laid.assert_box(span, [x, y, 40.0, height]);
    }
    laid.assert_lines(text, &[[328.0, 18.0, 80.0, 16.0]]);
}

#[test]
fn an_inline_block_without_lines_or_that_clips_sits_on_its_bottom_margin_edge() {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, |s| s.width = px(500.0));
    let x = page.text(div, "x");
    let empty = page.element(div, known::SPAN, |s| {
        s.display = Display::InlineBlock;
        s.width = px(30.0);
    });
    page.text(div, "y");
    let square = page.element(div, known::SPAN, |s| {
        s.display = Display::InlineBlock;
        s.width = px(30.0);
        s.height = px(30.0);
    });
    page.text(div, "z");
    let clipped = page.element(div, known::SPAN, |s| {
        s.display = Display::InlineBlock;
        s.overflow_x = Overflow::Hidden;
        s.overflow_y = Overflow::Hidden;
        s.width = px(30.0);
        s.height = px(30.0);
    });
    let clipped_text = page.text(clipped, "clipped baseline text");
    page.text(div, "w");
    let padded = page.element(div, known::SPAN, |s| {
        s.display = Display::InlineBlock;
        s.padding.top = crate::style::computed::LengthPercentage::px(10.0);
        s.padding.bottom = crate::style::computed::LengthPercentage::px(10.0);
    });
    page.text(padded, "pad");
    let laid = lay_out(&page, 800.0);
    laid.assert_box(div, [8.0, 8.0, 500.0, 43.0]);
    laid.assert_lines(x, &[[8.0, 25.0, 16.0, 16.0]]);
    laid.assert_box(empty, [24.0, 38.0, 30.0, 0.0]);
    laid.assert_box(square, [70.0, 8.0, 30.0, 30.0]);
    laid.assert_box(clipped, [116.0, 8.0, 30.0, 30.0]);
    laid.assert_lines(
        clipped_text,
        &[
            [116.0, 8.0, 112.0, 16.0],
            [116.0, 24.0, 128.0, 16.0],
            [116.0, 40.0, 64.0, 16.0],
        ],
    );
    laid.assert_box(padded, [162.0, 15.0, 48.0, 36.0]);
}

#[test]
fn inline_blocks_wrap_shrink_to_fit_and_align_by_their_last_line() {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, |s| s.width = px(400.0));
    let a = page.element(div, known::DIV, |s| {
        s.display = Display::InlineBlock;
        s.width = px(120.0);
        s.height = px(40.0);
    });
    page.text(a, "a");
    let b = page.element(div, known::DIV, |s| {
        s.display = Display::InlineBlock;
        s.width = px(120.0);
        s.padding = sides(crate::style::computed::LengthPercentage::px(10.0));
        s.vertical_align = VerticalAlign::Top;
    });
    page.text(b, "b");
    let br = page.element(b, known::BR, |_| {});
    page.text(b, "b");
    page.text(div, " ");
    let button = page.element(div, known::SPAN, |s| {
        s.display = Display::InlineBlock;
        s.padding.top = crate::style::computed::LengthPercentage::px(8.0);
        s.padding.bottom = crate::style::computed::LengthPercentage::px(8.0);
        s.padding.left = crate::style::computed::LengthPercentage::px(16.0);
        s.padding.right = crate::style::computed::LengthPercentage::px(16.0);
    });
    let link = page.element(button, known::A, |_| {});
    page.text(link, "button");
    let wraps = page.element(div, known::DIV, |s| {
        s.display = Display::InlineBlock;
        s.width = px(200.0);
    });
    let wraps_text = page.text(wraps, "wraps to the next line");
    let laid = lay_out(&page, 800.0);
    laid.assert_box(div, [8.0, 8.0, 400.0, 92.0]);
    laid.assert_box(a, [8.0, 8.0, 120.0, 40.0]);
    laid.assert_box(b, [128.0, 8.0, 140.0, 52.0]);
    laid.assert_box(br, [154.0, 18.0, 0.0, 16.0]);
    laid.assert_box(button, [8.0, 68.0, 128.0, 32.0]);
    laid.assert_box(link, [24.0, 76.0, 96.0, 16.0]);
    laid.assert_box(wraps, [136.0, 60.0, 200.0, 32.0]);
    laid.assert_lines(
        wraps_text,
        &[[136.0, 60.0, 192.0, 16.0], [136.0, 76.0, 144.0, 16.0]],
    );
}

#[test]
fn mixed_font_sizes_share_a_baseline() {
    let mut page = Page::new();
    let sizes = [10.0, 13.0, 16.0, 18.0, 24.0, 32.0, 48.0];
    let expected = [38.0, 36.0, 33.0, 32.0, 27.0, 20.0, 8.0];
    let mut fonts = Vec::new();
    for size in sizes {
        let font = page.element(page.body, known::FONT, |s| s.inherited.font_size = size);
        page.text(font, "1");
        fonts.push(font);
    }
    let br = page.element(page.body, known::BR, |_| {});
    let next = page.element(page.body, known::FONT, |s| s.inherited.font_size = 18.0);
    page.text(next, "+1");
    let laid = lay_out(&page, 800.0);
    let mut x = 8.0;
    for ((font, size), y) in fonts.into_iter().zip(sizes).zip(expected) {
        laid.assert_box(font, [x, y, size, size]);
        x += size;
    }
    laid.assert_box(br, [169.0, 33.0, 0.0, 16.0]);
    laid.assert_box(next, [8.0, 56.0, 36.0, 18.0]);
}

#[test]
fn images_sit_on_the_baseline_or_where_vertical_align_puts_them() {
    let mut page = Page::new();
    let p = page.element(page.body, known::P, p_margins);
    let text = page.text(p, "text ");
    let baseline = page.element_with(p, known::IMG, &[(known::SRC, IMAGE)], |s| {
        s.width = px(40.0);
        s.height = px(20.0);
    });
    page.text(p, " baseline ");
    let middle = page.element_with(p, known::IMG, &[(known::SRC, IMAGE)], |s| {
        s.width = px(30.0);
        s.height = px(50.0);
        s.vertical_align = VerticalAlign::Middle;
    });
    let after = page.text(p, " middle ");
    let top = page.element_with(p, known::IMG, &[(known::SRC, IMAGE)], |s| {
        s.width = px(10.0);
        s.height = px(10.0);
        s.vertical_align = VerticalAlign::Top;
    });
    let mut host = FixedHost {
        images: vec![(
            IMAGE,
            Size {
                width: 1.0,
                height: 1.0,
            },
        )],
        ..FixedHost::default()
    };
    let laid = lay_out_with(&page, 800.0, &mut host);
    laid.assert_box(p, [8.0, 16.0, 784.0, 50.0]);
    laid.assert_lines(text, &[[8.0, 34.41, 80.0, 16.0]]);
    laid.assert_box(baseline, [88.0, 27.41, 40.0, 20.0]);
    laid.assert_box(middle, [288.0, 16.0, 30.0, 50.0]);
    laid.assert_lines(after, &[[318.0, 34.41, 128.0, 16.0]]);
    laid.assert_box(top, [446.0, 16.0, 10.0, 10.0]);
}

/// An image alone on a line: the strut adds the descent below it in
/// standards mode; under the line-height quirk the line is the image.
#[test]
fn the_line_height_quirk_drops_the_strut_without_text() {
    let lay = |page: Page, div| {
        let mut host = FixedHost {
            images: vec![(
                IMAGE,
                Size {
                    width: 1.0,
                    height: 1.0,
                },
            )],
            ..FixedHost::default()
        };
        let laid = lay_out_with(&page, 800.0, &mut host);
        laid.height(div)
    };
    for (quirks, text, expected) in [(false, "", 33.0), (true, "", 30.0), (true, "x", 33.0)] {
        let mut page = if quirks {
            Page::new().quirks()
        } else {
            Page::new()
        };
        let div = page.element(page.body, known::DIV, |_| {});
        let link = page.element(div, known::A, |_| {});
        page.element_with(link, known::IMG, &[(known::SRC, IMAGE)], |s| {
            s.width = px(30.0);
            s.height = px(30.0);
        });
        if !text.is_empty() {
            page.text(div, text);
        }
        assert_eq!(
            lay(page, div),
            Some(expected),
            "quirks {quirks}, text {text:?}"
        );
    }
}

#[test]
fn breaks_end_lines_and_empty_lines_keep_the_strut() {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, |s| s.width = px(300.0));
    let a = page.text(div, "a");
    let br1 = page.element(div, known::BR, |_| {});
    let b = page.text(div, "b");
    page.element(div, known::BR, |_| {});
    let br3 = page.element(div, known::BR, |_| {});
    let c = page.text(div, "c");
    let small = page.element(page.body, known::DIV, |s| {
        s.width = px(300.0);
        s.inherited.line_height = LineHeight::Px(30.0);
        s.inherited.font_size = 10.0;
    });
    let line = page.element(small, known::SPAN, |_| {});
    page.text(line, "line");
    let br4 = page.element(small, known::BR, |_| {});
    let big = page.element(small, known::SPAN, |s| s.inherited.font_size = 30.0);
    page.text(big, "big");
    let br5 = page.element(small, known::BR, |_| {});
    let laid = lay_out(&page, 800.0);
    laid.assert_lines(a, &[[8.0, 8.0, 16.0, 16.0]]);
    laid.assert_box(br1, [24.0, 8.0, 0.0, 16.0]);
    laid.assert_lines(b, &[[8.0, 24.0, 16.0, 16.0]]);
    laid.assert_box(br3, [8.0, 40.0, 0.0, 16.0]);
    laid.assert_lines(c, &[[8.0, 56.0, 16.0, 16.0]]);
    laid.assert_box(div, [8.0, 8.0, 300.0, 64.0]);
    laid.assert_box(small, [8.0, 72.0, 300.0, 66.0]);
    laid.assert_box(line, [8.0, 82.0, 40.0, 10.0]);
    laid.assert_box(br4, [48.0, 82.0, 0.0, 10.0]);
    laid.assert_box(big, [8.0, 102.0, 90.0, 30.0]);
    laid.assert_box(br5, [98.0, 118.0, 0.0, 10.0]);
}

/// A float too wide for what is left of its line goes below it, once, even
/// when the line breaks before it and the breaker passes it again.
#[test]
fn a_float_that_does_not_fit_goes_below_its_line_once() {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, |s| s.width = px(400.0));
    page.text(div, "aaaaaaaaaaaaaaaaaaaaaa ");
    let img = page.element_with(div, known::IMG, &[(known::SRC, IMAGE)], |s| {
        s.width = px(30.0);
        s.height = px(30.0);
        s.margin.left = px(20.0);
        s.margin.right = px(20.0);
        s.float = crate::style::Float::Right;
    });
    let right = page.text(div, " right");
    let mut host = FixedHost {
        images: vec![(
            IMAGE,
            Size {
                width: 1.0,
                height: 1.0,
            },
        )],
        ..FixedHost::default()
    };
    let laid = lay_out_with(&page, 800.0, &mut host);
    laid.assert_box(img, [358.0, 24.0, 30.0, 30.0]);
    laid.assert_lines(right, &[[8.0, 24.0, 80.0, 16.0]]);
}

/// `inline-br-line-height-quirks`: a `<br>` after content in a child box
/// adds no strut and is 0×0 on the baseline; alone it keeps its own.
#[test]
fn quirks_br_after_child_content_is_bare() {
    let mut page = Page::new().quirks();
    let div = page.element(page.body, known::DIV, |s| {
        s.width = px(300.0);
        s.inherited.font_size = 14.0;
    });
    let span = page.element(div, known::SPAN, |s| s.inherited.font_size = 11.0);
    page.text(span, "aa");
    let bare = page.element(div, known::BR, |_| {});
    let alone = page.element(div, known::BR, |_| {});
    let laid = lay_out(&page, 800.0);
    laid.assert_box(bare, [30.0, 17.0, 0.0, 0.0]);
    laid.assert_box(alone, [8.0, 19.0, 0.0, 14.0]);
    laid.assert_box(div, [8.0, 8.0, 300.0, 25.0]);
}

/// `table-empty-cells`: an empty inline alone in its block is 0×0 at the
/// line top, whatever its font, vertical padding or `vertical-align`.
#[test]
fn empty_inline_boxes_on_an_empty_line_are_bare() {
    let mut page = Page::new().quirks();
    let div = page.element(page.body, known::DIV, |_| {});
    let big = page.element(div, known::SPAN, |s| s.inherited.font_size = 40.0);
    let padded = page.element(page.body, known::DIV, |_| {});
    let tall = page.element(padded, known::SPAN, |s| {
        s.padding.top = crate::style::computed::LengthPercentage::px(10.0);
        s.vertical_align = VerticalAlign::Px(20.0);
    });
    let laid = lay_out(&page, 800.0);
    laid.assert_box(big, [8.0, 8.0, 0.0, 0.0]);
    laid.assert_box(tall, [8.0, -12.0, 0.0, 0.0]);
}
