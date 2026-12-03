//! Building the box tree from the DOM and computed styles (track C1).
//!
//! Owns: one box per rendered element and text node, `display: none`
//! subtrees skipped, [`MAX_BOX_DEPTH`], anonymous block boxes around inline
//! runs among blocks (CSS 2.1 §9.2.1.1) with [`LayoutBox::inline_content`]
//! set, list markers, and calling `table::fix_up` for the table structure.
//! White-space-only text between blocks is kept (inline layout collapses
//! it); deciding which text generates no box at all is C2's to tell C1.
//!
//! The walk is iterative: the DOM may be deeper than any stack.
//!
//! Until C1 lands this builds one box per element and text node, with no
//! anonymous boxes, which is all the placeholder layout needs.

use super::{BoxKind, BoxTree, LayoutBox};
use crate::dom::{Document, Edge, NodeData, NodeId, known};
use crate::limits::MAX_BOX_DEPTH;
use crate::style::{Display, Styles};

/// The box tree of `document`. Takes the styles mutably because anonymous
/// boxes get styles of their own.
pub fn build(document: &Document, styles: &mut Styles) -> BoxTree {
    let mut tree = BoxTree::default();
    let Some(html) = document.document_element() else {
        return tree;
    };
    // The box of each open DOM node, `None` for a node that has none.
    let mut open = Vec::new();
    let mut walk = document.traverse(html);
    while let Some(edge) = walk.next() {
        let node = match edge {
            Edge::Open(node) => node,
            Edge::Close(_) => {
                open.pop();
                continue;
            }
        };
        let kind = if open.len() < MAX_BOX_DEPTH {
            kind_of(document, styles, node)
        } else {
            None
        };
        let made = kind.zip(styles.of(node)).map(|(kind, style)| {
            let id = tree.push(LayoutBox::new(kind, Some(node), style));
            match open.last().copied().flatten() {
                Some(parent) => {
                    tree.append(parent, id);
                }
                None => tree.set_root(id),
            }
            id
        });
        if made.is_none() {
            walk.skip_subtree();
        }
        open.push(made);
    }
    crate::layout::table::fix_up(&mut tree, styles);
    tree.truncate_depth(MAX_BOX_DEPTH);
    tree
}

/// The kind of box `node` generates, or `None` for no box.
fn kind_of(document: &Document, styles: &Styles, node: NodeId) -> Option<BoxKind> {
    let style = styles.get(styles.of(node)?);
    let element = match &document.node(node)?.data {
        NodeData::Text(_) => return Some(BoxKind::Text),
        NodeData::Element(element) => element,
        NodeData::Document => return None,
    };
    Some(match style.display {
        Display::None => return None,
        Display::Inline if element.is_html(known::IMG) => BoxKind::Replaced,
        Display::Inline if element.is_html(known::BR) => BoxKind::LineBreak,
        Display::Inline => BoxKind::Inline,
        Display::Block | Display::ListItem | Display::InlineBlock | Display::FlowRoot => {
            BoxKind::Block
        }
        Display::Table | Display::InlineTable => BoxKind::Table,
        Display::TableRowGroup | Display::TableHeaderGroup | Display::TableFooterGroup => {
            BoxKind::TableRowGroup
        }
        Display::TableRow => BoxKind::TableRow,
        Display::TableColumnGroup => BoxKind::TableColumnGroup,
        Display::TableColumn => BoxKind::TableColumn,
        Display::TableCell => BoxKind::TableCell,
        Display::TableCaption => BoxKind::TableCaption,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::css::MediaEnvironment;
    use crate::dom::Namespace;
    use crate::style::cascade;

    const MEDIA: MediaEnvironment = MediaEnvironment {
        width: 800.0,
        height: 800.0,
        color_scheme: crate::ColorScheme::Light,
    };

    #[test]
    fn display_none_subtrees_get_no_boxes() {
        let document = crate::html::parse("");
        let mut styles = cascade(&document, &MEDIA);
        let tree = build(&document, &mut styles);
        let root = tree.root();
        assert!(root.is_some());
        let kids: Vec<_> = root.into_iter().flat_map(|r| tree.children(r)).collect();
        assert_eq!(kids.len(), 1, "head has no box, body has one");
        let body = kids.first().and_then(|&b| tree.get(b));
        assert_eq!(body.and_then(|b| b.node), document.html_child(known::BODY));
    }

    #[test]
    fn nesting_beyond_the_limit_gets_no_boxes() {
        let mut document = crate::html::parse("");
        let mut parent = document.html_child(known::BODY).unwrap_or(document.root());
        for _ in 0..MAX_BOX_DEPTH * 2 {
            let Some(div) = document.create_element(known::DIV, Namespace::Html, Vec::new()) else {
                break;
            };
            document.append(parent, div);
            parent = div;
        }
        let mut styles = cascade(&document, &MEDIA);
        let tree = build(&document, &mut styles);
        let mut depth = 0;
        let mut next = tree.root();
        while let Some(id) = next {
            depth += 1;
            next = tree.first_child(id);
        }
        assert_eq!(depth, MAX_BOX_DEPTH);
    }
}
