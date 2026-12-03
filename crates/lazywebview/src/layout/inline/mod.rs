//! The inline formatting context (track C2): CSS 2.1 §9.4.2, §10.8, §16.
//!
//! Owns: white-space collapsing across inline boxes, `text-transform`,
//! line breaking ([`breaks`]), measuring through the host (cache the
//! words you measure in [`Cache`]; never re-measure), line boxes and their
//! height from `line-height` and `vertical-align`, `text-align` (including
//! justify, recorded as [`FragmentKind::Text`](super::fragment::FragmentKind)'s
//! `justify`), `text-indent`, letter and word spacing, inline boxes split
//! across lines, atomic inlines (inline-blocks, inline tables and images
//! through [`LayoutContext::layout`] with
//! [`Sizing::FitContent`](super::context::Sizing)), the quirks-mode
//! line-height rules, and shortening lines beside floats by asking the
//! [`FloatContext`] (a float met mid-line is placed with
//! [`FloatContext::place`]).
//!
//! `block/` calls [`layout`] for a container whose children are inline
//! ([`LayoutBox::inline_content`](super::tree::LayoutBox)) and
//! [`intrinsic_widths`] from its own intrinsic sizing.

pub mod breaks;

use super::context::{Baselines, IntrinsicWidths, LayoutContext};
use super::float::FloatContext;
use super::fragment::Child;
use super::tree::BoxId;
use crate::geom::Point;

/// C2's per-render memo (measured words, shaped runs), held by the
/// [`LayoutContext`].
#[derive(Debug, Default)]
pub struct Cache {}

/// One block container's inline content to lay out.
pub struct Lines<'f> {
    /// The block container whose children are inline-level.
    pub container: BoxId,
    /// The container's content-box width: the line length before floats.
    pub width: f32,
    /// The container's content-box top-left in the coordinates of the
    /// formatting context's root, which is where `floats` measures from.
    pub origin: Point,
    pub floats: &'f mut FloatContext,
}

/// What laying out the lines gave.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinesLaid {
    /// From the content-box top to the bottom of the last line box.
    pub height: f32,
    /// `None` when there is no line box (only collapsed white space).
    pub baselines: Option<Baselines>,
}

/// Lays out the inline content of `lines.container`, appending one
/// [`FragmentKind::Line`](super::fragment::FragmentKind) per line box to
/// `out`, offset from the container's content-box top-left.
pub fn layout(cx: &mut LayoutContext<'_>, lines: Lines<'_>, out: &mut Vec<Child>) -> LinesLaid {
    let _ = (cx, lines, out);
    LinesLaid {
        height: 0.0,
        baselines: None,
    }
}

/// The min-content (widest unbreakable run, atomic inlines included) and
/// max-content (longest line with no soft wrap) widths of a container's
/// inline content, without its own padding and borders.
pub fn intrinsic_widths(cx: &mut LayoutContext<'_>, container: BoxId) -> IntrinsicWidths {
    let _ = (cx, container);
    IntrinsicWidths::default()
}
