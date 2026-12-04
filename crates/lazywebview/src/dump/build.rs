//! Building the [`Dump`] from what the pipeline produced.

use super::geometry::Geometry;
use super::style::style_keys;
use super::{Dump, Node};
use crate::dom::{Document, Edge, NodeData, NodeId, QuirksMode, known};
use crate::geom::Size;
use crate::host::Host;
use crate::layout::FragmentTree;
use crate::limits::MAX_DOM_DEPTH;
use crate::style::{ComputedStyle, Display, Styles};

/// The dump of a rendered page.
pub fn build(
    document: &Document,
    styles: &Styles,
    fragments: &FragmentTree,
    host: &mut dyn Host,
    viewport: Size,
) -> Dump {
    let size = fragments.page_size(viewport);
    Dump {
        viewport: [viewport.width, viewport.height],
        size: [size.width, size.height],
        quirks: document.quirks_mode == QuirksMode::Quirks,
        doctype: document
            .doctype
            .as_ref()
            .map(|d| [d.name.clone(), d.public_id.clone(), d.system_id.clone()]),
        root: tree(
            document,
            styles,
            &Geometry::gather(document, styles, fragments, host),
        ),
    }
}

/// The `<html>` element's subtree, built iteratively: an open element is on
/// `open` until its close edge hands it to its parent. Elements with
/// `data-lw` and anything deeper than [`MAX_DOM_DEPTH`] are skipped with
/// their subtrees, which also bounds the recursion of writing and dropping
/// the result.
fn tree(document: &Document, styles: &Styles, geometry: &Geometry) -> Option<Node> {
    let html = document.document_element()?;
    let mut open: Vec<Node> = Vec::new();
    let mut skipped = None;
    let mut walk = document.traverse(html);
    while let Some(edge) = walk.next() {
        match edge {
            Edge::Open(node) => match document.node(node).map(|n| &n.data) {
                Some(NodeData::Element(element)) => {
                    if element.attribute(known::DATA_LW).is_some() || open.len() >= MAX_DOM_DEPTH {
                        skipped = Some(node);
                        walk.skip_subtree();
                    } else {
                        open.push(element_node(document, styles, geometry, node));
                    }
                }
                Some(NodeData::Text(text)) => {
                    if let Some(Node::Element { kids, .. }) = open.last_mut() {
                        kids.push(Node::Text {
                            text: text.clone(),
                            lines: geometry.lines_of(node),
                        });
                    }
                }
                _ => {}
            },
            Edge::Close(node) if skipped == Some(node) => skipped = None,
            Edge::Close(node) if document.element(node).is_some() => {
                let Some(done) = open.pop() else {
                    continue;
                };
                match open.last_mut() {
                    Some(Node::Element { kids, .. }) => kids.push(done),
                    _ => return Some(done),
                }
            }
            Edge::Close(_) => {}
        }
    }
    None
}

fn element_node(document: &Document, styles: &Styles, geometry: &Geometry, node: NodeId) -> Node {
    let attribute = |name| document.attribute(node, name).map(str::to_owned);
    let tag = document
        .element(node)
        .map(|e| document.names.text(e.name).to_owned())
        .unwrap_or_default();
    let style = styles
        .of(node)
        .map_or(&ComputedStyle::INITIAL, |id| styles.get(id));
    let used = geometry
        .edges_of(node)
        .filter(|_| is_layout_box(document, node, style));
    Node::Element {
        tag,
        id: attribute(known::ID).filter(|id| !id.is_empty()),
        class: attribute(known::CLASS).filter(|class| !class.is_empty()),
        style: style_keys(style, used),
        rect: geometry.box_of(node),
        kids: Vec::new(),
    }
}

/// Whether Chrome's layout object for the element is a `LayoutBox`. Only
/// those report used margins and paddings: an inline box (`<span>`) reports
/// the computed value, a percentage included, even when it has a fragment
/// (`block-float-held-percent-edge`). `<img>` stays a box when inline.
fn is_layout_box(document: &Document, node: NodeId, style: &ComputedStyle) -> bool {
    style.display != Display::Inline
        || document
            .element(node)
            .is_some_and(|element| element.is_html(known::IMG))
}
