//! The rectangles of a box: border, padding and content edges, and the
//! corner radii that go with each (CSS Backgrounds 3 §5).

use super::scene::Node;
use crate::geom::{Edges, Radii, Rect, Size};
use crate::layout::fragment::BoxEdges;
use crate::style::ComputedStyle;

/// A box's three edges and its outer corner radii.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct BoxGeometry {
    pub border: Rect,
    pub padding: Rect,
    pub content: Rect,
    /// The border edge's radii: what a background and the border follow.
    pub radii: Radii,
    /// The padding edge's: the border's radii less the border widths. What
    /// an `overflow` clip follows.
    pub padding_radii: Radii,
    /// The content edge's, for a replaced element's content.
    pub content_radii: Radii,
}

impl BoxGeometry {
    pub fn of(node: &Node<'_>) -> BoxGeometry {
        let border = node.border_rect();
        let edges = node.edges();
        let padding = inset(border, edges.border);
        let content = inset(padding, edges.padding);
        let radii = outer_radii(node.style, &edges, node.size());
        let padding_radii = shrink(radii, edges.border);
        let content_radii = shrink(padding_radii, edges.padding);
        BoxGeometry {
            border,
            padding,
            content,
            radii,
            padding_radii,
            content_radii,
        }
    }
}

/// `rect` pulled in by `edges`, never below zero size.
pub(super) fn inset(rect: Rect, edges: Edges<f32>) -> Rect {
    let width = (rect.width - edges.left - edges.right).max(0.0);
    let height = (rect.height - edges.top - edges.bottom).max(0.0);
    Rect {
        x: rect.x + edges.left.min(rect.width),
        y: rect.y + edges.top.min(rect.height),
        width,
        height,
    }
}

/// `border-radius` resolved against the border box of `size`, with the
/// spec's overlap rule: if any two adjacent radii would not fit along their
/// side, all radii shrink by the same factor (§5.5).
fn resolve(style: &ComputedStyle, size: Size) -> Radii {
    let mut radii: Radii = [Size::default(); 4];
    for (radius, computed) in radii.iter_mut().zip(&style.border_radius) {
        radius.width = computed[0].resolve(size.width).max(0.0);
        radius.height = computed[1].resolve(size.height).max(0.0);
    }
    let [tl, tr, br, bl] = radii;
    let fits = [
        (size.width, tl.width + tr.width),
        (size.width, bl.width + br.width),
        (size.height, tl.height + bl.height),
        (size.height, tr.height + br.height),
    ];
    let factor = fits
        .iter()
        .filter(|(_, sum)| *sum > 0.0)
        .map(|(side, sum)| side / sum)
        .fold(1.0_f32, f32::min);
    if factor < 1.0 {
        let factor = factor.max(0.0);
        for radius in &mut radii {
            radius.width *= factor;
            radius.height *= factor;
        }
    }
    radii
}

/// The border edge's radii. A piece of an inline box that was split over
/// lines has square corners on the side that was cut (`box-decoration-break:
/// slice`): layout gives that side no border.
fn outer_radii(style: &ComputedStyle, edges: &BoxEdges, size: Size) -> Radii {
    let mut radii = resolve(style, size);
    let cut_left = style.border_width.left > 0.0 && edges.border.left == 0.0;
    let cut_right = style.border_width.right > 0.0 && edges.border.right == 0.0;
    if cut_left {
        radii[0] = Size::default();
        radii[3] = Size::default();
    }
    if cut_right {
        radii[1] = Size::default();
        radii[2] = Size::default();
    }
    radii
}

/// The radii of the edge `edges` inside this one: each corner loses the
/// widths of the two sides that meet there.
fn shrink(radii: Radii, edges: Edges<f32>) -> Radii {
    let sides = [
        (edges.left, edges.top),
        (edges.right, edges.top),
        (edges.right, edges.bottom),
        (edges.left, edges.bottom),
    ];
    let mut shrunk = radii;
    for (radius, (across, down)) in shrunk.iter_mut().zip(sides) {
        radius.width = (radius.width - across).max(0.0);
        radius.height = (radius.height - down).max(0.0);
    }
    shrunk
}

pub(super) fn is_square(radii: &Radii) -> bool {
    radii.iter().all(|r| r.width <= 0.0 || r.height <= 0.0)
}

/// `natural` scaled, keeping its proportions, until it just fits inside
/// `bounds` (`cover` false: `contain`) or just covers it (`cover` true).
/// The side that decides is set to the bounds' exactly, and the other is its
/// proportional share, so that no rounding is left in the side that fits.
/// `None` for a size with no area.
pub(super) fn fit_proportionally(natural: Size, bounds: Size, cover: bool) -> Option<Size> {
    if natural.width <= 0.0 || natural.height <= 0.0 {
        return None;
    }
    // bounds.width / natural.width <= bounds.height / natural.height
    let width_decides = (bounds.width * natural.height <= bounds.height * natural.width) != cover;
    Some(if width_decides {
        Size {
            width: bounds.width,
            height: natural.height * bounds.width / natural.width,
        }
    } else {
        Size {
            width: natural.width * bounds.height / natural.height,
            height: bounds.height,
        }
    })
}
