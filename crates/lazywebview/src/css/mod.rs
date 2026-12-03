//! CSS parsing (PLAN.md, track B): style sheets from `<style>`, declaration
//! blocks from `style=` attributes.
//!
//! The contract is the two entry points and the types they produce. Both
//! take `&str` and return types defined here, so whatever tokenizes inside
//! them (hand-written, or `cssparser` if P0-1's decision admits it) stays
//! private to this module. Neither panics; malformed CSS is dropped the way
//! the CSS Syntax spec drops it, and input beyond
//! [`MAX_STYLESHEET_BYTES`](crate::limits::MAX_STYLESHEET_BYTES) /
//! [`MAX_STYLE_ATTRIBUTE_BYTES`](crate::limits::MAX_STYLE_ATTRIBUTE_BYTES) is
//! ignored by the caller, the cascade.
//!
//! Until track B lands both return nothing.

pub mod media;
pub mod property;
pub mod selector;
pub mod value;

pub use media::{MediaEnvironment, MediaQueryList};
pub use property::PropertyId;
pub use selector::Selector;
pub use value::Value;

/// `property: value [!important]`, shorthands already expanded.
#[derive(Debug, Clone, PartialEq)]
pub struct Declaration {
    pub property: PropertyId,
    pub value: Value,
    pub important: bool,
}

/// An index into [`Stylesheet::media`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediaId(pub u32);

/// `selectors { declarations }`, possibly inside an `@media` block.
#[derive(Debug, Clone, PartialEq)]
pub struct StyleRule {
    pub selectors: Vec<Selector>,
    pub declarations: Vec<Declaration>,
    /// The `@media` condition the rule sits in; nested blocks are combined
    /// into one list by the parser.
    pub media: Option<MediaId>,
}

/// One style sheet: its rules in source order. `@font-face`, `@import`
/// and other at-rules are dropped when parsed (`@supports` blocks whose
/// condition holds are flattened into `rules`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stylesheet {
    pub rules: Vec<StyleRule>,
    pub media: Vec<MediaQueryList>,
}

/// Parses the text of one `<style>` element.
pub fn parse_stylesheet(css: &str) -> Stylesheet {
    let _ = css;
    Stylesheet::default()
}

/// Parses a `style=` attribute's declarations, appending them to `out` in
/// source order. Appending lets the cascade reuse one buffer for the
/// thousands of `style=` attributes a mail has.
pub fn parse_declarations(css: &str, out: &mut Vec<Declaration>) {
    let _ = (css, out);
}
