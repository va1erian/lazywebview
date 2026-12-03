//! List markers: each `list-item` box gets a [`BoxKind::Marker`] first
//! child carrying the string `list::marker_text` (C4) makes for its
//! ordinal, or none when that string is empty (`list-style-type: none`).
//!
//! Ordinals count the list items (`display: list-item`) of one list in
//! document order: the nearest
//! `ol`, `ul` or `menu` ancestor (an item's parent when it has none, HTML
//! §4.4.8's list owner, so `<ol><div><li>` counts in the `ol`), from
//! `<ol start>` (or 1), down from the item count for `<ol reversed>`, and
//! an item's `value` sets its own and the following ones (HTML §4.4.5,
//! §4.4.8).
//!
//! [`BoxKind::Marker`]: crate::layout::tree::BoxKind::Marker

use crate::dom::{Document, Edge, NodeId, known};
use crate::layout::list;
use crate::layout::tree::{BoxTree, MarkerText};
use crate::limits::MAX_BOX_DEPTH;
use crate::style::{ComputedStyle, Display, Styles};

/// The counter of each list element that has items open around the walk.
#[derive(Debug, Default)]
pub struct Counters {
    /// The list element, the next ordinal and the step, innermost last.
    lists: Vec<(NodeId, i64, i64)>,
    /// Reused for each marker's string.
    text: String,
}

impl Counters {
    /// The marker of list item `item` styled `style`, stored in `tree`;
    /// `None` when it has no text.
    pub fn marker(
        &mut self,
        document: &Document,
        styles: &Styles,
        item: NodeId,
        style: &ComputedStyle,
        tree: &mut BoxTree,
    ) -> Option<MarkerText> {
        let ordinal = self.ordinal(document, styles, item);
        self.text.clear();
        list::marker_text(style.inherited.list_style_type, ordinal, &mut self.text);
        (!self.text.is_empty()).then(|| tree.push_marker_text(&self.text))
    }

    /// Forgets the counter of `node` when the walk leaves it.
    pub fn close(&mut self, node: NodeId) {
        if self.lists.last().is_some_and(|&(list, _, _)| list == node) {
            self.lists.pop();
        }
    }

    fn ordinal(&mut self, document: &Document, styles: &Styles, item: NodeId) -> i64 {
        let list = owner(document, item);
        if self.lists.last().is_none_or(|&(open, _, _)| open != list) {
            let (start, step) = numbering(document, styles, list);
            self.lists.push((list, start, step));
        }
        let value = document
            .attribute(item, known::VALUE)
            .and_then(parse_integer);
        let Some((_, next, step)) = self.lists.last_mut() else {
            return 1;
        };
        let ordinal = value.unwrap_or(*next);
        *next = ordinal.saturating_add(*step);
        ordinal
    }
}

/// The list `item` counts in. The walk up is bounded: items deeper than
/// [`MAX_BOX_DEPTH`] have no box, so a list further up is never theirs.
fn owner(document: &Document, item: NodeId) -> NodeId {
    document
        .ancestors(item)
        .take(MAX_BOX_DEPTH)
        .find(|&node| is_list(document, node))
        .or_else(|| document.parent(item))
        .unwrap_or(item)
}

fn is_list(document: &Document, node: NodeId) -> bool {
    document
        .element(node)
        .is_some_and(|e| e.is_html(known::OL) || e.is_html(known::UL) || e.is_html(known::MENU))
}

/// The first ordinal of `list` and the step between items.
fn numbering(document: &Document, styles: &Styles, list: NodeId) -> (i64, i64) {
    let Some(element) = document.element(list).filter(|e| e.is_html(known::OL)) else {
        return (1, 1);
    };
    let reversed = element.attribute(known::REVERSED).is_some();
    let start = element.attribute(known::START).and_then(parse_integer);
    if !reversed {
        return (start.unwrap_or(1), 1);
    }
    (
        start.unwrap_or_else(|| i64::try_from(items(document, styles, list)).unwrap_or(i64::MAX)),
        -1,
    )
}

/// The list items `list` owns: those with no nearer list around them, and
/// a block box (`display: none` hides an item and what is in it; an `img`
/// or `br` is never one).
fn items(document: &Document, styles: &Styles, list: NodeId) -> usize {
    let mut count = 0;
    let mut walk = document.traverse(list);
    while let Some(edge) = walk.next() {
        let Edge::Open(node) = edge else {
            continue;
        };
        if node == list {
            continue;
        }
        let display = styles.of(node).map(|style| styles.get(style).display);
        let never_items = document
            .element(node)
            .is_some_and(|e| e.is_html(known::IMG) || e.is_html(known::BR));
        if never_items || is_list(document, node) || matches!(display, None | Some(Display::None)) {
            walk.skip_subtree();
        } else if display == Some(Display::ListItem) {
            count += 1;
        }
    }
    count
}

/// The HTML spec's "rules for parsing integers": optional white space and
/// sign, then digits; what follows them is ignored. Saturates instead of
/// overflowing.
fn parse_integer(text: &str) -> Option<i64> {
    let text = text.trim_start_matches([' ', '\t', '\n', '\x0C', '\r']);
    let (negative, digits) = match text.as_bytes().first() {
        Some(b'-') => (true, text.get(1..)?),
        Some(b'+') => (false, text.get(1..)?),
        _ => (false, text),
    };
    let mut value: i64 = 0;
    let mut any = false;
    for digit in digits.bytes().take_while(u8::is_ascii_digit) {
        any = true;
        value = value
            .saturating_mul(10)
            .saturating_add(i64::from(digit - b'0'));
    }
    any.then_some(if negative { -value } else { value })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_count_in_their_nearest_list() {
        let mut page = crate::layout::block::fixture::Page::new();
        let list = page.element_with(page.body, known::OL, &[(known::START, "5")], |_| {});
        let first = page.element(list, known::LI, |_| {});
        let wrapper = page.element(list, known::DIV, |_| {});
        let wrapped = page.element(wrapper, known::LI, |_| {});
        let nested = page.element(wrapped, known::UL, |_| {});
        let inner = page.element(nested, known::LI, |_| {});
        let last = page.element(list, known::LI, |_| {});
        let styles = page.styles();
        let mut counters = Counters::default();
        let document = &page.document;
        let mut ordinals = vec![
            counters.ordinal(document, &styles, first),
            counters.ordinal(document, &styles, wrapped),
            counters.ordinal(document, &styles, inner),
        ];
        counters.close(nested);
        ordinals.push(counters.ordinal(document, &styles, last));
        assert_eq!(ordinals, [5, 6, 1, 7]);
    }

    #[test]
    fn a_reversed_list_counts_down_from_the_items_it_owns() {
        let mut page = crate::layout::block::fixture::Page::new();
        let list = page.element_with(page.body, known::OL, &[(known::REVERSED, "")], |_| {});
        let wrapper = page.element(list, known::DIV, |_| {});
        let first = page.element(wrapper, known::LI, |_| {});
        page.element(list, known::LI, |s| s.display = Display::None);
        let nested = page.element(list, known::UL, |_| {});
        page.element(nested, known::LI, |_| {});
        page.element(list, known::IMG, |s| s.display = Display::ListItem);
        let last = page.element(list, known::LI, |_| {});
        let styles = page.styles();
        let mut counters = Counters::default();
        let document = &page.document;
        let ordinals = [first, last].map(|item| counters.ordinal(document, &styles, item));
        assert_eq!(items(document, &styles, list), 2);
        assert_eq!(ordinals, [2, 1]);
    }

    #[test]
    fn integers_parse_like_html_attributes() {
        assert_eq!(parse_integer(" 42px"), Some(42));
        assert_eq!(parse_integer("-3"), Some(-3));
        assert_eq!(parse_integer("+7"), Some(7));
        assert_eq!(parse_integer("x1"), None);
        assert_eq!(parse_integer(""), None);
        assert_eq!(parse_integer("-"), None);
        assert_eq!(parse_integer("99999999999999999999999"), Some(i64::MAX));
    }
}
