//! Every bound the engine puts on what a page can make it do.
//!
//! A mail is written by a stranger, and the hosts ship with `panic = "abort"`
//! and a fixed-size worker stack, so nothing a page says may make the engine
//! recurse, allocate or loop without a limit. Each limit is here, once, with
//! the reason for its value; code elsewhere names the constant rather than
//! repeating a number. The corpus figures quoted come from the fourteen mails
//! of PLAN.md and the micro-fixtures' Chrome references.

/// Most elements the HTML tree builder keeps open at once, so the deepest
/// element of a document is this deep. A start tag that would open one more is
/// inserted as a leaf beside the deepest open element (a child of its parent)
/// and not opened, which keeps every scan of the stack of open elements
/// bounded. This is Chrome's `kMaximumHTMLParserDOMTreeDepth`; Chrome opens
/// the element and attaches it to its grandparent instead, so the `dom` layer
/// matches Chrome up to the cap and no further. The deepest mail (`m11`) is 72
/// elements deep, `table-nested-deep` 74.
pub const MAX_DOM_DEPTH: usize = 512;

/// Deepest box the box tree builder generates; content below it gets no box
/// (as if `display: none`). Layout recurses once or twice per box level, and
/// a stack overflow cannot be caught, so this, not [`MAX_DOM_DEPTH`], is what
/// bounds the layout stack: 3.5 times the deepest page we know.
/// [`crate::RENDER_STACK_BYTES`] is sized for it.
pub const MAX_BOX_DEPTH: usize = 256;

/// Most nodes a document may hold; the tree builder drops what comes after.
/// The largest mail has 2,166; this is about fifty times that, and keeps the
/// DOM, the styles and the box tree of a hostile page in the tens of MB.
pub const MAX_NODES: usize = 100_000;

/// Most bytes of CSS parsed from one document's `<style>` elements together;
/// the rest is ignored. Mail style sheets are tens of KB.
pub const MAX_STYLESHEET_BYTES: usize = 1024 * 1024;

/// Most bytes of one `style=` attribute that are parsed. The longest in the
/// corpus is under 1 KB; this leaves room for generated mail.
pub const MAX_STYLE_ATTRIBUTE_BYTES: usize = 32 * 1024;

/// Most style rules kept from one document. Matching is per element per rule
/// bucket, so this bounds cascade time on a page with a huge sheet.
pub const MAX_RULES: usize = 10_000;

/// Most simple selectors and combinators in one complex selector. Matching a
/// selector walks ancestors once per combinator; this keeps one match cheap.
pub const MAX_SELECTOR_COMPONENTS: usize = 64;

/// Deepest nesting of CSS blocks, functions and parentheses (`@media` inside
/// `@supports`, `calc((((…))))`) a CSS parser descends into; deeper input is
/// skipped as invalid. Real sheets nest two or three levels.
pub const MAX_CSS_NESTING: usize = 32;

/// Most attributes the tokenizer keeps from one tag; the rest are dropped.
/// Chrome has no limit, but a duplicate attribute is found by a linear scan,
/// so a tag with a hundred thousand of them would cost quadratic time. The
/// busiest tag in the corpus has under 30. (The tokenizer's own
/// `MAX_ATTRIBUTES` is to be replaced by this.)
pub const MAX_ATTRIBUTES: usize = 1024;

/// Most entries in the list of active formatting elements; the oldest go
/// first. Chrome has no bound, but each push compares against every entry, so
/// a page of `<b id=1><b id=2>…` would cost quadratic time. Real mail keeps a
/// handful. (Replaces `MAX_FORMATTING_ENTRIES` in `html/tree/format.rs`.)
pub const MAX_FORMATTING_ENTRIES: usize = 4096;

/// Most bytes of attributes that reopening formatting elements may copy in one
/// document; after that the reopened elements have none. Each of 100,000 nodes
/// could otherwise carry a copy of one huge attribute, turning a megabyte of
/// input into gigabytes. Mail attributes are tens of bytes. (Replaces
/// `MAX_CLONED_ATTRIBUTE_BYTES` in `html/tree/format.rs`.)
pub const MAX_CLONED_ATTRIBUTE_BYTES: usize = 4 * 1024 * 1024;

/// Most attributes an element may have to be compared with another for the
/// "Noah's Ark" rule (three equal formatting elements keep only the newest
/// two); an element with more is never equal to one. The comparison is
/// quadratic in the attribute count and real formatting elements have a few.
/// (Replaces `MAX_COMPARED_ATTRIBUTES` in `html/tree/format.rs`.)
pub const MAX_COMPARED_ATTRIBUTES: usize = 32;

/// Fragments one container's lines may hold, per piece, item and text byte of
/// its content: an inline box spanning many lines is cut once per line, so a
/// hostile page nesting boxes deep around a long text could otherwise make
/// depth × lines of them. Lines past the budget are laid out without the
/// inline boxes open across them. (Replaces `FRAGMENTS_PER_PIECE` in
/// `layout/inline/mod.rs`.)
pub const FRAGMENTS_PER_PIECE: usize = 8;

/// Largest `colspan`; larger values are clamped. The HTML spec's limit, which
/// Chrome follows.
pub const MAX_COLSPAN: u32 = 1000;

/// Largest `rowspan`; larger values are clamped (and a span is also cut at
/// the end of its row group). The HTML spec's limit, which Chrome follows.
pub const MAX_ROWSPAN: u32 = 65534;

/// Most slots (rows × columns) one table's grid may have; cells that would
/// grow it further are dropped. Spans make a grid much larger than its cell
/// count, and the grid is allocated, so it gets its own bound: a million
/// slots is far beyond the corpus (its biggest table has a few hundred).
pub const MAX_TABLE_SLOTS: usize = 1 << 20;

/// Largest natural image dimension the engine accepts from a host or from
/// `width`/`height` attributes, in CSS px; larger values are clamped.
pub const MAX_IMAGE_DIMENSION: f32 = 32_768.0;

/// Largest computed `font-size`, in CSS px: Chrome's
/// `kMaximumAllowedFontSize`, so a page asking for more matches Chrome.
pub const MAX_FONT_SIZE: f32 = 10_000.0;

/// Largest magnitude of any length or coordinate, in CSS px. f32 represents
/// every integer up to 2^24 exactly, so sums of clamped values stay exact
/// enough for 0.5 px tolerances, and no product of two of them overflows to
/// infinity.
pub const MAX_COORDINATE: f32 = 16_777_216.0;

/// Most distinct [`Space`](crate::layout::context::Space)s one box is laid out in.
/// The layout contract already makes a well-behaved page lay each box out
/// once or twice; this cap is what keeps a pathological one (percentage
/// heights at every level of 18 nested tables) from going exponential. A
/// request beyond it reuses the box's most recent layout.
pub const MAX_LAYOUTS_PER_BOX: usize = 4;

// Layout's bound must be the tighter one, and a single row of maximal
// colspans must fit in a grid.
const _: () = assert!(MAX_BOX_DEPTH < MAX_DOM_DEPTH);
const _: () = assert!(MAX_TABLE_SLOTS >= MAX_COLSPAN as usize);
// An element too big to compare must still be able to exist.
const _: () = assert!(MAX_COMPARED_ATTRIBUTES < MAX_ATTRIBUTES);

/// A length from the page, made safe for arithmetic: `NaN` becomes 0 and
/// anything else is clamped to ±[`MAX_COORDINATE`].
pub fn clamp_px(value: f32) -> f32 {
    if value.is_nan() {
        return 0.0;
    }
    value.clamp(-MAX_COORDINATE, MAX_COORDINATE)
}

/// A span attribute's value made usable: 0 becomes 1 and values above `max`
/// become `max`, as the HTML spec says for `colspan`. (`rowspan="0"` means
/// "to the end of the row group"; the table code resolves that first.)
pub fn clamp_span(value: u32, max: u32) -> u32 {
    // Not `clamp`, which panics when `max` is 0.
    value.max(1).min(max.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_px_handles_non_finite_values() {
        assert_eq!(clamp_px(f32::NAN), 0.0);
        assert_eq!(clamp_px(f32::INFINITY), MAX_COORDINATE);
        assert_eq!(clamp_px(f32::NEG_INFINITY), -MAX_COORDINATE);
        assert_eq!(clamp_px(12.5), 12.5);
    }

    #[test]
    fn clamped_coordinates_add_without_overflow() {
        let sum = clamp_px(f32::MAX) + clamp_px(f32::MAX);
        assert!(sum.is_finite());
        let product = clamp_px(f32::MAX) * clamp_px(f32::MAX);
        assert!(product.is_finite());
    }

    #[test]
    fn coordinate_limit_is_exact_in_f32() {
        assert_eq!(MAX_COORDINATE as u32, 1 << 24);
        assert_eq!((MAX_COORDINATE - 1.0) as u32, (1 << 24) - 1);
    }

    #[test]
    fn spans_are_at_least_one_and_at_most_the_limit() {
        assert_eq!(clamp_span(0, MAX_COLSPAN), 1);
        assert_eq!(clamp_span(5, MAX_COLSPAN), 5);
        assert_eq!(clamp_span(u32::MAX, MAX_COLSPAN), MAX_COLSPAN);
        assert_eq!(clamp_span(70_000, MAX_ROWSPAN), MAX_ROWSPAN);
        assert_eq!(clamp_span(0, 0), 1);
        assert_eq!(clamp_span(9, 0), 1);
    }
}
