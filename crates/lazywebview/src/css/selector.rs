//! Selectors, stored for right-to-left matching.
//!
//! A complex selector `div.a > p` is kept as its components from the right:
//! `[Type(p), Combinator(Child), Type(div), Class(a)]`, so matching starts
//! at the element being styled and walks out. Pseudo-classes the engine
//! never matches in a static render (`:hover`, `:focus`, `:visited`) parse
//! to [`Simple::Never`] rather than failing the whole rule, which keeps the
//! rest of a selector list working as in a browser.

/// `(ids, classes/attributes/pseudo-classes, types)`, packed so that
/// comparing two is comparing two integers. Each count saturates at 1023.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash)]
pub struct Specificity(pub u32);

impl Specificity {
    const FIELD: u32 = 1023;

    pub fn new(ids: u32, classes: u32, types: u32) -> Self {
        let field = |count: u32| count.min(Self::FIELD);
        Specificity((field(ids) << 20) | (field(classes) << 10) | field(types))
    }
}

/// How two compound selectors relate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Combinator {
    /// `a b`
    Descendant,
    /// `a > b`
    Child,
    /// `a + b`
    NextSibling,
    /// `a ~ b`
    SubsequentSibling,
}

/// How an attribute selector compares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttributeMatch {
    /// `[name]`
    Exists,
    /// `[name=v]`
    Equals,
    /// `[name~=v]`
    Word,
    /// `[name|=v]`
    DashPrefix,
    /// `[name^=v]`
    Prefix,
    /// `[name$=v]`
    Suffix,
    /// `[name*=v]`
    Substring,
}

/// One simple selector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Simple {
    /// `*`
    Universal,
    /// A type selector, lower-cased.
    Type(Box<str>),
    Id(Box<str>),
    Class(Box<str>),
    Attribute {
        /// Lower-cased.
        name: Box<str>,
        operator: AttributeMatch,
        value: Box<str>,
        /// `[name=v i]`
        case_insensitive: bool,
    },
    FirstChild,
    LastChild,
    /// `:nth-child(an+b)`
    NthChild {
        a: i32,
        b: i32,
    },
    /// `:link` and `:any-link`: an `<a>`, `<area>` or `<link>` with `href`.
    Link,
    /// `:not(…)` of a compound selector.
    Not(Vec<Simple>),
    /// A pseudo-class no element matches in a static render.
    Never,
}

/// One component of a complex selector, rightmost first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Component {
    Simple(Simple),
    Combinator(Combinator),
}

/// A complex selector, at most
/// [`MAX_SELECTOR_COMPONENTS`](crate::limits::MAX_SELECTOR_COMPONENTS) long.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selector {
    pub components: Vec<Component>,
    pub specificity: Specificity,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specificity_orders_ids_over_classes_over_types() {
        assert!(Specificity::new(1, 0, 0) > Specificity::new(0, 1023, 1023));
        assert!(Specificity::new(0, 1, 0) > Specificity::new(0, 0, 1023));
        assert_eq!(Specificity::new(0, 5000, 0), Specificity::new(0, 1023, 0));
    }
}
