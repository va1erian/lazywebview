//! The list of active formatting elements.

use super::{Builder, Open};
use crate::dom::{LocalName, NodeId};
use crate::limits::MAX_DOM_DEPTH;

/// An entry of the list: a scope marker (pushed by `<td>`, `<caption>`,
/// `<applet>`, `<object>`, `<marquee>`, `<template>`) or a formatting
/// element, which may no longer be on the stack of open elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Entry {
    Marker,
    Element(Open),
}

/// Most entries kept; the oldest go first. Chrome has no bound, but a page
/// of `<b id=1><b id=2>…` makes every push compare against every entry, so
/// without one a hostile mail costs quadratic time. Real mail keeps a handful.
const MAX_FORMATTING_ENTRIES: usize = 4096;

/// Most bytes of attributes that reopening formatting elements may copy in
/// one document; after that the copies have none. A page can otherwise make
/// each of 100,000 nodes carry a copy of one huge attribute, so a megabyte of
/// input becomes gigabytes. Mail attributes are tens of bytes.
pub(super) const MAX_CLONED_ATTRIBUTE_BYTES: usize = 4 * 1024 * 1024;

/// Equal elements ("Noah's Ark"): same name, namespace and attributes.
const EQUAL_ELEMENTS_KEPT: usize = 3;

const MAX_COMPARED_ATTRIBUTES: usize = 32;

impl Builder<'_> {
    pub(super) fn push_marker(&mut self) {
        self.formatting.push(Entry::Marker);
    }

    /// "Push onto the list of active formatting elements".
    pub(super) fn push_formatting(&mut self, node: Open) {
        let mut equal = 0;
        let mut earliest = None;
        for (index, entry) in self.formatting.iter().enumerate().rev() {
            match entry {
                Entry::Marker => break,
                Entry::Element(other) if self.same_element(*other, node) => {
                    equal += 1;
                    earliest = Some(index);
                }
                Entry::Element(_) => {}
            }
        }
        if let (true, Some(index)) = (equal >= EQUAL_ELEMENTS_KEPT, earliest) {
            self.formatting.remove(index);
        }
        if self.formatting.len() >= MAX_FORMATTING_ENTRIES
            && let Some(oldest) = self
                .formatting
                .iter()
                .position(|entry| matches!(entry, Entry::Element(_)))
        {
            self.formatting.remove(oldest);
        }
        self.formatting.push(Entry::Element(node));
    }

    fn same_element(&self, a: Open, b: Open) -> bool {
        if a.name != b.name || a.namespace != b.namespace {
            return false;
        }
        let (Some(a), Some(b)) = (self.doc.element(a.id), self.doc.element(b.id)) else {
            return false;
        };
        // The comparison is quadratic in the attribute count; real formatting
        // elements have a few attributes, so a bigger one is never "equal".
        a.attributes.len() == b.attributes.len()
            && a.attributes.len() <= MAX_COMPARED_ATTRIBUTES
            && a.attributes
                .iter()
                .all(|attribute| b.attributes.contains(attribute))
    }

    /// "Reconstruct the active formatting elements": reopens the formatting
    /// elements an end tag closed implicitly, so text after `</p>` inside
    /// `<b>` is still bold.
    pub(super) fn reconstruct_formatting(&mut self) {
        // At the depth limit nothing can be reopened (see `insert_element`).
        if self.stack.len() >= MAX_DOM_DEPTH {
            return;
        }
        let Some(&last) = self.formatting.last() else {
            return;
        };
        if self.is_current_or_marker(last) {
            return;
        }
        let mut index = self.formatting.len() - 1;
        while index > 0 {
            let previous = self.formatting.get(index - 1).copied();
            if previous.is_none_or(|entry| self.is_current_or_marker(entry)) {
                break;
            }
            index -= 1;
        }
        while let Some(&Entry::Element(old)) = self.formatting.get(index) {
            let attributes = self.clone_attributes(old.id);
            let Some(new) = self.insert_element(old.name, old.namespace, attributes) else {
                return;
            };
            if let Some(entry) = self.formatting.get_mut(index) {
                *entry = Entry::Element(new);
            }
            index += 1;
        }
    }

    /// A marker, or an element already open.
    fn is_current_or_marker(&self, entry: Entry) -> bool {
        match entry {
            Entry::Marker => true,
            Entry::Element(node) => self.is_open(node),
        }
    }

    /// "Clear the list of active formatting elements up to the last marker".
    pub(super) fn clear_formatting_to_marker(&mut self) {
        while let Some(entry) = self.formatting.pop() {
            if entry == Entry::Marker {
                break;
            }
        }
    }

    /// The last entry after the last marker for an element named `name`.
    pub(super) fn formatting_element_named(&self, name: LocalName) -> Option<Open> {
        for entry in self.formatting.iter().rev() {
            match entry {
                Entry::Marker => return None,
                Entry::Element(node) if node.name == name => return Some(*node),
                Entry::Element(_) => {}
            }
        }
        None
    }

    pub(super) fn formatting_position(&self, id: NodeId) -> Option<usize> {
        self.formatting
            .iter()
            .rposition(|entry| matches!(entry, Entry::Element(node) if node.id == id))
    }

    pub(super) fn remove_from_formatting(&mut self, id: NodeId) {
        if let Some(index) = self.formatting_position(id) {
            self.formatting.remove(index);
        }
    }
}
