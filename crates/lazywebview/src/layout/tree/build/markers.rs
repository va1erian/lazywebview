//! List markers: each `list-item` box gets a [`BoxKind::Marker`] first
//! child carrying the string `list::marker_text` (C4) makes for its
//! ordinal, or none when that string is empty (`list-style-type: none`).
//!
//! Ordinals count the items of one list element in document order: from
//! `<ol start>` (or 1), down from the item count for `<ol reversed>`, and
//! an item's `value` sets its own and the following ones (HTML §4.4.5,
//! §4.4.8).
//!
//! [`BoxKind::Marker`]: crate::layout::tree::BoxKind::Marker

use crate::dom::{Document, NodeId, known};
use crate::layout::list;
use crate::layout::tree::{BoxTree, MarkerText};
use crate::style::ComputedStyle;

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
        item: NodeId,
        style: &ComputedStyle,
        tree: &mut BoxTree,
    ) -> Option<MarkerText> {
        let ordinal = self.ordinal(document, item);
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

    fn ordinal(&mut self, document: &Document, item: NodeId) -> i64 {
        let list = document.parent(item).unwrap_or(item);
        if self.lists.last().is_none_or(|&(open, _, _)| open != list) {
            let (start, step) = numbering(document, list);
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

/// The first ordinal of `list` and the step between items.
fn numbering(document: &Document, list: NodeId) -> (i64, i64) {
    let Some(element) = document.element(list).filter(|e| e.is_html(known::OL)) else {
        return (1, 1);
    };
    let reversed = element.attribute(known::REVERSED).is_some();
    let start = element.attribute(known::START).and_then(parse_integer);
    if !reversed {
        return (start.unwrap_or(1), 1);
    }
    let items = document
        .children(list)
        .filter(|&child| {
            document
                .element(child)
                .is_some_and(|e| e.is_html(known::LI))
        })
        .count();
    (
        start.unwrap_or_else(|| i64::try_from(items).unwrap_or(i64::MAX)),
        -1,
    )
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
