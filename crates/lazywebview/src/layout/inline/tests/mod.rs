//! Inline layout checked against Chrome: pages built by hand (no parser or
//! cascade involved) whose expected numbers are read off the references in
//! `corpus/micro/ref/inline-*.fixed.json`, laid out with LwFixed's metrics.

mod bidi;
mod breaking;
mod chrome;
mod spacing;
mod stress;
mod white_space;

use crate::dom::NodeId;
use crate::geom::{Rect, Size};
use crate::host::{FontId, FontMetrics, FontRequest, Host};
use crate::layout::block::fixture::Page;
use crate::layout::context::LayoutContext;
use crate::layout::fragment::{FragmentKind, Visit};
use crate::layout::tree::build::build;

/// LwFixed as `lwv --mode fixed` measures it: every code point 1em, ascent
/// 0.8em, descent 0.2em, x-height 0.8em (Chrome's for the font).
#[derive(Debug, Default)]
pub struct FixedHost {
    pub images: Vec<(&'static str, Size)>,
    /// How many times text was measured.
    pub measured: usize,
}

impl Host for FixedHost {
    fn font(&mut self, _request: &FontRequest<'_>) -> FontId {
        FontId(0)
    }

    fn font_metrics(&mut self, _font: FontId, size: f32) -> FontMetrics {
        FontMetrics {
            ascent: size * 0.8,
            descent: size * 0.2,
            line_gap: 0.0,
            x_height: size * 0.8,
        }
    }

    fn text_width(&mut self, _font: FontId, size: f32, text: &str) -> f32 {
        self.measured += 1;
        text.chars().count() as f32 * size
    }

    fn image_size(&mut self, url: &str) -> Option<Size> {
        self.images
            .iter()
            .find(|(known, _)| *known == url)
            .map(|&(_, size)| size)
    }
}

/// The placeholder image `lwv` reports as loaded, 1 × 1.
pub const IMAGE: &str = "data:image/gif;base64,R0lGODlhAQABAIAAAMzMzAAAACwAAAAAAQABAAACAkQBADs=";

/// Per node: its border box (the union of its box fragments) and, for a
/// text node, one rectangle per line box, as the dump reports them.
pub struct Laid {
    boxes: Vec<Option<Rect>>,
    lines: Vec<Vec<(usize, Rect)>>,
    pub fragments: usize,
}

impl Laid {
    #[track_caller]
    pub fn assert_box(&self, node: NodeId, expected: [f32; 4]) {
        let actual = self.boxes.get(node.index()).copied().flatten().map(array);
        assert!(
            actual.is_some_and(|actual| close(actual, expected)),
            "box of {node:?}: {actual:?}, expected {expected:?}"
        );
    }

    #[track_caller]
    pub fn assert_lines(&self, node: NodeId, expected: &[[f32; 4]]) {
        let actual: Vec<[f32; 4]> = self
            .lines
            .get(node.index())
            .map(|lines| lines.iter().map(|&(_, rect)| array(rect)).collect())
            .unwrap_or_default();
        let same = actual.len() == expected.len()
            && actual.iter().zip(expected).all(|(a, e)| close(*a, *e));
        assert!(same, "lines of {node:?}: {actual:?}, expected {expected:?}");
    }

    pub fn line_count(&self, node: NodeId) -> usize {
        self.lines.get(node.index()).map_or(0, Vec::len)
    }

    /// The width of each of a text node's line rectangles.
    pub fn widths(&self, node: NodeId) -> Vec<f32> {
        self.line_rects(node).map(|rect| rect.width).collect()
    }

    /// The left edge of each of a text node's line rectangles.
    pub fn xs(&self, node: NodeId) -> Vec<f32> {
        self.line_rects(node).map(|rect| rect.x).collect()
    }

    fn line_rects(&self, node: NodeId) -> impl Iterator<Item = Rect> + '_ {
        self.lines
            .get(node.index())
            .into_iter()
            .flatten()
            .map(|&(_, rect)| rect)
    }

    /// Whether every box and text rectangle is finite.
    pub fn all_finite(&self) -> bool {
        let finite = |r: &Rect| [r.x, r.y, r.width, r.height].iter().all(|v| v.is_finite());
        self.boxes.iter().flatten().all(finite)
            && self.lines.iter().flatten().all(|(_, rect)| finite(rect))
    }

    pub fn height(&self, node: NodeId) -> Option<f32> {
        self.boxes
            .get(node.index())
            .copied()
            .flatten()
            .map(|rect| rect.height)
    }
}

fn close(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 0.5)
}

fn array(rect: Rect) -> [f32; 4] {
    [rect.x, rect.y, rect.width, rect.height]
}

fn union(a: Rect, b: Rect) -> Rect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    Rect {
        x,
        y,
        width: (a.x + a.width).max(b.x + b.width) - x,
        height: (a.y + a.height).max(b.y + b.height) - y,
    }
}

/// Lays `page` out in a `width` × 800 viewport.
pub fn lay_out(page: &Page, width: f32) -> Laid {
    lay_out_with(page, width, &mut FixedHost::default())
}

pub fn lay_out_with(page: &Page, width: f32, host: &mut FixedHost) -> Laid {
    let mut styles = page.styles();
    let boxes = build(&page.document, &mut styles);
    let viewport = Size {
        width,
        height: 800.0,
    };
    let mut cx = LayoutContext::new(&page.document, &styles, &boxes, host, viewport);
    cx.layout_root();
    let fragments = cx.fragments;
    let count = page.document.len();
    let mut laid = Laid {
        boxes: vec![None; count],
        lines: vec![Vec::new(); count],
        fragments: fragments.len(),
    };
    let mut open_lines = Vec::new();
    for visit in fragments.walk() {
        match visit {
            Visit::Enter(id, origin) => {
                let Some(fragment) = fragments.get(id) else {
                    continue;
                };
                let rect = Rect {
                    x: origin.x,
                    y: origin.y,
                    width: fragment.size.width,
                    height: fragment.size.height,
                };
                match (&fragment.kind, fragment.node) {
                    (FragmentKind::Line { .. }, _) => open_lines.push(id.0 as usize),
                    (FragmentKind::Box { .. }, Some(node)) => {
                        if let Some(slot) = laid.boxes.get_mut(node.index()) {
                            *slot = Some(slot.map_or(rect, |known| union(known, rect)));
                        }
                    }
                    (FragmentKind::Text { .. }, Some(node)) => {
                        let line = open_lines.last().copied().unwrap_or(usize::MAX);
                        if let Some(lines) = laid.lines.get_mut(node.index()) {
                            match lines.last_mut() {
                                Some((on, known)) if *on == line => *known = union(*known, rect),
                                _ => lines.push((line, rect)),
                            }
                        }
                    }
                    _ => {}
                }
            }
            Visit::Leave(id) => {
                if open_lines.last() == Some(&(id.0 as usize)) {
                    open_lines.pop();
                }
            }
        }
    }
    laid
}
