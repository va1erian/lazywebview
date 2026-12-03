//! The operations a tree builder needs, per the HTML spec's tree
//! construction: create, append, insert before (foster parenting), detach
//! and move all children (the adoption agency algorithm), and the text
//! insertion that merges into an adjacent text node.
//!
//! Every operation keeps the tree a tree: one that would make a node its own
//! ancestor, move the root, or use an id outside the arena does nothing and
//! returns `false`. Creation stops at [`MAX_NODES`].

use super::{Attribute, Document, Element, LocalName, Namespace, Node, NodeData, NodeId};
use crate::limits::MAX_NODES;

impl Document {
    /// A new element with no parent, or `None` when the document is full.
    pub fn create_element(
        &mut self,
        name: LocalName,
        namespace: Namespace,
        attributes: Vec<Attribute>,
    ) -> Option<NodeId> {
        self.create(NodeData::Element(Element {
            name,
            namespace,
            attributes,
        }))
    }

    /// A new text node with no parent, or `None` when the document is full.
    pub fn create_text(&mut self, text: &str) -> Option<NodeId> {
        self.create(NodeData::Text(text.to_owned()))
    }

    fn create(&mut self, data: NodeData) -> Option<NodeId> {
        if self.nodes.len() >= MAX_NODES {
            return None;
        }
        let id = NodeId(u32::try_from(self.nodes.len()).ok()?);
        self.nodes.push(Node::new(data));
        Some(id)
    }

    /// Makes `child` the last child of `parent`, detaching it first.
    pub fn append(&mut self, parent: NodeId, child: NodeId) -> bool {
        self.insert_before(parent, child, None)
    }

    /// Makes `child` a child of `parent` just before `before` (or last, for
    /// `None`), detaching it from wherever it was. `before` must be a child
    /// of `parent`.
    pub fn insert_before(&mut self, parent: NodeId, child: NodeId, before: Option<NodeId>) -> bool {
        if !self.can_insert(parent, child, before) {
            return false;
        }
        self.detach(child);
        let previous = match before {
            Some(before) => self.previous_sibling(before),
            None => self.last_child(parent),
        };
        if let Some(node) = self.nodes.get_mut(child.index()) {
            node.parent = Some(parent);
            node.previous_sibling = previous;
            node.next_sibling = before;
        }
        match previous {
            Some(previous) => self.set_next(previous, Some(child)),
            None => self.set_first(parent, Some(child)),
        }
        match before {
            Some(before) => self.set_previous(before, Some(child)),
            None => self.set_last(parent, Some(child)),
        }
        true
    }

    fn can_insert(&self, parent: NodeId, child: NodeId, before: Option<NodeId>) -> bool {
        let exists = |id: NodeId| id.index() < self.nodes.len();
        if !exists(parent) || !exists(child) || child == self.root() || child == parent {
            return false;
        }
        if before.is_some_and(|before| before == child || self.parent(before) != Some(parent)) {
            return false;
        }
        // A childless node cannot be an ancestor of anything, which is the
        // common case (the tree builder inserts fresh nodes), so the walk up
        // is only paid when a subtree moves.
        self.first_child(child).is_none() || !self.ancestors(parent).any(|a| a == child)
    }

    /// Removes `node` from its parent; it keeps its own children.
    pub fn detach(&mut self, node: NodeId) {
        let Some((parent, previous, next)) = self
            .node(node)
            .map(|n| (n.parent, n.previous_sibling, n.next_sibling))
        else {
            return;
        };
        let Some(parent) = parent else {
            return;
        };
        match previous {
            Some(previous) => self.set_next(previous, next),
            None => self.set_first(parent, next),
        }
        match next {
            Some(next) => self.set_previous(next, previous),
            None => self.set_last(parent, previous),
        }
        if let Some(n) = self.nodes.get_mut(node.index()) {
            n.parent = None;
            n.previous_sibling = None;
            n.next_sibling = None;
        }
    }

    /// Moves every child of `from` to the end of `to`, in order: step 4.14
    /// of the adoption agency algorithm.
    pub fn move_children(&mut self, from: NodeId, to: NodeId) -> bool {
        if from == to || self.ancestors(to).any(|a| a == from) {
            return false;
        }
        while let Some(child) = self.first_child(from) {
            if !self.append(to, child) {
                return false;
            }
        }
        true
    }

    /// Appends `text` to `parent`, merged into its last child when that is a
    /// text node (HTML spec, "insert a character").
    pub fn append_text(&mut self, parent: NodeId, text: &str) -> bool {
        self.insert_text_before(parent, None, text)
    }

    /// Inserts `text` into `parent` before `before` (or last), merged into
    /// the text node just before that position if there is one: foster
    /// parenting's text insertion.
    pub fn insert_text_before(
        &mut self,
        parent: NodeId,
        before: Option<NodeId>,
        text: &str,
    ) -> bool {
        if self.node(parent).is_none() {
            return false;
        }
        if before.is_some_and(|before| self.parent(before) != Some(parent)) {
            return false;
        }
        let previous = match before {
            Some(before) => self.previous_sibling(before),
            None => self.last_child(parent),
        };
        if let Some(Node {
            data: NodeData::Text(existing),
            ..
        }) = previous.and_then(|p| self.nodes.get_mut(p.index()))
        {
            existing.push_str(text);
            return true;
        }
        match self.create_text(text) {
            Some(node) => self.insert_before(parent, node, before),
            None => false,
        }
    }

    /// Adds each of `attributes` that `element` lacks: what a second
    /// `<html>` or `<body>` start tag does.
    pub fn add_missing_attributes(&mut self, element: NodeId, attributes: Vec<Attribute>) {
        let Some(Node {
            data: NodeData::Element(element),
            ..
        }) = self.nodes.get_mut(element.index())
        else {
            return;
        };
        for attribute in attributes {
            if element.attribute(attribute.name).is_none() {
                element.attributes.push(attribute);
            }
        }
    }

    fn set_first(&mut self, node: NodeId, value: Option<NodeId>) {
        if let Some(node) = self.nodes.get_mut(node.index()) {
            node.first_child = value;
        }
    }

    fn set_last(&mut self, node: NodeId, value: Option<NodeId>) {
        if let Some(node) = self.nodes.get_mut(node.index()) {
            node.last_child = value;
        }
    }

    fn set_previous(&mut self, node: NodeId, value: Option<NodeId>) {
        if let Some(node) = self.nodes.get_mut(node.index()) {
            node.previous_sibling = value;
        }
    }

    fn set_next(&mut self, node: NodeId, value: Option<NodeId>) {
        if let Some(node) = self.nodes.get_mut(node.index()) {
            node.next_sibling = value;
        }
    }
}
