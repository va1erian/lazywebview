//! Out-of-flow boxes on hostile pages: nesting past `MAX_BOX_DEPTH`, many
//! siblings in one containing block, and insets that are not numbers.

use crate::dom::known;
use crate::layout::block::fixture::{Page, on_render_stack, percent, px};
use crate::layout::fragment::Visit;
use crate::limits::MAX_BOX_DEPTH;
use crate::style::Position;
use crate::style::computed::{LengthAuto, LengthPercentage};

#[test]
fn nested_containing_blocks_each_place_their_own() {
    on_render_stack(|| {
        let mut page = Page::new();
        let mut parent = page.body;
        let mut levels = Vec::new();
        for _ in 0..MAX_BOX_DEPTH * 2 {
            let absolute = page.element(parent, known::DIV, |s| {
                s.position = Position::Absolute;
                s.inset.left = px(3.0);
                s.inset.top = px(4.0);
                s.width = px(10.0);
                s.height = px(10.0);
            });
            let fixed = page.element(parent, known::DIV, |s| {
                s.position = Position::Fixed;
                s.inset.right = px(5.0);
                s.inset.bottom = px(6.0);
                s.width = px(10.0);
                s.height = px(10.0);
            });
            // A box that does not move its children out of their
            // containing block's corner keeps the arithmetic exact.
            parent = page.element(parent, known::DIV, |s| s.position = Position::Relative);
            levels.push((absolute, fixed));
        }
        let laid = page.lay_out(800.0);
        let mut placed = 0;
        for (level, &(absolute, fixed)) in levels.iter().enumerate() {
            let (Some(a), Some(f)) = (laid.rect(absolute), laid.rect(fixed)) else {
                continue;
            };
            placed += 1;
            // Every containing block's corner is body's content box.
            let corner = if level == 0 { 0.0 } else { 8.0 };
            assert_eq!(a, [corner + 3.0, corner + 4.0, 10.0, 10.0], "level {level}");
            assert_eq!(f, [785.0, 784.0, 10.0, 10.0], "level {level}");
        }
        assert!(placed > MAX_BOX_DEPTH / 2, "{placed}");
        // Each box laid out once, plus an anchor and a re-pushed parent.
        let nodes = page.document.len();
        assert!(laid.fragments.len() < 4 * nodes, "{}", laid.fragments.len());
    });
}

#[test]
fn ten_thousand_absolute_siblings_are_placed_in_one_pass() {
    const SIBLINGS: usize = 10_000;
    let mut page = Page::new();
    let block = page.element(page.body, known::DIV, |s| {
        s.position = Position::Relative;
        s.height = px(20.0);
    });
    let mut last = block;
    for index in 0..SIBLINGS {
        let wrapper = page.element(block, known::DIV, |_| {});
        last = page.element(wrapper, known::DIV, |s| {
            s.position = Position::Absolute;
            s.inset.top = px(index as f32);
            s.inset.bottom = px(0.0);
        });
    }
    let laid = page.lay_out(800.0);
    let top = SIBLINGS as f32 - 1.0;
    // Stretched between its insets in a 20 px block: no room left.
    laid.assert_box(last, [8.0, 8.0 + top, 0.0, 0.0]);
    let entered = laid
        .fragments
        .walk()
        .filter(|v| matches!(v, Visit::Enter(..)))
        .count();
    assert!(
        laid.fragments.len() < 4 * entered,
        "{}",
        laid.fragments.len()
    );
}

#[test]
fn hostile_insets_stay_finite() {
    on_render_stack(|| {
        let mut page = Page::new();
        let wild = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX, -1e30];
        let mut parent = page.body;
        for (index, &value) in wild.iter().enumerate() {
            parent = page.element(parent, known::DIV, |s| {
                s.position = Position::Relative;
                s.height = percent(value);
            });
            for position in [Position::Absolute, Position::Fixed] {
                page.element(parent, known::DIV, |s| {
                    s.position = position;
                    s.inset.top = px(value);
                    s.inset.bottom = LengthAuto::Length(LengthPercentage {
                        px: value,
                        percent: value,
                    });
                    s.inset.left = percent(value);
                    s.inset.right = px(-value);
                    s.margin.top = px(value);
                    s.width = px(index as f32);
                });
            }
        }
        let laid = page.lay_out(800.0);
        for visit in laid.fragments.walk() {
            let Visit::Enter(id, origin) = visit else {
                continue;
            };
            let Some(fragment) = laid.fragments.get(id) else {
                continue;
            };
            assert!(origin.x.is_finite() && origin.y.is_finite());
            assert!(fragment.size.width.is_finite() && fragment.size.height.is_finite());
        }
    });
}

#[test]
fn a_fixed_box_inside_a_box_the_viewport_places_is_placed() {
    let mut page = Page::new();
    let outer = page.element(page.body, known::DIV, |s| {
        s.position = Position::Absolute;
        s.inset.top = px(100.0);
        s.inset.left = px(10.0);
        s.height = px(10.0);
    });
    let middle = page.element(outer, known::DIV, |s| {
        s.position = Position::Fixed;
        s.inset.top = px(300.0);
        s.inset.left = px(300.0);
        s.height = px(10.0);
    });
    let inner = page.element(middle, known::DIV, |s| {
        s.position = Position::Fixed;
        s.inset.top = px(400.0);
        s.inset.left = px(20.0);
        s.width = px(5.0);
        s.height = px(5.0);
    });
    let laid = page.lay_out(800.0);
    laid.assert_box(inner, [20.0, 400.0, 5.0, 5.0]);
    assert_eq!(
        laid.rect(middle).map(|r| [r[0], r[1]]),
        Some([300.0, 300.0])
    );
}

#[test]
fn a_box_placed_further_up_keeps_its_place_in_tree_order() {
    let mut page = Page::new();
    let block = page.element(page.body, known::DIV, |s| s.position = Position::Relative);
    let wrapper = page.element(block, known::DIV, |_| {});
    let absolute = page.element(wrapper, known::DIV, |s| {
        s.position = Position::Absolute;
        s.inset.top = px(0.0);
        s.width = px(50.0);
        s.height = px(50.0);
    });
    let relative = page.element(wrapper, known::DIV, |s| {
        s.position = Position::Relative;
        s.height = px(50.0);
    });
    let laid = page.lay_out(800.0);
    laid.assert_box(absolute, [8.0, 8.0, 50.0, 50.0]);
    let order: Vec<_> = laid
        .fragments
        .walk()
        .filter_map(|visit| match visit {
            Visit::Enter(id, _) => laid.fragments.get(id).and_then(|f| f.node),
            Visit::Leave(_) => None,
        })
        .filter(|&node| node == absolute || node == relative)
        .collect();
    assert_eq!(order, [absolute, relative]);
}
