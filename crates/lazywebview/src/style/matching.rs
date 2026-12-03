//! Selector matching, right to left.
//!
//! A failed match reports how far the search may skip, as Servo's matcher
//! does: when `a b > c` fails at `b`'s parent there is no point trying
//! `b` higher up, so the next try restarts from the nearest descendant
//! combinator, and a failure that no ancestor can fix stops the search.
//! With that, matching one selector walks each ancestor at most a few
//! times instead of once per combinator per ancestor.

use crate::css::selector::{
    AttributeCase, AttributeMatch, AttributeSelector, Combinator, Component, Selector, Simple,
};
use crate::dom::{Document, Element, Namespace, NodeId, known};

/// What matching needs besides the selector: the document and the sibling
/// positions computed once for it.
pub struct Matcher<'d> {
    pub document: &'d Document,
    /// Quirks mode: class and id selectors ignore ASCII case.
    pub quirks: bool,
    positions: Vec<Position>,
}

/// An element's 1-based place among its parent's element children.
#[derive(Debug, Clone, Copy, Default)]
struct Position {
    index: u32,
    from_end: u32,
}

/// Why a match failed, ordered by how much of the search it rules out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Matched,
    RestartFromClosestLaterSibling,
    RestartFromClosestDescendant,
    NotMatchedGlobally,
}

impl<'d> Matcher<'d> {
    pub fn new(document: &'d Document, quirks: bool) -> Self {
        let mut positions = vec![Position::default(); document.len()];
        for parent in document.descendants(document.root()) {
            let elements = || {
                document
                    .children(parent)
                    .filter(|&c| document.element(c).is_some())
            };
            let count = u32::try_from(elements().count()).unwrap_or(u32::MAX);
            for (index, child) in (1..).zip(elements()) {
                if let Some(slot) = positions.get_mut(child.index()) {
                    *slot = Position {
                        index,
                        from_end: count.saturating_sub(index) + 1,
                    };
                }
            }
        }
        Matcher {
            document,
            quirks,
            positions,
        }
    }

    /// Whether `selector` matches `node`.
    pub fn matches(&self, selector: &Selector, node: NodeId) -> bool {
        self.complex(&selector.components, node) == Outcome::Matched
    }

    fn complex(&self, components: &[Component], node: NodeId) -> Outcome {
        let split = components
            .iter()
            .position(|c| matches!(c, Component::Combinator(_)))
            .unwrap_or(components.len());
        let (compound, rest) = components.split_at(split);
        let Some(element) = self.document.element(node) else {
            return Outcome::NotMatchedGlobally;
        };
        let simples = compound.iter().filter_map(|c| match c {
            Component::Simple(simple) => Some(simple),
            Component::Combinator(_) => None,
        });
        for simple in simples {
            if !self.simple(simple, element, node) {
                return Outcome::RestartFromClosestLaterSibling;
            }
        }
        let Some((Component::Combinator(combinator), rest)) = rest.split_first() else {
            return Outcome::Matched;
        };
        let combinator = *combinator;
        let mut next = self.next_candidate(node, combinator);
        while let Some(candidate) = next {
            let outcome = self.complex(rest, candidate);
            match (outcome, combinator) {
                (Outcome::Matched | Outcome::NotMatchedGlobally, _)
                | (_, Combinator::NextSibling) => {
                    return outcome;
                }
                (_, Combinator::Child) => return Outcome::RestartFromClosestDescendant,
                (Outcome::RestartFromClosestDescendant, Combinator::SubsequentSibling) => {
                    return outcome;
                }
                _ => {}
            }
            next = self.next_candidate(candidate, combinator);
        }
        match combinator {
            Combinator::NextSibling | Combinator::SubsequentSibling => {
                Outcome::RestartFromClosestDescendant
            }
            Combinator::Child | Combinator::Descendant => Outcome::NotMatchedGlobally,
        }
    }

    /// The element a combinator leads to from `node`: its parent element or
    /// previous element sibling.
    fn next_candidate(&self, node: NodeId, combinator: Combinator) -> Option<NodeId> {
        let document = self.document;
        match combinator {
            Combinator::Child | Combinator::Descendant => document
                .parent(node)
                .filter(|&p| document.element(p).is_some()),
            Combinator::NextSibling | Combinator::SubsequentSibling => {
                let mut sibling = document.previous_sibling(node);
                while let Some(candidate) = sibling {
                    if document.element(candidate).is_some() {
                        return Some(candidate);
                    }
                    sibling = document.previous_sibling(candidate);
                }
                None
            }
        }
    }

    fn simple(&self, simple: &Simple, element: &Element, node: NodeId) -> bool {
        let document = self.document;
        match simple {
            Simple::Type(name) => document.names.text(element.name) == &**name,
            Simple::Id(id) => element
                .attribute(known::ID)
                .is_some_and(|value| self.same_name(value, id)),
            Simple::Class(class) => element.attribute(known::CLASS).is_some_and(|value| {
                value
                    .split_ascii_whitespace()
                    .any(|word| self.same_name(word, class))
            }),
            Simple::Attribute(attribute) => self.attribute(attribute, element),
            Simple::Nth(nth) => {
                nth.matches(self.position(node, element, nth.from_end, nth.of_type))
            }
            Simple::OnlyChild { of_type } => {
                self.position(node, element, false, *of_type) == 1
                    && self.position(node, element, true, *of_type) == 1
            }
            Simple::Root => document.parent(node) == Some(document.root()),
            Simple::Empty => document
                .children(node)
                .all(|child| document.text(child).is_some_and(str::is_empty)),
            Simple::Link => {
                element.namespace == Namespace::Html
                    && matches!(element.name, known::A | known::AREA | known::LINK)
                    && element.attribute(known::HREF).is_some()
            }
            Simple::Not(list) => !self.any(list, node),
            Simple::Is(list) => self.any(list, node),
            Simple::Never => false,
        }
    }

    fn any(&self, list: &[Selector], node: NodeId) -> bool {
        list.iter().any(|selector| self.matches(selector, node))
    }

    fn same_name(&self, value: &str, wanted: &str) -> bool {
        if self.quirks {
            value.eq_ignore_ascii_case(wanted)
        } else {
            value == wanted
        }
    }

    fn position(&self, node: NodeId, element: &Element, from_end: bool, of_type: bool) -> u32 {
        if !of_type {
            let position = self
                .positions
                .get(node.index())
                .copied()
                .unwrap_or_default();
            return if from_end {
                position.from_end
            } else {
                position.index
            };
        }
        let document = self.document;
        let step = |n| {
            if from_end {
                document.next_sibling(n)
            } else {
                document.previous_sibling(n)
            }
        };
        let mut position = 1u32;
        let mut sibling = step(node);
        while let Some(current) = sibling {
            if document
                .element(current)
                .is_some_and(|e| e.name == element.name)
            {
                position = position.saturating_add(1);
            }
            sibling = step(current);
        }
        position
    }

    fn attribute(&self, selector: &AttributeSelector, element: &Element) -> bool {
        let names = &self.document.names;
        let Some(value) = element
            .attributes
            .iter()
            .find(|a| names.text(a.name) == &*selector.name)
            .map(|a| a.value.as_str())
        else {
            return false;
        };
        let insensitive = match selector.case {
            AttributeCase::Sensitive => false,
            AttributeCase::Insensitive => true,
            AttributeCase::Html => element.namespace == Namespace::Html,
        };
        attribute_value_matches(selector.operator, value, &selector.value, insensitive)
    }
}

/// `[name op wanted]` against the attribute's `value`.
fn attribute_value_matches(
    operator: AttributeMatch,
    value: &str,
    wanted: &str,
    insensitive: bool,
) -> bool {
    let equal = |a: &str, b: &str| {
        if insensitive {
            a.eq_ignore_ascii_case(b)
        } else {
            a == b
        }
    };
    let prefix = |text: &str| {
        text.get(..wanted.len())
            .is_some_and(|start| equal(start, wanted))
    };
    match operator {
        AttributeMatch::Exists => true,
        AttributeMatch::Equals => equal(value, wanted),
        AttributeMatch::Word => {
            !wanted.is_empty()
                && !wanted.contains(|c: char| c.is_ascii_whitespace())
                && value
                    .split_ascii_whitespace()
                    .any(|word| equal(word, wanted))
        }
        AttributeMatch::DashPrefix => {
            prefix(value) && matches!(value.as_bytes().get(wanted.len()), None | Some(b'-'))
        }
        AttributeMatch::Prefix => !wanted.is_empty() && prefix(value),
        AttributeMatch::Suffix => {
            !wanted.is_empty()
                && value
                    .len()
                    .checked_sub(wanted.len())
                    .and_then(|start| value.get(start..))
                    .is_some_and(|end| equal(end, wanted))
        }
        AttributeMatch::Substring => {
            !wanted.is_empty()
                && if insensitive {
                    value
                        .as_bytes()
                        .windows(wanted.len())
                        .any(|window| window.eq_ignore_ascii_case(wanted.as_bytes()))
                } else {
                    value.contains(wanted)
                }
        }
    }
}

#[cfg(test)]
#[path = "matching_tests.rs"]
mod tests;
