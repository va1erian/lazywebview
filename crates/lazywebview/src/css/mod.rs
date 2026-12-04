//! CSS parsing (PLAN.md, track B): style sheets from `<style>`, declaration
//! blocks from `style=` attributes.
//!
//! The contract is the two entry points and the types they produce. Both
//! take `&str` and return types defined here; `cssparser` tokenises and
//! splits rules and declarations (P0-1), and stays private to this module:
//! values, selectors and media queries are parsed by hand from its tokens.
//! Neither panics; malformed CSS is dropped the way the CSS Syntax spec
//! drops it, and input beyond
//! [`MAX_STYLESHEET_BYTES`](crate::limits::MAX_STYLESHEET_BYTES) /
//! [`MAX_STYLE_ATTRIBUTE_BYTES`](crate::limits::MAX_STYLE_ATTRIBUTE_BYTES) is
//! ignored by the caller, the cascade.
//!
//! The `_in` variants take the [`ParseMode`]: quirks mode's value quirks
//! and the UA sheet's internal keywords. A value that names text (a URL, a
//! font family) is a [`TextRange`](value::TextRange) into the text parsed:
//! [`Stylesheet::source`] for a sheet, the attribute for `style=`.

mod background;
mod color;
mod declaration;
mod font;
mod font_family;
mod image;
mod length;
mod longhand;
pub mod media;
mod named_colors;
mod offsets;
mod parser;
pub mod property;
pub mod selector;
mod selector_parse;
mod shorthand;
mod supports;
mod text_decoration;
mod tokens;
pub mod value;

pub use font_family::normalize as normalize_font_family;
pub use media::{MediaEnvironment, MediaQueryList};
pub use property::PropertyId;
pub use selector::Selector;
pub use tokens::ParseMode;
pub use value::Value;

/// `property: value [!important]`, shorthands already expanded.
#[derive(Debug, Clone, PartialEq)]
pub struct Declaration {
    pub property: PropertyId,
    pub value: Value,
    pub important: bool,
}

impl Declaration {
    pub fn new(property: PropertyId, value: Value) -> Self {
        Declaration {
            property,
            value,
            important: false,
        }
    }
}

/// An index into [`Stylesheet::media`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediaId(pub u32);

/// One `@media` block: its queries, and the block it is nested in (both
/// must match).
#[derive(Debug, Clone, PartialEq)]
pub struct MediaBlock {
    pub queries: MediaQueryList,
    pub parent: Option<MediaId>,
}

/// `selectors { declarations }`, possibly inside an `@media` block.
#[derive(Debug, Clone, PartialEq)]
pub struct StyleRule {
    pub selectors: Vec<Selector>,
    pub declarations: Vec<Declaration>,
    /// The innermost `@media` block the rule sits in.
    pub media: Option<MediaId>,
}

/// One style sheet: its rules in source order. `@font-face`, `@import`
/// and other at-rules are dropped when parsed (`@supports` blocks whose
/// condition holds are flattened into `rules`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stylesheet {
    pub rules: Vec<StyleRule>,
    pub media: Vec<MediaBlock>,
    /// The text parsed, which the values' text ranges index.
    pub source: Box<str>,
}

impl Stylesheet {
    /// Whether the `@media` block `id`, and every block around it, matches.
    pub fn media_matches(&self, id: Option<MediaId>, environment: &MediaEnvironment) -> bool {
        let mut next = id;
        // Each block's parent was pushed before it, so the chain is finite;
        // the bound only guards against a hand-built cycle.
        for _ in 0..=self.media.len() {
            let Some(id) = next else {
                return true;
            };
            let Some(block) = self.media.get(id.0 as usize) else {
                return false;
            };
            if !block.queries.matches(environment) {
                return false;
            }
            next = block.parent;
        }
        false
    }
}

/// Parses the text of one `<style>` element.
pub fn parse_stylesheet(css: &str) -> Stylesheet {
    parse_stylesheet_in(css, ParseMode::STANDARDS)
}

/// [`parse_stylesheet`] in a given mode.
pub fn parse_stylesheet_in(css: &str, mode: ParseMode) -> Stylesheet {
    let source: Box<str> = css.into();
    let mut sheet = Stylesheet::default();
    parser::parse_into(
        &mut sheet,
        tokens::Context {
            mode,
            source: &source,
        },
    );
    sheet.source = source;
    sheet
}

/// Parses a `style=` attribute's declarations, appending them to `out` in
/// source order. Appending lets the cascade reuse one buffer for the
/// thousands of `style=` attributes a mail has.
pub fn parse_declarations(css: &str, out: &mut Vec<Declaration>) {
    parse_declarations_in(css, ParseMode::STANDARDS, out);
}

/// [`parse_declarations`] in a given mode.
pub fn parse_declarations_in(css: &str, mode: ParseMode, out: &mut Vec<Declaration>) {
    let mut input = cssparser::Parser::new(css);
    input.set_nested_block_limit(u8::try_from(crate::limits::MAX_CSS_NESTING).unwrap_or(u8::MAX));
    declaration::parse_block(&mut input, tokens::Context { mode, source: css }, out);
}

/// Parses `css` as the value of `property` (a longhand or shorthand name),
/// appending what it sets to `out`: how presentational attributes that
/// take CSS (`<font face>`, `valign`) become declarations. Returns whether
/// the value was valid.
pub fn parse_value(property: &str, css: &str, mode: ParseMode, out: &mut Vec<Declaration>) -> bool {
    let mut input = cssparser::Parser::new(css);
    input.set_nested_block_limit(u8::try_from(crate::limits::MAX_CSS_NESTING).unwrap_or(u8::MAX));
    let context = tokens::Context { mode, source: css };
    declaration::parse_property(property, &mut input, context, out).is_ok()
}

/// The colour a CSS colour name names, given lower-cased.
pub fn named_color(name: &str) -> Option<crate::geom::Color> {
    named_colors::named_color(name).map(|packed| {
        let [_, r, g, b] = packed.to_be_bytes();
        crate::geom::Color { r, g, b, a: 255 }
    })
}

#[cfg(test)]
mod tests;
