//! What a list carries besides drawing, registered in document order:
//! link rectangles and the reading order of the text.
//!
//! Painting visits nodes in paint order, which is not document order
//! (floats come early), but selection and `link_at` want document order:
//! a later link wins where links overlap, and copied text reads as the page
//! does. So this pass walks the nodes again, in the order they are stored.

use super::painter::Painter;
use super::scene::{Flow, Node};
use crate::display_list::Separator;
use crate::dom::known;
use crate::layout::FragmentKind;
use crate::style::{Display, Visibility};

/// How strongly a boundary separates the text around it. When several lie
/// between two runs, the strongest decides.
fn strength(separator: Separator) -> u8 {
    match separator {
        Separator::None => 0,
        Separator::Space => 1,
        Separator::Tab => 2,
        Separator::Newline => 3,
        Separator::Paragraph => 4,
    }
}

fn stronger(a: Separator, b: Separator) -> Separator {
    if strength(b) > strength(a) { b } else { a }
}

/// What entering a box puts between the text before it and the text in it.
fn before(node: &Node<'_>) -> Separator {
    match node.style.display {
        Display::TableCell => Separator::Tab,
        Display::TableRow | Display::TableCaption => Separator::Newline,
        _ if node.flow == Flow::Block => {
            if node.edges().margin.top > 0.0 {
                Separator::Paragraph
            } else {
                Separator::Newline
            }
        }
        _ => Separator::None,
    }
}

/// What leaving a box puts between its text and the text after it.
fn after(node: &Node<'_>) -> Separator {
    match node.style.display {
        Display::TableCell => Separator::None,
        _ if node.flow == Flow::Block => {
            if node.edges().margin.bottom > 0.0 {
                Separator::Paragraph
            } else {
                Separator::Newline
            }
        }
        _ => Separator::None,
    }
}

/// Registers the links and the reading order of everything painted.
pub(super) fn register(painter: &mut Painter<'_>) {
    let scene = painter.scene;
    // The nodes whose subtree contains the one being looked at.
    let mut open: Vec<usize> = Vec::new();
    let mut pending = Separator::None;
    let mut first_run = true;
    let mut previous_line_forced = false;
    let mut index = 0;
    while let Some(node) = scene.node(index) {
        while let Some(&top) = open.last()
            && let Some(done) = scene.node(top).filter(|done| done.end <= index)
        {
            open.pop();
            pending = stronger(pending, after(done));
        }
        if node.flow == Flow::Hidden {
            index = node.end.max(index + 1);
            continue;
        }
        open.push(index);
        pending = stronger(pending, before(node));
        match node.fragment.kind {
            FragmentKind::Line { forced_break, .. } => {
                let wrap = if previous_line_forced {
                    Separator::Newline
                } else {
                    Separator::Space
                };
                pending = stronger(pending, wrap);
                previous_line_forced = forced_break;
            }
            FragmentKind::Text { .. } => {
                if let Some(item) = painter.text_items.get(index).copied().flatten() {
                    let separator = if first_run { Separator::None } else { pending };
                    painter.list.text_run(item, separator);
                    first_run = false;
                    pending = Separator::None;
                }
            }
            FragmentKind::Box { .. } => register_link(painter, index),
        }
        index += 1;
    }
}

fn register_link(painter: &mut Painter<'_>, index: usize) {
    let scene = painter.scene;
    let Some(node) = scene.node(index) else {
        return;
    };
    let Some(anchor) = node.link else {
        return;
    };
    if node.style.inherited.visibility != Visibility::Visible {
        return;
    }
    let is_anchor = node.fragment.node == Some(anchor);
    // Inside a link, an inline box is covered by the anchor's own pieces,
    // but an image or a block can reach past them.
    let own_area = is_anchor || node.flow != Flow::InlineBox || is_image(scene, node);
    if !own_area {
        return;
    }
    let Some(href) = scene
        .document
        .element(anchor)
        .and_then(|element| element.attribute(known::HREF))
    else {
        return;
    };
    let rect = node.border_rect();
    if rect.width > 0.0 && rect.height > 0.0 {
        painter.list.link(rect, href);
    }
}

fn is_image(scene: &super::scene::Scene<'_>, node: &Node<'_>) -> bool {
    node.fragment
        .node
        .and_then(|id| scene.document.element(id))
        .is_some_and(|element| element.is_html(known::IMG))
}
