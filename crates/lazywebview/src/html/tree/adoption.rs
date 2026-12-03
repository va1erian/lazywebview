//! The adoption agency algorithm: what `</b>` does when other elements were
//! opened inside the `<b>`, as in `<b><p>x</b>y</p>`.

use super::format::Entry;
use super::stack::{Scope, is_special};
use super::{Builder, Open};
use crate::dom::{LocalName, Namespace, NodeId};

/// Where the new formatting element goes in the list.
enum Bookmark {
    /// In place of the old one.
    Replace,
    /// Right after this entry.
    After(NodeId),
}

const OUTER_LOOP_LIMIT: usize = 8;
const INNER_LOOP_LIMIT: usize = 3;

impl Builder<'_> {
    /// Runs the algorithm for the end tag `subject`. `false` means there was
    /// no such formatting element and the caller must handle the tag as "any
    /// other end tag".
    pub(super) fn adoption_agency(&mut self, subject: LocalName) -> bool {
        if let Some(current) = self.current()
            && current.is(subject)
            && self.formatting_position(current.id).is_none()
        {
            self.pop();
            return true;
        }
        for _ in 0..OUTER_LOOP_LIMIT {
            let Some(element) = self.formatting_element_named(subject) else {
                return false;
            };
            if !self.adopt_once(element) {
                return true;
            }
        }
        true
    }

    /// One pass of the outer loop; `false` ends the algorithm.
    fn adopt_once(&mut self, element: Open) -> bool {
        let Some(element_index) = self.stack.iter().rposition(|node| node.id == element.id) else {
            self.remove_from_formatting(element.id);
            return false;
        };
        if !self.node_in_scope(Scope::Default, element.id) {
            return false;
        }
        let furthest_index = (element_index + 1..self.stack.len())
            .find(|&index| self.stack.get(index).is_some_and(|node| is_special(*node)));
        let Some(furthest_index) = furthest_index else {
            self.stack.truncate(element_index);
            self.remove_from_formatting(element.id);
            return false;
        };
        let Some(furthest) = self.stack.get(furthest_index).copied() else {
            return false;
        };
        let Some(common_ancestor) = element_index
            .checked_sub(1)
            .and_then(|index| self.stack.get(index))
            .copied()
        else {
            return false;
        };

        let mut bookmark = Bookmark::Replace;
        let mut last_node = furthest.id;
        let mut node_index = furthest_index;
        let mut inner = 0;
        loop {
            inner += 1;
            let Some(above) = node_index.checked_sub(1) else {
                return false;
            };
            node_index = above;
            let Some(node) = self.stack.get(node_index).copied() else {
                return false;
            };
            if node.id == element.id {
                break;
            }
            if inner > INNER_LOOP_LIMIT {
                self.remove_from_formatting(node.id);
            }
            let Some(list_index) = self.formatting_position(node.id) else {
                self.stack.remove(node_index);
                continue;
            };
            let attributes = self.clone_attributes(node.id);
            let Some(id) = self
                .doc
                .create_element(node.name, node.namespace, attributes)
            else {
                return false;
            };
            let replacement = Open { id, ..node };
            if let Some(entry) = self.formatting.get_mut(list_index) {
                *entry = Entry::Element(replacement);
            }
            if let Some(slot) = self.stack.get_mut(node_index) {
                *slot = replacement;
            }
            if last_node == furthest.id {
                bookmark = Bookmark::After(id);
            }
            self.doc.append(id, last_node);
            last_node = id;
        }

        let (parent, before) = self.location_in(common_ancestor);
        self.doc.insert_before(parent, last_node, before);

        let attributes = self.clone_attributes(element.id);
        let Some(id) = self
            .doc
            .create_element(element.name, Namespace::Html, attributes)
        else {
            return false;
        };
        let replacement = Open { id, ..element };
        self.doc.move_children(furthest.id, id);
        self.doc.append(furthest.id, id);

        match bookmark {
            Bookmark::Replace => {
                if let Some(entry) = self
                    .formatting_position(element.id)
                    .and_then(|index| self.formatting.get_mut(index))
                {
                    *entry = Entry::Element(replacement);
                }
            }
            Bookmark::After(previous) => {
                let at = self
                    .formatting_position(previous)
                    .map_or(0, |index| index + 1);
                self.formatting.insert(at, Entry::Element(replacement));
                self.remove_from_formatting(element.id);
            }
        }
        self.stack.retain(|node| node.id != element.id);
        let below = self
            .stack
            .iter()
            .rposition(|node| node.id == furthest.id)
            .map_or(self.stack.len(), |index| index + 1);
        self.stack.insert(below, replacement);
        true
    }
}
