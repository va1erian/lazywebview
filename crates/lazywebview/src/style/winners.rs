//! The winning declaration of each property for one element, and how a
//! CSS-wide keyword in it reads.

use crate::css::value::{Keyword as K, Value};
use crate::css::{Declaration, PropertyId};

use super::index::Entry;

/// A property's cascaded value, CSS-wide keywords resolved.
#[derive(Debug, Clone, Copy)]
pub enum Specified<'a> {
    /// Nothing declared it.
    None,
    Inherit,
    Initial,
    /// A value, and the text its ranges index.
    Value(&'a Value, &'a str),
}

/// The winning declaration of every property for one element.
pub struct Winners<'a> {
    slots: [Option<(&'a Value, &'a str)>; PropertyId::COUNT],
}

impl<'a> Winners<'a> {
    pub fn new() -> Self {
        Winners {
            slots: [None; PropertyId::COUNT],
        }
    }

    pub fn set(&mut self, property: PropertyId, value: &'a Value, source: &'a str) {
        if let Some(slot) = self.slots.get_mut(property.index()) {
            *slot = Some((value, source));
        }
    }

    /// Lets the declarations of `entries` of one importance win.
    pub fn rules(&mut self, entries: &'a [Entry<'a>], important: bool) {
        for entry in entries {
            self.declarations(&entry.rule.declarations, entry.source, important);
        }
    }

    /// Lets `declarations` of one importance win.
    pub fn declarations(
        &mut self,
        declarations: &'a [Declaration],
        source: &'a str,
        important: bool,
    ) {
        for declaration in declarations.iter().filter(|d| d.important == important) {
            self.set(declaration.property, &declaration.value, source);
        }
    }

    pub fn get(&self, property: PropertyId) -> Specified<'a> {
        match self.slots.get(property.index()).copied().flatten() {
            None => Specified::None,
            Some((Value::Keyword(K::Inherit), _)) => Specified::Inherit,
            Some((Value::Keyword(K::Initial), _)) => Specified::Initial,
            // `revert` would roll back to the UA origin; treating it as
            // `unset` is right whenever the UA sheet does not set the
            // property, which is nearly always.
            Some((Value::Keyword(K::Unset | K::Revert | K::RevertLayer), _)) => {
                if property.inherited() {
                    Specified::Inherit
                } else {
                    Specified::Initial
                }
            }
            Some((value, source)) => Specified::Value(value, source),
        }
    }
}
