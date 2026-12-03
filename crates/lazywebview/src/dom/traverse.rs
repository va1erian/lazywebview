//! Walking the tree without recursion. Every iterator here keeps O(1) state
//! and follows the parent/sibling links, so a document of any depth is
//! walked in bounded stack.

use super::{Document, NodeId};

/// The children of a node, first to last.
pub struct Children<'a> {
    document: &'a Document,
    next: Option<NodeId>,
}

impl Iterator for Children<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        let current = self.next?;
        self.next = self.document.next_sibling(current);
        Some(current)
    }
}

/// The ancestors of a node, nearest first; the node itself is not included.
pub struct Ancestors<'a> {
    document: &'a Document,
    next: Option<NodeId>,
}

impl Iterator for Ancestors<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        let current = self.next?;
        self.next = self.document.parent(current);
        Some(current)
    }
}

/// One step of a depth-first walk: a node is opened, its subtree walked,
/// then it is closed. Leaves open and close too, so a consumer building a
/// nested structure needs no stack of its own beyond what it builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Open(NodeId),
    Close(NodeId),
}

/// The depth-first walk of a subtree, in document order.
pub struct Traverse<'a> {
    document: &'a Document,
    root: NodeId,
    next: Option<Edge>,
}

impl Traverse<'_> {
    /// Skips the subtree of the node just opened: the next edge is its
    /// close. Call it right after receiving `Edge::Open(node)`.
    pub fn skip_subtree(&mut self) {
        if let Some(Edge::Open(child)) = self.next
            && let Some(parent) = self.document.parent(child)
        {
            self.next = Some(Edge::Close(parent));
        }
    }

    fn after(&self, edge: Edge) -> Option<Edge> {
        match edge {
            Edge::Open(node) => Some(match self.document.first_child(node) {
                Some(child) => Edge::Open(child),
                None => Edge::Close(node),
            }),
            Edge::Close(node) if node == self.root => None,
            Edge::Close(node) => Some(match self.document.next_sibling(node) {
                Some(sibling) => Edge::Open(sibling),
                None => Edge::Close(self.document.parent(node)?),
            }),
        }
    }
}

impl Iterator for Traverse<'_> {
    type Item = Edge;

    fn next(&mut self) -> Option<Edge> {
        let current = self.next?;
        self.next = self.after(current);
        Some(current)
    }
}

impl Document {
    pub fn children(&self, id: NodeId) -> Children<'_> {
        Children {
            document: self,
            next: self.first_child(id),
        }
    }

    pub fn ancestors(&self, id: NodeId) -> Ancestors<'_> {
        Ancestors {
            document: self,
            next: self.parent(id),
        }
    }

    /// The open/close walk of `id` and its descendants.
    pub fn traverse(&self, id: NodeId) -> Traverse<'_> {
        Traverse {
            document: self,
            root: id,
            next: self.node(id).map(|_| Edge::Open(id)),
        }
    }

    /// `id` and its descendants in document order (pre-order).
    pub fn descendants(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        self.traverse(id).filter_map(|edge| match edge {
            Edge::Open(node) => Some(node),
            Edge::Close(_) => None,
        })
    }
}
