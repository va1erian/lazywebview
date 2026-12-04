//! Margin collapsing cases beyond the micro-fixtures (CSS 2.1 §8.3.1).

use crate::dom::{NodeId, known};
use crate::geom::Edges;
use crate::layout::block::cell_content_height;
use crate::layout::block::fixture::{Page, TestHost, box_of, px, sides};
use crate::layout::block::flow::leading_margins;
use crate::layout::context::{Sizing, Space};
use crate::style::computed::{LengthAuto, LengthPercentage};
use crate::style::{Display, Overflow};

fn vertical(top: f32, bottom: f32) -> Edges<LengthAuto> {
    Edges {
        top: px(top),
        right: px(0.0),
        bottom: px(bottom),
        left: px(0.0),
    }
}

/// A page whose body has no margin.
fn page() -> Page {
    let mut page = Page::new();
    let body = page.body;
    page.restyle(body, |s| s.margin = sides(px(0.0)));
    page
}

fn block(page: &mut Page, parent: NodeId, top: f32, bottom: f32, height: f32) -> NodeId {
    page.element(parent, known::DIV, |s| {
        s.margin = vertical(top, bottom);
        s.height = px(height);
    })
}

#[test]
fn an_empty_block_collapses_through_and_sits_below_the_margin_above_it() {
    let mut page = page();
    let body = page.body;
    let first = block(&mut page, body, 0.0, 0.0, 16.0);
    let empty = page.element(body, known::DIV, |s| s.margin = vertical(10.0, 20.0));
    let next = block(&mut page, body, 5.0, 0.0, 16.0);
    let laid = page.lay_out(800.0);
    laid.assert_box(first, [0.0, 0.0, 800.0, 16.0]);
    laid.assert_box(empty, [0.0, 26.0, 800.0, 0.0]);
    laid.assert_box(next, [0.0, 36.0, 800.0, 16.0]);
}

#[test]
fn a_last_childs_margin_leaves_through_its_parents_bottom() {
    let mut page = page();
    let body = page.body;
    let outer = page.element(body, known::DIV, |_| {});
    block(&mut page, outer, 0.0, 30.0, 16.0);
    let next = block(&mut page, body, 10.0, 0.0, 16.0);
    let laid = page.lay_out(800.0);
    laid.assert_box(outer, [0.0, 0.0, 800.0, 16.0]);
    laid.assert_box(next, [0.0, 46.0, 800.0, 16.0]);
    laid.assert_box(page.html, [0.0, 0.0, 800.0, 62.0]);
}

#[test]
fn a_bottom_border_or_a_min_height_keeps_the_margin_inside() {
    let mut page = page();
    let body = page.body;
    let bordered = page.element(body, known::DIV, |s| s.border_width.bottom = 1.0);
    block(&mut page, bordered, 0.0, 30.0, 16.0);
    let tall = page.element(body, known::DIV, |s| s.min_height = px(100.0));
    block(&mut page, tall, 0.0, 30.0, 16.0);
    let next = block(&mut page, body, 10.0, 0.0, 16.0);
    let laid = page.lay_out(800.0);
    laid.assert_box(bordered, [0.0, 0.0, 800.0, 47.0]);
    laid.assert_box(tall, [0.0, 47.0, 800.0, 100.0]);
    laid.assert_box(next, [0.0, 157.0, 800.0, 16.0]);
}

#[test]
fn a_formatting_context_root_keeps_its_childrens_margins() {
    let mut page = page();
    let body = page.body;
    let root = page.element(body, known::DIV, |s| {
        s.overflow_x = Overflow::Hidden;
        s.overflow_y = Overflow::Hidden;
        s.margin = vertical(4.0, 0.0);
    });
    let inner = block(&mut page, root, 20.0, 20.0, 16.0);
    let laid = page.lay_out(800.0);
    laid.assert_box(root, [0.0, 4.0, 800.0, 56.0]);
    laid.assert_box(inner, [0.0, 24.0, 800.0, 16.0]);
}

#[test]
fn negative_margins_subtract_from_the_largest_positive_one() {
    let mut page = page();
    let body = page.body;
    block(&mut page, body, 0.0, 30.0, 16.0);
    let wrapper = page.element(body, known::DIV, |s| s.margin = vertical(-5.0, 0.0));
    let inner = block(&mut page, wrapper, -20.0, 0.0, 16.0);
    let laid = page.lay_out(800.0);
    // max(30) + min(-5, -20) = 10.
    laid.assert_box(wrapper, [0.0, 26.0, 800.0, 16.0]);
    laid.assert_box(inner, [0.0, 26.0, 800.0, 16.0]);
}

#[test]
fn floats_among_blocks_stay_inside_their_containing_block() {
    let mut page = Page::new();
    let body = page.body;
    let left = page.element(body, known::DIV, |s| {
        s.float = crate::style::Float::Left;
        s.width = px(50.0);
        s.height = px(10.0);
    });
    let centred = page.element(body, known::DIV, |s| {
        s.width = px(600.0);
        s.margin.left = LengthAuto::Auto;
        s.margin.right = LengthAuto::Auto;
    });
    let right = page.element(centred, known::DIV, |s| {
        s.float = crate::style::Float::Right;
        s.width = px(50.0);
        s.height = px(10.0);
    });
    let laid = page.lay_out(800.0);
    laid.assert_box(left, [8.0, 8.0, 50.0, 10.0]);
    laid.assert_box(right, [650.0, 8.0, 50.0, 10.0]);
}

#[test]
fn a_container_wider_than_the_root_does_not_narrow_its_formatting_contexts() {
    let mut page = Page::new();
    let body = page.body;
    let wide = page.element(body, known::DIV, |s| s.width = px(600.0));
    let clipped = page.element(wide, known::DIV, |s| {
        s.overflow_x = Overflow::Hidden;
        s.overflow_y = Overflow::Hidden;
        s.height = px(16.0);
    });
    let laid = page.lay_out(480.0);
    laid.assert_box(clipped, [8.0, 8.0, 600.0, 16.0]);
}

/// Clearance compares the floats with where a cleared box would be with
/// every margin that collapses into its top, its descendants' included.
#[test]
fn margins_collapsing_into_an_open_top_are_found_without_layout() {
    let mut page = page();
    let body = page.body;
    let open = page.element(body, known::DIV, |_| {});
    let middle = block(&mut page, open, 30.0, 0.0, 16.0);
    page.restyle(middle, |s| s.height = LengthAuto::Auto);
    block(&mut page, middle, 50.0, 0.0, 16.0);
    let padded = page.element(body, known::DIV, |s| {
        s.padding.top = crate::style::computed::LengthPercentage::px(1.0);
    });
    block(&mut page, padded, 40.0, 0.0, 16.0);
    let margins = page.with_context(&mut TestHost::default(), |cx| {
        [open, padded].map(|node| leading_margins(cx, box_of(cx.boxes, node), 800.0).resolve())
    });
    assert_eq!(margins, [50.0, 0.0]);
}

#[test]
fn a_cells_content_height_counts_the_margins_that_collapse_through_its_child() {
    let mut page = page();
    let body = page.body;
    let table = page.element(body, known::TABLE, |s| s.display = Display::Table);
    let row = page.element(table, known::TR, |s| s.display = Display::TableRow);
    let cell = page.element(row, known::TD, |s| {
        s.display = Display::TableCell;
        s.padding = sides(LengthPercentage::px(1.0));
    });
    let wrapper = page.element(cell, known::DIV, |_| {});
    block(&mut page, wrapper, 20.0, 30.0, 16.0);
    let measured = page.with_context(&mut TestHost::default(), |cx| {
        let laid = cx.layout(
            box_of(cx.boxes, cell),
            Space {
                containing_width: 100.0,
                available_width: 100.0,
                containing_height: Some(120.0),
                sizing: Sizing::Exact(100.0),
            },
        );
        (laid.size.height, cell_content_height(cx, laid.fragment))
    });
    assert_eq!(measured, (120.0, Some(68.0)), "1 + 20 + 16 + 30 + 1");
}
