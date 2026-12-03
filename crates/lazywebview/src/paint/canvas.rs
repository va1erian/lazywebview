//! The page's background (CSS Backgrounds 3 §2.11.2): the root element's
//! background fills the whole canvas, not just the root's box; if the root
//! has none, the `<body>`'s does, and that element then paints no
//! background of its own.
//!
//! A display list has no "page background" field, so it is the first item
//! of the list: a rectangle over the whole page. A host that wants the
//! colour beyond the page (an overscroll area, a window wider than the
//! page) can read it from there; there is no other way to ask.

use super::background::{self, Area};
use super::painter::Painter;
use super::scene::{Flow, Node};
use crate::dom::{Document, known};
use crate::geom::Rect;

fn has_background(node: &Node<'_>) -> bool {
    node.style.background_color.a > 0 || node.style.background_image.is_some()
}

/// The node whose background is the canvas's.
pub(super) fn source(document: &Document, nodes: &[Node<'_>]) -> Option<usize> {
    let root = nodes.first()?;
    if has_background(root) {
        return Some(0);
    }
    let body = document.html_child(known::BODY)?;
    let mut index = 1;
    while let Some(node) = nodes.get(index) {
        if index >= root.end {
            break;
        }
        if node.flow == Flow::Block && node.fragment.node == Some(body) {
            return has_background(node).then_some(index);
        }
        index = node.end.max(index + 1);
    }
    None
}

/// Paints the canvas background, first of all.
pub(super) fn paint(painter: &mut Painter<'_>) {
    let scene = painter.scene;
    let Some(node) = scene.canvas_source.and_then(|index| scene.node(index)) else {
        return;
    };
    let Some(root) = scene.node(0) else {
        return;
    };
    let page = scene.page;
    let area = Area {
        // Positioned against the root element's box, painted everywhere.
        positioned: root.border_rect(),
        painted: Rect {
            x: 0.0,
            y: 0.0,
            width: page.width,
            height: page.height,
        },
        radii: Default::default(),
    };
    background::paint(painter, node.style, area, 1.0);
}
