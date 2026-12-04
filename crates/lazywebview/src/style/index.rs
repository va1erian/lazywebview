//! Rules bucketed by their subject's most selective simple selector, so an
//! element is only tested against rules that could match it: those keyed by
//! its id, one of its classes, its tag, and the universal rest.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use crate::css::selector::{Selector, Simple, Specificity};
use crate::css::{MediaEnvironment, StyleRule, Stylesheet};
use crate::dom::{Element, Names, known};
use crate::limits::MAX_RULES;

/// One selector of one rule.
#[derive(Debug, Clone, Copy)]
pub struct Entry<'s> {
    pub selector: &'s Selector,
    pub rule: &'s StyleRule,
    /// The text the rule's values' ranges index.
    pub source: &'s str,
    pub specificity: Specificity,
    /// Position in the cascade among rules of the same origin.
    pub order: u32,
}

/// Buffers [`RuleIndex::candidates`] reuses from one element to the next.
#[derive(Default)]
pub struct Scratch {
    /// A class or id folded to lower case.
    key: String,
    /// The class buckets already visited, by address, so `class="a a"`
    /// applies `.a` once without comparing every pair of classes.
    seen: HashSet<usize>,
}

/// The rules of one origin.
#[derive(Debug, Default)]
pub struct RuleIndex<'s> {
    by_id: HashMap<Cow<'s, str>, Vec<Entry<'s>>>,
    by_class: HashMap<Cow<'s, str>, Vec<Entry<'s>>>,
    by_type: HashMap<&'s str, Vec<Entry<'s>>>,
    universal: Vec<Entry<'s>>,
    /// Quirks mode: ids and classes are keyed lower-case.
    fold_case: bool,
    rules: usize,
    entries: u32,
}

impl<'s> RuleIndex<'s> {
    pub fn new(fold_case: bool) -> Self {
        RuleIndex {
            fold_case,
            ..RuleIndex::default()
        }
    }

    /// Adds the rules of `sheet` whose `@media` matches, up to
    /// [`MAX_RULES`] in the index.
    pub fn add(&mut self, sheet: &'s Stylesheet, media: &MediaEnvironment) {
        for rule in &sheet.rules {
            if self.rules >= MAX_RULES {
                return;
            }
            if !sheet.media_matches(rule.media, media) {
                continue;
            }
            self.rules += 1;
            for selector in &rule.selectors {
                let order = self.entries;
                self.entries = self.entries.saturating_add(1);
                let entry = Entry {
                    selector,
                    rule,
                    source: &sheet.source,
                    specificity: selector.specificity,
                    order,
                };
                self.insert(entry);
            }
        }
    }

    fn insert(&mut self, entry: Entry<'s>) {
        let mut id = None;
        let mut class = None;
        let mut tag = None;
        for simple in entry.selector.subject() {
            match simple {
                Simple::Id(name) => id = Some(&**name),
                Simple::Class(name) => class = class.or(Some(&**name)),
                Simple::Type(name) => tag = Some(&**name),
                Simple::Never | Simple::Unsupported => return,
                _ => {}
            }
        }
        let fold = |name: &'s str| -> Cow<'s, str> {
            if self.fold_case {
                Cow::Owned(name.to_ascii_lowercase())
            } else {
                Cow::Borrowed(name)
            }
        };
        let bucket = match (id, class, tag) {
            (Some(id), _, _) => self.by_id.entry(fold(id)).or_default(),
            (None, Some(class), _) => self.by_class.entry(fold(class)).or_default(),
            (None, None, Some(tag)) => self.by_type.entry(tag).or_default(),
            (None, None, None) => &mut self.universal,
        };
        bucket.push(entry);
    }

    /// Calls `found` with every entry that may match `element`.
    pub fn candidates(
        &self,
        element: &Element,
        names: &Names,
        scratch: &mut Scratch,
        found: &mut dyn FnMut(&Entry<'s>),
    ) {
        let mut each =
            |bucket: Option<&Vec<Entry<'s>>>| bucket.into_iter().flatten().for_each(&mut *found);
        if !self.by_id.is_empty()
            && let Some(id) = element.attribute(known::ID)
        {
            each(self.by_id.get(self.key(id, &mut scratch.key)));
        }
        if !self.by_class.is_empty()
            && let Some(classes) = element.attribute(known::CLASS)
        {
            scratch.seen.clear();
            for class in classes.split_ascii_whitespace() {
                let bucket = self.by_class.get(self.key(class, &mut scratch.key));
                if let Some(bucket) = bucket
                    && scratch.seen.insert(std::ptr::from_ref(bucket) as usize)
                {
                    each(Some(bucket));
                }
            }
        }
        each(self.by_type.get(names.text(element.name)));
        each(Some(&self.universal));
    }

    fn key<'k>(&self, name: &'k str, scratch: &'k mut String) -> &'k str {
        if self.fold_case {
            scratch.clear();
            scratch.push_str(name);
            scratch.make_ascii_lowercase();
            scratch
        } else {
            name
        }
    }
}
