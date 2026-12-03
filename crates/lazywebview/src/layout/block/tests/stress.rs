//! Stress: many siblings in linear time, nesting past `MAX_BOX_DEPTH`,
//! and sizes from a hostile page. Deep cases run on a thread with
//! `RENDER_STACK_BYTES` of stack, as a host runs `render`.

use crate::dom::known;
use crate::layout::block::fixture::{Page, on_render_stack, percent, px, sides};
use crate::layout::fragment::Visit;
use crate::limits::{MAX_BOX_DEPTH, MAX_COORDINATE};
use crate::style::computed::{LengthAuto, LengthPercentage, MaxSize};
use crate::style::{Float, Overflow};

#[test]
fn ten_thousand_siblings_stack_in_one_pass() {
    const SIBLINGS: usize = 10_000;
    let mut page = Page::new();
    let body = page.body;
    let mut last = body;
    for _ in 0..SIBLINGS {
        last = page.element(body, known::DIV, |s| {
            s.height = px(1.0);
            s.margin = sides(px(1.0));
        });
        page.text(body, "\n");
    }
    let laid = page.lay_out(800.0);
    // Margins of 1 collapse between siblings and into body's 8.
    let height = (2 * SIBLINGS - 1) as f32;
    laid.assert_box(body, [8.0, 8.0, 784.0, height]);
    laid.assert_box(last, [9.0, 8.0 + height - 1.0, 782.0, 1.0]);
    // One fragment per box: nothing was laid out twice.
    let walked = laid
        .fragments
        .walk()
        .filter(|v| matches!(v, Visit::Enter(..)))
        .count();
    assert_eq!(walked, laid.fragments.len());
}

#[test]
fn nesting_past_the_box_depth_limit_is_cut_not_overflowed() {
    on_render_stack(|| {
        for formatting_contexts in [false, true] {
            let mut page = Page::new();
            let mut parent = page.body;
            let mut nodes = Vec::new();
            for level in 0..MAX_BOX_DEPTH * 2 {
                parent = page.element(parent, known::DIV, |s| {
                    s.margin = sides(px(1.0));
                    if level % 3 == 0 {
                        s.padding.top = LengthPercentage::px(1.0);
                    }
                    if formatting_contexts {
                        s.overflow_x = Overflow::Hidden;
                        s.overflow_y = Overflow::Hidden;
                    }
                });
                nodes.push(parent);
            }
            let laid = page.lay_out(800.0);
            let boxed = nodes.iter().filter(|&&n| laid.rect(n).is_some()).count();
            assert_eq!(boxed, MAX_BOX_DEPTH - 2, "html and body take two levels");
            let html = laid.rect(page.html).unwrap_or_default();
            assert!(html.iter().all(|v| v.is_finite()));
        }
    });
}

#[test]
fn hostile_sizes_stay_finite() {
    on_render_stack(|| {
        let mut page = Page::new();
        let body = page.body;
        let huge = LengthPercentage {
            px: 1e30,
            percent: 1e30,
        };
        let wild = page.element(body, known::DIV, |s| {
            s.width = LengthAuto::Length(huge);
            s.margin.left = px(-1e30);
            s.padding = sides(huge);
            s.border_width = sides(f32::INFINITY);
            s.min_height = px(f32::NAN);
            s.max_height = MaxSize::Length(LengthPercentage::px(f32::NEG_INFINITY));
        });
        let inner = page.element(wild, known::DIV, |s| {
            s.height = percent(f32::NAN);
            s.margin = sides(px(f32::MAX));
        });
        page.element(inner, known::DIV, |s| {
            s.float = Float::Left;
            s.width = px(f32::MAX);
            s.height = px(f32::MAX);
        });
        for _ in 0..50 {
            page.element(body, known::DIV, |s| s.height = px(MAX_COORDINATE));
        }
        let laid = page.lay_out(800.0);
        for visit in laid.fragments.walk() {
            let Visit::Enter(id, origin) = visit else {
                continue;
            };
            let Some(fragment) = laid.fragments.get(id) else {
                continue;
            };
            let size = fragment.size;
            assert!(origin.x.is_finite() && origin.y.is_finite());
            assert!(size.width.is_finite() && size.width >= 0.0);
            assert!(size.height.is_finite() && size.height >= 0.0);
        }
    });
}
