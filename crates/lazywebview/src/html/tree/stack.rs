//! The stack of open elements: scopes, popping, and where nodes are
//! inserted (including foster parenting).

use super::format::MAX_CLONED_ATTRIBUTE_BYTES;
use super::{Builder, Insertion, Open, Start};
use crate::dom::{Attribute, LocalName, Namespace, NodeId, known};
use crate::limits::MAX_DOM_DEPTH;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Scope {
    Default,
    ListItem,
    Button,
    Table,
    Select,
}

/// The HTML spec's "special" category.
pub(super) fn is_special(node: Open) -> bool {
    let name = node.name;
    match node.namespace {
        Namespace::Html => matches!(
            name,
            known::ADDRESS
                | known::APPLET
                | known::AREA
                | known::ARTICLE
                | known::ASIDE
                | known::BASE
                | known::BASEFONT
                | known::BGSOUND
                | known::BLOCKQUOTE
                | known::BODY
                | known::BR
                | known::BUTTON
                | known::CAPTION
                | known::CENTER
                | known::COL
                | known::COLGROUP
                | known::DD
                | known::DETAILS
                | known::DIR
                | known::DIV
                | known::DL
                | known::DT
                | known::EMBED
                | known::FIELDSET
                | known::FIGCAPTION
                | known::FIGURE
                | known::FOOTER
                | known::FORM
                | known::FRAME
                | known::FRAMESET
                | known::H1
                | known::H2
                | known::H3
                | known::H4
                | known::H5
                | known::H6
                | known::HEAD
                | known::HEADER
                | known::HGROUP
                | known::HR
                | known::HTML
                | known::IFRAME
                | known::IMG
                | known::INPUT
                | known::KEYGEN
                | known::LI
                | known::LINK
                | known::LISTING
                | known::MAIN
                | known::MARQUEE
                | known::MENU
                | known::META
                | known::NAV
                | known::NOEMBED
                | known::NOFRAMES
                | known::NOSCRIPT
                | known::OBJECT
                | known::OL
                | known::P
                | known::PARAM
                | known::PLAINTEXT
                | known::PRE
                | known::SCRIPT
                | known::SEARCH
                | known::SECTION
                | known::SELECT
                | known::SOURCE
                | known::STYLE
                | known::SUMMARY
                | known::TABLE
                | known::TBODY
                | known::TD
                | known::TEMPLATE
                | known::TEXTAREA
                | known::TFOOT
                | known::TH
                | known::THEAD
                | known::TITLE
                | known::TR
                | known::TRACK
                | known::UL
                | known::WBR
                | known::XMP
        ),
        Namespace::MathMl => matches!(
            name,
            known::MI | known::MO | known::MN | known::MS | known::MTEXT | known::ANNOTATION_XML
        ),
        Namespace::Svg => matches!(name, known::FOREIGNOBJECT | known::DESC | known::TITLE),
    }
}

fn is_scope_boundary(scope: Scope, node: Open) -> bool {
    let html = node.namespace == Namespace::Html;
    match scope {
        Scope::Table => html && matches!(node.name, known::HTML | known::TABLE | known::TEMPLATE),
        Scope::Select => !(html && matches!(node.name, known::OPTGROUP | known::OPTION)),
        Scope::Default | Scope::ListItem | Scope::Button => {
            let default = match node.namespace {
                Namespace::Html => matches!(
                    node.name,
                    known::APPLET
                        | known::CAPTION
                        | known::HTML
                        | known::TABLE
                        | known::TD
                        | known::TH
                        | known::MARQUEE
                        | known::OBJECT
                        | known::TEMPLATE
                ),
                Namespace::MathMl | Namespace::Svg => is_special(node),
            };
            default
                || match scope {
                    Scope::ListItem => html && matches!(node.name, known::OL | known::UL),
                    Scope::Button => html && node.name == known::BUTTON,
                    _ => false,
                }
        }
    }
}

/// The elements whose end tags "generate implied end tags".
fn has_implied_end_tag(node: Open) -> bool {
    node.namespace == Namespace::Html
        && matches!(
            node.name,
            known::DD
                | known::DT
                | known::LI
                | known::OPTGROUP
                | known::OPTION
                | known::P
                | known::RB
                | known::RP
                | known::RT
                | known::RTC
        )
}

impl Builder<'_> {
    pub(super) fn current(&self) -> Option<Open> {
        self.stack.last().copied()
    }

    pub(super) fn current_is(&self, name: LocalName) -> bool {
        self.current().is_some_and(|node| node.is(name))
    }

    /// Whether `node` is on the stack: its recorded place first, then a scan.
    pub(super) fn is_open(&self, node: Open) -> bool {
        self.stack
            .get(node.depth)
            .is_some_and(|open| open.id == node.id)
            || self.stack.iter().rev().any(|open| open.id == node.id)
    }

    // --- Scopes ---

    pub(super) fn has_in_scope(&self, scope: Scope, name: LocalName) -> bool {
        self.has_in_scope_where(scope, |candidate| candidate == name)
    }

    /// Whether an HTML element whose name satisfies `matches` is in `scope`.
    pub(super) fn has_in_scope_where(
        &self,
        scope: Scope,
        matches: impl Fn(LocalName) -> bool,
    ) -> bool {
        for node in self.stack.iter().rev() {
            if node.namespace == Namespace::Html && matches(node.name) {
                return true;
            }
            if is_scope_boundary(scope, *node) {
                return false;
            }
        }
        false
    }

    /// Whether this very element is in scope.
    pub(super) fn node_in_scope(&self, scope: Scope, id: NodeId) -> bool {
        for node in self.stack.iter().rev() {
            if node.id == id {
                return true;
            }
            if is_scope_boundary(scope, *node) {
                return false;
            }
        }
        false
    }

    // --- Popping ---

    pub(super) fn pop(&mut self) {
        self.stack.pop();
    }

    /// Pops up to and including the first HTML element named `name`.
    pub(super) fn pop_until(&mut self, name: LocalName) {
        self.pop_until_where(|candidate| candidate == name);
    }

    /// Does nothing when no such element is open, which a page can arrange
    /// at the depth limit, where elements are inserted without being opened.
    pub(super) fn pop_until_where(&mut self, matches: impl Fn(LocalName) -> bool) {
        let target = self
            .stack
            .iter()
            .rposition(|node| node.namespace == Namespace::Html && matches(node.name));
        if let Some(index) = target {
            self.stack.truncate(index);
        }
    }

    /// Pops implied end tags, except those of `except`.
    pub(super) fn generate_implied_end_tags(&mut self, except: Option<LocalName>) {
        while let Some(node) = self.current() {
            if !has_implied_end_tag(node) || Some(node.name) == except {
                break;
            }
            self.stack.pop();
        }
    }

    /// "Clear the stack back to a table context" and its two siblings: pops
    /// until the current node is one of `stops` (or `html`, `template`).
    pub(super) fn clear_back_to(&mut self, stops: &[LocalName]) {
        while let Some(node) = self.current() {
            let stop = node.namespace == Namespace::Html
                && (stops.contains(&node.name)
                    || matches!(node.name, known::HTML | known::TEMPLATE));
            if stop {
                break;
            }
            self.stack.pop();
        }
    }

    /// "Close a p element".
    pub(super) fn close_p(&mut self) {
        self.generate_implied_end_tags(Some(known::P));
        self.pop_until(known::P);
    }

    pub(super) fn close_p_in_button_scope(&mut self) {
        if self.has_in_scope(Scope::Button, known::P) {
            self.close_p();
        }
    }

    // --- Inserting ---

    /// The parent and the sibling to insert before for a node that would be
    /// appended to `target`: where "the appropriate place for inserting a
    /// node" is, foster parenting included.
    pub(super) fn location_in(&self, target: Open) -> (NodeId, Option<NodeId>) {
        let table_like = target.namespace == Namespace::Html
            && matches!(
                target.name,
                known::TABLE | known::TBODY | known::TFOOT | known::THEAD | known::TR
            );
        if !(self.foster_parenting && table_like) {
            return (target.id, None);
        }
        let last_table = self.stack.iter().rposition(|node| node.is(known::TABLE));
        match last_table {
            Some(index) => {
                let table = self.stack.get(index).map_or(target.id, |node| node.id);
                match self.doc.parent(table) {
                    Some(parent) => (parent, Some(table)),
                    None => {
                        let above = index.checked_sub(1).and_then(|i| self.stack.get(i));
                        (above.map_or(self.doc.root(), |node| node.id), None)
                    }
                }
            }
            None => (self.stack.first().map_or(self.doc.root(), |n| n.id), None),
        }
    }

    /// Where a node goes. Once [`MAX_DOM_DEPTH`] elements are open, nothing
    /// nests deeper: it is attached as a sibling of the deepest one.
    pub(super) fn insertion_point(&self) -> (NodeId, Option<NodeId>) {
        // The content of a raw text element opened past the limit (see
        // `open_text_element`) belongs inside it.
        let target = if self.stack.len() >= MAX_DOM_DEPTH && self.mode != Insertion::Text {
            self.stack.get(MAX_DOM_DEPTH - 2)
        } else {
            self.stack.last()
        };
        match target {
            Some(target) => self.location_in(*target),
            None => (self.doc.root(), None),
        }
    }

    /// Creates an element and inserts it at the appropriate place without
    /// touching the stack.
    pub(super) fn create_and_insert(
        &mut self,
        name: LocalName,
        namespace: Namespace,
        attributes: Vec<Attribute>,
    ) -> Option<Open> {
        let id = self.doc.create_element(name, namespace, attributes)?;
        self.text_before_comment = None;
        let (parent, before) = self.insertion_point();
        self.doc.insert_before(parent, id, before);
        Some(Open {
            id,
            name,
            namespace,
            depth: self.stack.len(),
        })
    }

    /// The generic raw text algorithm's insertion: unlike [`insert_element`]
    /// it opens the element even at the depth limit, because its content must
    /// be read as text and its end tag pops it. It cannot nest (its content
    /// is text), so the stack grows by one at most.
    ///
    /// [`insert_element`]: Self::insert_element
    pub(super) fn open_text_element(&mut self, start: Start) -> bool {
        let Some(node) = self.create_and_insert(start.name, Namespace::Html, start.attributes)
        else {
            return false;
        };
        self.stack.push(node);
        true
    }

    /// Inserts and pushes an element; `None` when the document is full or
    /// the stack is at [`MAX_DOM_DEPTH`], in which case an element that
    /// could not be opened is still inserted, as a leaf, so scans of the
    /// stack (which the page controls the length of) stay bounded.
    pub(super) fn insert_element(
        &mut self,
        name: LocalName,
        namespace: Namespace,
        attributes: Vec<Attribute>,
    ) -> Option<Open> {
        let node = self.create_and_insert(name, namespace, attributes)?;
        if self.stack.len() >= MAX_DOM_DEPTH {
            return None;
        }
        self.stack.push(node);
        Some(node)
    }

    pub(super) fn insert_html_element(&mut self, start: Start) -> Option<Open> {
        self.insert_element(start.name, Namespace::Html, start.attributes)
    }

    /// Inserts an element that has no content: it is not left open.
    pub(super) fn insert_void_element(&mut self, start: Start) {
        if self.insert_html_element(start).is_some() {
            self.pop();
        }
    }

    /// An element with no attributes, as the implied `<html>`, `<head>`,
    /// `<body>`, `<tbody>`, `<tr>` and `<colgroup>` are.
    pub(super) fn insert_implied(&mut self, name: LocalName) -> Option<Open> {
        self.insert_element(name, Namespace::Html, Vec::new())
    }

    pub(super) fn insert_text(&mut self, text: &str) {
        let (parent, before) = self.insertion_point();
        if parent == self.doc.root() {
            return;
        }
        let previous = match before {
            Some(before) => self.doc.previous_sibling(before),
            None => self.doc.last_child(parent),
        };
        if previous.is_some() && previous == self.text_before_comment {
            self.text_before_comment = None;
            if let Some(node) = self.doc.create_text(text) {
                self.doc.insert_before(parent, node, before);
            }
            return;
        }
        self.doc.insert_text_before(parent, before, text);
    }

    /// A comment is not kept, but where it would go matters: the text node
    /// before it must not take the text after it.
    pub(super) fn insert_comment(&mut self) {
        let (parent, before) = self.insertion_point();
        let previous = match before {
            Some(before) => self.doc.previous_sibling(before),
            None => self.doc.last_child(parent),
        };
        self.text_before_comment = previous.filter(|&node| self.doc.text(node).is_some());
    }

    /// The element's attributes, copied, for "create an element for the
    /// token" on an element that is already in the tree. Empty once copies
    /// have used up [`MAX_CLONED_ATTRIBUTE_BYTES`].
    pub(super) fn clone_attributes(&mut self, id: NodeId) -> Vec<Attribute> {
        let Some(element) = self.doc.element(id) else {
            return Vec::new();
        };
        let size: usize = element
            .attributes
            .iter()
            .map(|attribute| attribute.value.len() + std::mem::size_of::<Attribute>())
            .sum();
        let total = self.cloned_attribute_bytes.saturating_add(size);
        if total > MAX_CLONED_ATTRIBUTE_BYTES {
            return Vec::new();
        }
        self.cloned_attribute_bytes = total;
        element.attributes.clone()
    }
}
