//! Tests of the HTML parser as a whole: the tree it builds for the cases
//! the HTML spec singles out, the quirks tables, and hostile input.

mod stress;
mod tables;
mod tree;

use super::parse;
use crate::dom::{Document, Edge, NodeData, NodeId};

/// The tree as `html{head{} body{p{"x"}}}`: elements with their children in
/// braces, text in quotes, siblings separated by a space.
pub(super) fn dump(html: &str) -> String {
    serialize(&parse(html))
}

pub(super) fn serialize(document: &Document) -> String {
    serialize_subtree(document, document.root())
}

/// `body{…}`'s content, for tests that do not care about the skeleton.
pub(super) fn body(html: &str) -> String {
    let document = parse(html);
    let Some(body) = document.html_child(crate::dom::known::BODY) else {
        return String::from("<no body>");
    };
    let mut parts = Vec::new();
    for child in document.children(body) {
        parts.push(serialize_subtree(&document, child));
    }
    parts.join(" ")
}

fn serialize_subtree(document: &Document, root: NodeId) -> String {
    let mut out = String::new();
    for edge in document.traverse(root) {
        match edge {
            Edge::Open(node) => {
                if !out.is_empty() && !out.ends_with('{') && !out.ends_with(' ') {
                    out.push(' ');
                }
                match document.node(node).map(|n| &n.data) {
                    Some(NodeData::Element(element)) => {
                        out.push_str(document.names.text(element.name));
                        out.push('{');
                    }
                    Some(NodeData::Text(text)) => {
                        out.push('"');
                        out.push_str(text);
                        out.push('"');
                    }
                    _ => {}
                }
            }
            Edge::Close(node) => {
                if document.element(node).is_some() {
                    out.push('}');
                }
            }
        }
    }
    out
}

/// Panics unless the tree is a well-formed one within the limits.
pub(super) fn assert_well_formed(document: &Document) {
    assert!(document.len() <= crate::limits::MAX_NODES);
    let mut depth = 0usize;
    let mut deepest = 0usize;
    for edge in document.traverse(document.root()) {
        match edge {
            Edge::Open(node) => {
                depth += 1;
                deepest = deepest.max(depth);
                for child in document.children(node) {
                    assert_eq!(document.parent(child), Some(node));
                    let previous = document.previous_sibling(child);
                    if let Some(previous) = previous {
                        assert_eq!(document.next_sibling(previous), Some(child));
                    }
                }
            }
            Edge::Close(_) => depth -= 1,
        }
    }
    assert!(
        deepest <= crate::limits::MAX_DOM_DEPTH + 3,
        "depth {deepest}"
    );
}
