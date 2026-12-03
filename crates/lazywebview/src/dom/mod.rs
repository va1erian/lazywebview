//! The document tree: an arena of nodes addressed by [`NodeId`].
//!
//! Whatever parses HTML builds a [`Document`] through the mutation API in
//! `mutate.rs`; everything after parsing (style, layout, paint, the dump)
//! only reads it. Nothing here knows which parser built the tree.
//!
//! Nodes are never freed: a node the tree builder detaches stays in the arena
//! with no parent, so a [`NodeId`] stays valid for the document's life and
//! side tables indexed by it (styles, boxes) never dangle. Comments are not
//! stored: nothing after parsing looks at them, and the dump leaves them out.
//!
//! Every accessor takes any `NodeId` and answers `None`, empty or no-op for
//! one that is not in the arena, so a bug elsewhere cannot become a panic.

mod mutate;
pub mod name;
mod traverse;

#[cfg(test)]
mod tests;

pub use name::{LocalName, Names, known};
pub use traverse::Edge;

/// A node's index in its [`Document`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub u32);

impl NodeId {
    /// The index into side tables parallel to the arena.
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Which spec the element belongs to. The tree builder needs it for foreign
/// content (`<svg>`, `<math>`); style treats non-HTML elements as unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Namespace {
    #[default]
    Html,
    Svg,
    MathMl,
}

/// The document's compatibility mode, decided from the doctype by the tree
/// builder (HTML spec, "the initial insertion mode").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QuirksMode {
    #[default]
    NoQuirks,
    /// "Almost standards": XHTML 1.0 Transitional, the usual mail doctype.
    /// Only the line-height quirk for images in table cells applies.
    LimitedQuirks,
    Quirks,
}

/// The `<!DOCTYPE>`, as written.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Doctype {
    pub name: String,
    pub public_id: String,
    pub system_id: String,
}

/// One attribute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribute {
    pub name: LocalName,
    /// Entities decoded.
    pub value: String,
}

/// An element: name, namespace and attributes in source order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    pub name: LocalName,
    pub namespace: Namespace,
    pub attributes: Vec<Attribute>,
}

impl Element {
    /// The value of attribute `name`, if present.
    pub fn attribute(&self, name: LocalName) -> Option<&str> {
        self.attributes
            .iter()
            .find(|attribute| attribute.name == name)
            .map(|attribute| attribute.value.as_str())
    }

    /// Whether this is the HTML element `name`.
    pub fn is_html(&self, name: LocalName) -> bool {
        self.name == name && self.namespace == Namespace::Html
    }
}

/// What a node is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeData {
    /// The root of the tree; there is exactly one, [`Document::root`].
    Document,
    Element(Element),
    /// Character data, entities decoded, white space as in the source.
    Text(String),
}

/// One node and its links. The links are kept consistent by the mutation
/// API, which is the only code that writes them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub data: NodeData,
    parent: Option<NodeId>,
    first_child: Option<NodeId>,
    last_child: Option<NodeId>,
    previous_sibling: Option<NodeId>,
    next_sibling: Option<NodeId>,
}

impl Node {
    fn new(data: NodeData) -> Self {
        Node {
            data,
            parent: None,
            first_child: None,
            last_child: None,
            previous_sibling: None,
            next_sibling: None,
        }
    }
}

/// A parsed document.
#[derive(Debug)]
pub struct Document {
    nodes: Vec<Node>,
    /// The names its elements and attributes use.
    pub names: Names,
    pub quirks_mode: QuirksMode,
    pub doctype: Option<Doctype>,
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    /// A document with only its root node.
    pub fn new() -> Self {
        Document {
            nodes: vec![Node::new(NodeData::Document)],
            names: Names::default(),
            quirks_mode: QuirksMode::NoQuirks,
            doctype: None,
        }
    }

    /// The document node, parent of `<html>`.
    pub fn root(&self) -> NodeId {
        NodeId(0)
    }

    /// How many nodes the arena holds, detached ones included: the length
    /// of a side table indexed by [`NodeId`].
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Never true: the root always exists. (Here because `len` is.)
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id.index())
    }

    pub fn element(&self, id: NodeId) -> Option<&Element> {
        match self.node(id).map(|node| &node.data) {
            Some(NodeData::Element(element)) => Some(element),
            _ => None,
        }
    }

    pub fn text(&self, id: NodeId) -> Option<&str> {
        match self.node(id).map(|node| &node.data) {
            Some(NodeData::Text(text)) => Some(text),
            _ => None,
        }
    }

    /// The value of attribute `name` on element `id`.
    pub fn attribute(&self, id: NodeId, name: LocalName) -> Option<&str> {
        self.element(id)?.attribute(name)
    }

    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.node(id)?.parent
    }

    pub fn first_child(&self, id: NodeId) -> Option<NodeId> {
        self.node(id)?.first_child
    }

    pub fn last_child(&self, id: NodeId) -> Option<NodeId> {
        self.node(id)?.last_child
    }

    pub fn previous_sibling(&self, id: NodeId) -> Option<NodeId> {
        self.node(id)?.previous_sibling
    }

    pub fn next_sibling(&self, id: NodeId) -> Option<NodeId> {
        self.node(id)?.next_sibling
    }

    /// The `<html>` element: the root's first element child.
    pub fn document_element(&self) -> Option<NodeId> {
        self.children(self.root())
            .find(|&child| self.element(child).is_some())
    }

    /// The first child of `<html>` that is the HTML element `name`: how
    /// `head` and `body` are found.
    pub fn html_child(&self, name: LocalName) -> Option<NodeId> {
        let html = self.document_element()?;
        self.children(html)
            .find(|&child| self.element(child).is_some_and(|e| e.is_html(name)))
    }
}
