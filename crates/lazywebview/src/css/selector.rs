//! Selectors, stored for right-to-left matching.
//!
//! A complex selector `div.a > p` is kept as its components from the right:
//! `[Type(p), Combinator(Child), Type(div), Class(a)]`, so matching starts
//! at the element being styled and walks out. `*` is an empty compound.
//! Pseudo-classes the engine never matches in a static render (`:hover`,
//! `:focus`, `:visited`) and pseudo-elements (no generated content yet)
//! parse to [`Simple::Never`] rather than failing the whole rule, which
//! keeps the rest of a selector list working as in a browser. Valid
//! selectors the engine cannot evaluate (`:has()`, `:lang()`) parse to
//! [`Simple::Unsupported`], which never matches either but, unlike `Never`,
//! does not turn `:not(…)` into a match. The parser is in
//! `selector_parse.rs`, matching in `style/matching.rs`.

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

    fn counts(self) -> [u32; 3] {
        [
            self.0 >> 20,
            (self.0 >> 10) & Self::FIELD,
            self.0 & Self::FIELD,
        ]
    }

    /// The field-wise sum, each field saturating.
    pub fn plus(self, other: Specificity) -> Self {
        let [a, b, c] = self.counts();
        let [x, y, z] = other.counts();
        Specificity::new(a + x, b + y, c + z)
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

/// Whether an attribute selector's value compares case-insensitively.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttributeCase {
    /// `[name=v s]`, or an attribute HTML does not list.
    Sensitive,
    /// `[name=v i]`
    Insensitive,
    /// No flag on an attribute whose value HTML compares case-insensitively
    /// on HTML elements (`type`, `align`, `bgcolor`, …; HTML §4.16.2).
    Html,
}

/// `[name operator value flag]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributeSelector {
    /// Lower-cased.
    pub name: Box<str>,
    pub operator: AttributeMatch,
    pub value: Box<str>,
    pub case: AttributeCase,
}

/// `:nth-child(an+b)` and its relatives, `:first-child` and `:last-child`
/// included (`b = 1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Nth {
    pub a: i32,
    pub b: i32,
    /// Counted from the last sibling (`:nth-last-*`, `:last-*`).
    pub from_end: bool,
    /// Only siblings of the same type count (`*-of-type`).
    pub of_type: bool,
}

impl Nth {
    /// Whether the 1-based `position` is `a·n + b` for some n ≥ 0.
    pub fn matches(self, position: u32) -> bool {
        let (a, b, position) = (i64::from(self.a), i64::from(self.b), i64::from(position));
        if a == 0 {
            return position == b;
        }
        let steps = position - b;
        steps % a == 0 && steps / a >= 0
    }
}

/// One simple selector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Simple {
    /// A type selector, lower-cased.
    Type(Box<str>),
    Id(Box<str>),
    Class(Box<str>),
    Attribute(Box<AttributeSelector>),
    Nth(Nth),
    /// `:only-child`, `:only-of-type`.
    OnlyChild {
        of_type: bool,
    },
    /// `:root` (and `:scope`, which is the root outside a scoped rule).
    Root,
    /// `:empty`: no element children and no text.
    Empty,
    /// `:link`, `:any-link`: an `<a>`, `<area>` or `<link>` with `href`
    /// (nothing is ever visited).
    Link,
    /// `:not(…)`.
    Not(Box<[Selector]>),
    /// `:is(…)`, `:where(…)`, `:-webkit-any(…)`.
    Is(Box<[Selector]>),
    /// A pseudo-class or pseudo-element no element matches in a static
    /// render.
    Never,
    /// A selector the engine cannot evaluate. It matches nothing, and a
    /// `:not(…)` holding it matches nothing either.
    Unsupported,
}

impl Selector {
    /// Whether the selector holds a simple selector the engine cannot
    /// evaluate, an `:is(…)` argument included: a forgiving `:is` that
    /// never matches for it would still make an enclosing `:not` match.
    pub fn is_unsupported(&self) -> bool {
        self.components.iter().any(|component| match component {
            Component::Simple(Simple::Unsupported) => true,
            Component::Simple(Simple::Is(list)) => list.iter().any(Selector::is_unsupported),
            _ => false,
        })
    }
}

/// One component of a complex selector, rightmost first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Component {
    Simple(Simple),
    Combinator(Combinator),
}

/// A complex selector, at most
/// [`MAX_SELECTOR_COMPONENTS`](crate::limits::MAX_SELECTOR_COMPONENTS) long
/// counting the components of the selectors nested in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selector {
    pub components: Vec<Component>,
    pub specificity: Specificity,
}

impl Selector {
    /// The rightmost compound's simple selectors: what bucketing looks at.
    pub fn subject(&self) -> impl Iterator<Item = &Simple> {
        self.components
            .iter()
            .map_while(|component| match component {
                Component::Simple(simple) => Some(simple),
                Component::Combinator(_) => None,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specificity_orders_ids_over_classes_over_types() {
        assert!(Specificity::new(1, 0, 0) > Specificity::new(0, 1023, 1023));
        assert!(Specificity::new(0, 1, 0) > Specificity::new(0, 0, 1023));
        assert_eq!(Specificity::new(0, 5000, 0), Specificity::new(0, 1023, 0));
        assert_eq!(
            Specificity::new(1, 2, 3).plus(Specificity::new(0, 1022, 1)),
            Specificity::new(1, 1023, 4)
        );
    }

    #[test]
    fn nth_positions() {
        let nth = |a, b| Nth {
            a,
            b,
            from_end: false,
            of_type: false,
        };
        let odd = nth(2, 1);
        assert!(odd.matches(1) && odd.matches(3) && !odd.matches(2));
        let first_three = nth(-1, 3);
        assert!(first_three.matches(1) && first_three.matches(3) && !first_three.matches(4));
        assert!(nth(0, 2).matches(2) && !nth(0, 2).matches(4));
        assert!(!nth(i32::MIN, i32::MAX).matches(u32::MAX));
        assert!(!nth(i32::MAX, i32::MIN).matches(1));
    }
}
