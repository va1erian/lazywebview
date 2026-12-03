//! The micro-fixtures' block structures, built by hand, against Chrome's
//! boxes in `corpus/micro/ref/<name>.<width>.fixed.json`. Where Chrome has
//! one line of text a leaf block has `height: 16px` (see `fixture.rs`).

use crate::dom::known;
use crate::geom::Edges;
use crate::layout::block::fixture::{Page, percent, px, sides};
use crate::style::computed::{LengthAuto, LengthPercentage, MaxSize};
use crate::style::{BoxSizing, Display, Overflow, Visibility};

fn vertical(top: f32, bottom: f32) -> Edges<LengthAuto> {
    Edges {
        top: px(top),
        right: px(0.0),
        bottom: px(bottom),
        left: px(0.0),
    }
}

/// A `p` with one line of text (16 px high, see `fixture.rs`).
fn line(
    page: &mut Page,
    parent: crate::dom::NodeId,
    margin: Edges<LengthAuto>,
) -> crate::dom::NodeId {
    let p = page.element(parent, known::P, |s| {
        s.margin = margin;
        s.height = px(16.0);
    });
    page.text(p, "text");
    p
}

/// `block-margin-collapse`: siblings, parent and first/last child, a
/// padding that stops only the top collapse, a negative margin, and the
/// root containing its children's margins.
#[test]
fn block_margin_collapse() {
    let mut page = Page::new();
    let body = page.body;
    page.restyle(body, |s| s.margin = sides(px(0.0)));
    let outer = page.element(body, known::DIV, |s| s.margin = vertical(20.0, 20.0));
    let first = line(&mut page, outer, vertical(30.0, 30.0));
    let second = line(&mut page, outer, vertical(10.0, 40.0));
    let padded = page.element(body, known::DIV, |s| {
        s.margin = vertical(25.0, 0.0);
        s.padding.top = LengthPercentage::px(1.0);
    });
    let inner = line(&mut page, padded, vertical(15.0, 15.0));
    let negative = line(&mut page, body, vertical(-10.0, 0.0));
    page.text(body, "\n");

    let laid = page.lay_out(800.0);
    laid.assert_box(page.html, [0.0, 0.0, 800.0, 185.0]);
    laid.assert_box(body, [0.0, 30.0, 800.0, 155.0]);
    laid.assert_box(outer, [0.0, 30.0, 800.0, 62.0]);
    laid.assert_box(first, [0.0, 30.0, 800.0, 16.0]);
    laid.assert_box(second, [0.0, 76.0, 800.0, 16.0]);
    laid.assert_box(padded, [0.0, 132.0, 800.0, 32.0]);
    laid.assert_box(inner, [0.0, 148.0, 800.0, 16.0]);
    laid.assert_box(negative, [0.0, 169.0, 800.0, 16.0]);
}

/// `block-width-auto-margins` at both widths: centring, one auto margin
/// after `max-width`, `min-width` beating the container under
/// `box-sizing: border-box`, and a content-box percentage.
#[test]
fn block_width_auto_margins() {
    let mut page = Page::new();
    let body = page.body;
    let centred = page.element(body, known::DIV, |s| {
        s.width = px(300.0);
        s.margin.left = LengthAuto::Auto;
        s.margin.right = LengthAuto::Auto;
        s.height = px(16.0);
    });
    let right = page.element(body, known::DIV, |s| {
        s.max_width = MaxSize::Length(LengthPercentage::px(200.0));
        s.margin.left = LengthAuto::Auto;
        s.height = px(16.0);
    });
    let bordered = |s: &mut crate::style::ComputedStyle| {
        s.padding = sides(LengthPercentage::px(10.0));
        s.border_width = sides(5.0);
    };
    let border_box = page.element(body, known::DIV, |s| {
        s.width = percent(90.0);
        s.min_width = px(500.0);
        s.max_width = MaxSize::Length(LengthPercentage::px(600.0));
        s.box_sizing = BoxSizing::BorderBox;
        bordered(s);
    });
    page.element(border_box, known::DIV, |s| s.height = px(16.0));
    let content_box = page.element(body, known::DIV, |s| {
        s.width = percent(50.0);
        bordered(s);
    });
    page.element(content_box, known::DIV, |s| s.height = px(16.0));
    page.text(body, "\n");

    let laid = page.lay_out(800.0);
    laid.assert_box(page.html, [0.0, 0.0, 800.0, 140.0]);
    laid.assert_box(body, [8.0, 8.0, 784.0, 124.0]);
    laid.assert_box(centred, [250.0, 8.0, 300.0, 16.0]);
    laid.assert_box(right, [592.0, 24.0, 200.0, 16.0]);
    laid.assert_box(border_box, [8.0, 40.0, 600.0, 46.0]);
    laid.assert_box(content_box, [8.0, 86.0, 422.0, 46.0]);

    let narrow = page.lay_out(480.0);
    narrow.assert_box(body, [8.0, 8.0, 464.0, 124.0]);
    narrow.assert_box(centred, [90.0, 8.0, 300.0, 16.0]);
    narrow.assert_box(right, [272.0, 24.0, 200.0, 16.0]);
    narrow.assert_box(border_box, [8.0, 40.0, 500.0, 46.0]);
    narrow.assert_box(content_box, [8.0, 86.0, 262.0, 46.0]);
}

/// `block-height-overflow`: a fixed height with `overflow: hidden` (a
/// formatting context root), `min-height` beating the content, `display:
/// none`, `visibility: hidden` taking room, and the root's height taking
/// the last child's margin that collapsed through `body`.
#[test]
fn block_height_overflow() {
    let mut page = Page::new();
    let body = page.body;
    let clipped = page.element(body, known::DIV, |s| {
        s.height = px(40.0);
        s.overflow_x = Overflow::Hidden;
        s.overflow_y = Overflow::Hidden;
    });
    for _ in 0..3 {
        page.element(clipped, known::DIV, |s| s.height = px(16.0));
    }
    let tall = page.element(body, known::DIV, |s| {
        s.min_height = px(50.0);
        s.max_height = MaxSize::Length(LengthPercentage::px(60.0));
    });
    page.element(tall, known::DIV, |s| s.height = px(16.0));
    let gone = page.element(body, known::DIV, |s| s.display = Display::None);
    page.text(gone, "gone");
    let hidden = page.element(body, known::DIV, |s| {
        s.inherited.visibility = Visibility::Hidden;
        s.height = px(16.0);
    });
    let end = line(&mut page, body, vertical(16.0, 16.0));
    page.text(body, "\n");

    let laid = page.lay_out(800.0);
    laid.assert_box(page.html, [0.0, 0.0, 800.0, 162.0]);
    laid.assert_box(body, [8.0, 8.0, 784.0, 138.0]);
    laid.assert_box(clipped, [8.0, 8.0, 784.0, 40.0]);
    laid.assert_box(tall, [8.0, 48.0, 784.0, 50.0]);
    assert_eq!(laid.rect(gone), None);
    laid.assert_box(hidden, [8.0, 98.0, 784.0, 16.0]);
    laid.assert_box(end, [8.0, 130.0, 784.0, 16.0]);
}

/// `parse-quirks-no-doctype`: in quirks mode `html` and `body` fill the
/// viewport, and a percentage height resolves against `body`'s.
#[test]
fn quirks_mode_fills_the_viewport() {
    let mut page = Page::new().quirks();
    let body = page.body;
    let half = page.element(body, known::DIV, |s| s.height = percent(50.0));
    let laid = page.lay_out(800.0);
    laid.assert_box(page.html, [0.0, 0.0, 800.0, 800.0]);
    laid.assert_box(body, [8.0, 8.0, 784.0, 784.0]);
    laid.assert_box(half, [8.0, 8.0, 784.0, 392.0]);

    let mut standards = Page::new();
    let body = standards.body;
    let auto = standards.element(body, known::DIV, |s| s.height = percent(50.0));
    let laid = standards.lay_out(800.0);
    laid.assert_box(body, [8.0, 8.0, 784.0, 0.0]);
    laid.assert_box(auto, [8.0, 8.0, 784.0, 0.0]);
}

/// `css-html-attributes`, `table-align-nested-quirks`: a block with both
/// margins set is still centred by a `-webkit-center` parent (`<center>`,
/// `align=center`), and `hr`'s auto margins centre its 50 % width.
#[test]
fn webkit_center_centres_blocks_with_fixed_margins() {
    let mut page = Page::new();
    let body = page.body;
    let center = page.element(body, known::CENTER, |s| {
        s.inherited.text_align = crate::style::TextAlign::WebkitCenter;
    });
    let inner = page.element(center, known::DIV, |s| {
        s.width = px(300.0);
        s.height = px(16.0);
    });
    let hr = page.element(body, known::HR, |s| {
        s.width = percent(50.0);
        s.height = px(2.0);
        s.border_width = sides(1.0);
        s.margin = Edges {
            top: px(8.0),
            right: LengthAuto::Auto,
            bottom: px(8.0),
            left: LengthAuto::Auto,
        };
    });
    let laid = page.lay_out(800.0);
    laid.assert_box(inner, [250.0, 8.0, 300.0, 16.0]);
    laid.assert_box(hr, [203.0, 32.0, 394.0, 4.0]);
}
