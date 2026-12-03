//! Hostile and huge inputs: linear time, no recursion, nothing non-finite.

use std::time::{Duration, Instant};

use super::support::{TestPage, at};
use crate::display_list::{DisplayList, Item};
use crate::geom::{Color, Edges};
use crate::layout::fragment::{BoxEdges, FragmentId};
use crate::style::computed::LengthPercentage;
use crate::style::{Float, LineStyle, Overflow};

const RED: Color = Color {
    r: 255,
    g: 0,
    b: 0,
    a: 255,
};

/// Blocks, each holding one line of one text fragment: three fragments per
/// block, and `blocks` of them in a root.
fn wide_page(blocks: usize) -> (TestPage, FragmentId) {
    let mut page = TestPage::new();
    let red = page.style(|s| s.background_color = RED);
    let plain = page.style(|_| {});
    let mut kids = Vec::with_capacity(blocks);
    for row in 0..blocks {
        let text = page.text(plain, "x");
        let line = page.line(plain, 16.0, false, &[at(0.0, 0.0, text)]);
        let block = page.boxed(None, red, (100.0, 16.0), &[at(0.0, 0.0, line)]);
        kids.push(at(0.0, 16.0 * row as f32, block));
    }
    let root = page.boxed(None, plain, (100.0, 16.0 * blocks as f32), &kids);
    (page, root)
}

fn time(blocks: usize) -> Duration {
    let (mut page, root) = wide_page(blocks);
    let start = Instant::now();
    let list = page.list(root);
    let elapsed = start.elapsed();
    assert_eq!(list.items().len(), 2 * blocks);
    elapsed
}

fn assert_finite(list: &DisplayList) {
    for item in list.items() {
        if let Some(rect) = item.bounds() {
            let values = [rect.x, rect.y, rect.width, rect.height];
            assert!(values.iter().all(|v| v.is_finite()), "{item:?}");
            assert!(rect.width >= 0.0 && rect.height >= 0.0, "{item:?}");
        }
        if let Item::Border { radii, widths, .. } = item {
            let all = radii.iter().flat_map(|r| [r.width, r.height]).chain([
                widths.top,
                widths.right,
                widths.bottom,
                widths.left,
            ]);
            assert!(
                all.into_iter().all(|v| v.is_finite() && v >= 0.0),
                "{item:?}"
            );
        }
    }
}

#[test]
fn fifty_thousand_fragments_paint_in_linear_time() {
    // 16,667 blocks are 50,001 fragments. Work per fragment is constant, so
    // four times the page takes about four times as long; a quadratic pass
    // would take sixteen times. The bound is loose because tests run
    // unoptimised on shared machines, and the best of three is compared.
    let best = |blocks: usize| (0..3).map(|_| time(blocks)).min().unwrap_or_default();
    let small = best(16_667);
    let large = best(66_668);
    let floor = Duration::from_millis(1);
    assert!(
        large < small.max(floor) * 10,
        "50k fragments took {small:?}, 200k took {large:?}"
    );
}

#[test]
fn a_very_deep_chain_of_boxes_paints_without_recursion() {
    let mut page = TestPage::new();
    let red = page.style(|s| s.background_color = RED);
    let mut inner = page.boxed(None, red, (10.0, 10.0), &[]);
    for _ in 0..50_000 {
        inner = page.boxed(None, red, (10.0, 10.0), &[at(0.0, 0.0, inner)]);
    }
    let list = page.list(inner);
    // The root's background is the canvas's, the rest are boxes.
    assert_eq!(list.items().len(), 50_001);
}

#[test]
fn a_very_deep_chain_of_floats_and_inline_blocks_stays_bounded_and_balanced() {
    let mut page = TestPage::new();
    let float = page.style(|s| {
        s.float = Float::Left;
        s.background_color = RED;
        s.overflow_x = Overflow::Hidden;
        s.border_radius = [[LengthPercentage::px(3.0); 2]; 4];
    });
    let mut inner = page.boxed(None, float, (10.0, 10.0), &[]);
    for _ in 0..5_000 {
        inner = page.boxed(None, float, (10.0, 10.0), &[at(0.0, 0.0, inner)]);
    }
    let list = page.list(inner);
    let mut depth = 0i64;
    for item in list.items() {
        match item {
            Item::PushClip { .. } => depth += 1,
            Item::PopClip => depth -= 1,
            _ => {}
        }
        assert!(depth >= 0);
    }
    assert_eq!(depth, 0);
}

#[test]
fn extreme_coordinates_radii_widths_and_opacity_never_reach_the_list() {
    let mut page = TestPage::new();
    let wild = page.style(|s| {
        s.background_color = RED;
        s.opacity = f32::NAN;
        s.border_style = Edges {
            top: LineStyle::Solid,
            right: LineStyle::Solid,
            bottom: LineStyle::Solid,
            left: LineStyle::Solid,
        };
        s.border_width = Edges {
            top: f32::MAX,
            right: f32::NAN,
            bottom: -5.0,
            left: f32::INFINITY,
        };
        s.border_radius = [
            [LengthPercentage {
                px: f32::MAX,
                percent: f32::MAX,
            }; 2],
            [LengthPercentage::px(f32::NAN); 2],
            [LengthPercentage::px(f32::NEG_INFINITY); 2],
            [LengthPercentage {
                px: 1.0,
                percent: f32::INFINITY,
            }; 2],
        ];
        s.overflow_x = Overflow::Hidden;
    });
    let edges = BoxEdges {
        border: Edges {
            top: f32::MAX,
            right: f32::NAN,
            bottom: -5.0,
            left: f32::INFINITY,
        },
        padding: Edges {
            top: f32::INFINITY,
            right: f32::NAN,
            bottom: f32::MAX,
            left: -1.0,
        },
        ..BoxEdges::default()
    };
    let size = (f32::MAX, f32::INFINITY);
    let inside = page.boxed_with(None, wild, size, edges, &[]);
    let child = page.boxed_with(
        None,
        wild,
        (50.0, 50.0),
        edges,
        &[at(f32::MAX, f32::NAN, inside)],
    );
    let root = page.boxed(
        None,
        wild,
        (50.0, 50.0),
        &[at(f32::NEG_INFINITY, 1e30, child)],
    );
    let list = page.list(root);
    assert_finite(&list);
    assert!(list.size().width.is_finite() && list.size().height.is_finite());
}

#[test]
fn a_fragment_linked_from_two_parents_paints_where_it_is_placed_each_time() {
    // Layout caches a subtree and may place it twice (`FragmentTree`'s docs).
    let mut page = TestPage::new();
    let red = page.style(|s| s.background_color = RED);
    let plain = page.style(|_| {});
    let shared = page.boxed(None, red, (10.0, 10.0), &[]);
    // `FragmentTree::walk` stops after as many visits as there are fragments
    // (PLAN.md: the guard against a cycle), so a tree that shares a subtree
    // needs fragments to spare, or the later placements are not visited.
    for _ in 0..2 {
        page.boxed(None, plain, (1.0, 1.0), &[]);
    }
    let root = page.boxed(
        None,
        plain,
        (50.0, 50.0),
        &[at(0.0, 0.0, shared), at(20.0, 20.0, shared)],
    );
    let list = page.list(root);
    let rects: Vec<_> = list
        .items()
        .iter()
        .filter_map(Item::bounds)
        .map(|r| (r.x, r.y))
        .collect();
    assert_eq!(rects, [(0.0, 0.0), (20.0, 20.0)]);
}
