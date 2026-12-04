//! Sizing a box from its style: the functions every formatting context
//! calls (C1 for blocks and images, C2 for inline-blocks, C3 for tables and
//! cells, C4 for floats). CSS 2.1 §10.2–§10.7, CSS Sizing 3 §5.
//!
//! Everything here works in **border-box** px: `box-sizing` is applied
//! once, when a specified `width`, `height`, `min-*` or `max-*` is read, so
//! callers never convert. Every result is finite and every width
//! non-negative (lengths go through `LengthPercentage::resolve`, which
//! clamps, and results through [`clamp_px`]).
//!
//! The API, in the order a formatting context uses it:
//!
//! - [`frame`]: a box's used width, margins, borders and paddings from a
//!   [`Space`] (§10.3.3 for [`Sizing::Stretch`], shrink-to-fit §10.3.5 for
//!   [`Sizing::FitContent`], the parent's width for [`Sizing::Exact`]).
//! - [`inline_margins`]: the horizontal margins of a box whose border-box
//!   width is already decided (a replaced element, a table), with `auto`
//!   margins and the `-webkit-center`/`-webkit-right` alignment of
//!   `<center>` and `align` resolved as Chrome does.
//! - [`contribution`]: what a box adds to its parent's min-/max-content
//!   width: its [`IntrinsicWidths`] with its own `width`/`min-width`/
//!   `max-width` and margins applied.
//! - [`definite_height`], [`used_height`]: `height`, `min-height`,
//!   `max-height`, percentages against a definite containing height.
//! - [`border`], [`padding`]: the used edges.

use super::super::context::{IntrinsicWidths, LayoutContext, Sizing, Space};
use super::super::fragment::BoxEdges;
use super::super::replaced;
use super::super::tree::{BoxId, BoxKind};
use crate::geom::{Edges, Point};
use crate::limits::{MAX_COORDINATE, clamp_px};
use crate::style::computed::{LengthAuto, LengthPercentage, MaxSize};
use crate::style::{BoxSizing, ComputedStyle, Direction, Float, TextAlign};

/// A box's horizontal geometry, and its vertical margins, borders and
/// paddings: everything about its box but its height.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Frame {
    /// The border-box width.
    pub width: f32,
    /// Used margins: horizontal ones with `auto` resolved, vertical ones as
    /// computed (`auto` is 0); the parent collapses those.
    pub margin: Edges<f32>,
    pub border: Edges<f32>,
    pub padding: Edges<f32>,
}

impl Frame {
    /// The content-box width.
    pub fn content_width(&self) -> f32 {
        (self.width - self.horizontal_extras()).max(0.0)
    }

    /// Left and right borders and paddings together.
    pub fn horizontal_extras(&self) -> f32 {
        clamp_px(self.border.left + self.border.right + self.padding.left + self.padding.right)
    }

    /// Top and bottom borders and paddings together.
    pub fn vertical_extras(&self) -> f32 {
        clamp_px(self.border.top + self.border.bottom + self.padding.top + self.padding.bottom)
    }

    /// Where the content box starts, from the border box's top-left.
    pub fn content_origin(&self) -> Point {
        Point {
            x: clamp_px(self.border.left + self.padding.left),
            y: clamp_px(self.border.top + self.padding.top),
        }
    }

    /// The edges a [`FragmentKind::Box`](super::super::fragment::FragmentKind)
    /// carries.
    pub fn edges(&self) -> BoxEdges {
        BoxEdges {
            margin: self.margin,
            border: self.border,
            padding: self.padding,
        }
    }
}

/// Used border widths: as computed, never negative.
pub fn border(style: &ComputedStyle) -> Edges<f32> {
    map(style.border_width, |w| clamp_px(w).max(0.0))
}

/// Used paddings, percentages against `containing_width` (vertical ones
/// too, CSS 2.1 §8.4). Intrinsic sizing passes 0, which makes percentages
/// count as 0 as [`IntrinsicWidths`] specifies.
pub fn padding(style: &ComputedStyle, containing_width: f32) -> Edges<f32> {
    map(style.padding, |p| p.resolve(containing_width).max(0.0))
}

/// The used width, margins, borders and paddings of the non-replaced box
/// `id` in `space`.
///
/// - `Stretch` (a block in flow, §10.3.3): `width: auto` fills the
///   available width less the margins; `min-width`/`max-width` clamp it
///   (§10.4), and a clamped or specified width is then placed with
///   [`inline_margins`].
/// - `FitContent` (floats, inline-blocks, tables, §10.3.5):
///   `width: auto` is `min(max(min-content, available), max-content)` from
///   [`LayoutContext::intrinsic_widths`], then clamped.
/// - `Exact(w)`: `w`, whatever the style says.
pub fn frame(cx: &mut LayoutContext<'_>, id: BoxId, space: Space) -> Frame {
    let styles = cx.styles;
    let Some(style) = cx.boxes.get(id).map(|b| styles.get(b.style)) else {
        return Frame::default();
    };
    let base = space.containing_width;
    let mut frame = Frame {
        width: 0.0,
        margin: map(style.margin, |m| length_or_zero(m, base)),
        border: border(style),
        padding: padding(style, base),
    };
    let extras = frame.horizontal_extras();
    let room = clamp_px(space.available_width - frame.margin.left - frame.margin.right);
    let specified = match style.width {
        LengthAuto::Auto => None,
        LengthAuto::Length(width) => Some(border_box(width.resolve(base), style, extras)),
    };
    frame.width = match (space.sizing, specified) {
        (Sizing::Exact(width), _) => width,
        (_, Some(width)) => clamp_width(style, base, extras, width),
        (Sizing::Stretch, None) => {
            let filled = room.max(extras);
            let clamped = clamp_width(style, base, extras, filled);
            if clamped == filled {
                // `auto` margins are 0 and the box fills its line.
                return frame.with_width(filled);
            }
            clamped
        }
        (Sizing::FitContent, None) => {
            // Intrinsic widths count percentage paddings as 0; shrink-to-fit
            // fits the content and then adds the used ones, as Chrome does
            // (`inline-atomic-percent-edges`).
            let percent = clamp_px(extras - intrinsic_extras(style)).max(0.0);
            let intrinsic = cx.intrinsic_widths(id);
            let min = clamp_px(intrinsic.min + percent);
            let max = clamp_px(intrinsic.max + percent);
            let fit = room.max(min).min(max).max(extras);
            clamp_width(style, base, extras, fit)
        }
    };
    let (left, right) = inline_margins(cx, id, space, frame.width);
    frame.margin.left = left;
    frame.margin.right = right;
    frame
}

impl Frame {
    fn with_width(mut self, width: f32) -> Frame {
        self.width = clamp_px(width).max(0.0);
        self
    }
}

/// The used left and right margins of box `id` whose border-box width is
/// `width`, in `space`.
///
/// For a block-level box in flow, `auto` margins share what is left of the
/// available width (§10.3.3); a box wider than its container overflows at
/// the end, not on both sides (in ltr Chrome keeps `auto` margins at 0). With both margins set, a parent whose
/// `text-align` is `-webkit-center` or `-webkit-right` (`<center>`,
/// `align=center`) centres or right-aligns the box anyway
/// (`table-align-nested-quirks`); otherwise the end margin is the one
/// over-constrained: in a right-to-left containing block the box sits on
/// the right (`block-rtl-fixed-width`). An over-constrained right margin
/// keeps its computed value, as `getComputedStyle` reports it.
/// Floats, inline-level and out-of-flow boxes resolve `auto` to 0
/// (§10.3.5, §10.3.9, and §10.3.7 with every inset `auto`), and so does
/// `Exact` sizing.
pub fn inline_margins(cx: &LayoutContext<'_>, id: BoxId, space: Space, width: f32) -> (f32, f32) {
    let styles = cx.styles;
    let Some(style) = cx.boxes.get(id).map(|b| styles.get(b.style)) else {
        return (0.0, 0.0);
    };
    let base = space.containing_width;
    let left = length_or_zero(style.margin.left, base);
    let right = length_or_zero(style.margin.right, base);
    let in_flow = style.float == Float::None
        && !style.display.is_inline_level()
        && !super::positioned::is_out_of_flow(style);
    if !in_flow || matches!(space.sizing, Sizing::Exact(_)) {
        return (left, right);
    }
    let parent = parent_style(cx, id);
    let free = clamp_px(space.available_width - width - left - right);
    match parent.map(|p| p.inherited.text_align) {
        Some(TextAlign::WebkitCenter) if free > 0.0 && !has_auto(style) => {
            return (clamp_px(left + free / 2.0), clamp_px(right + free / 2.0));
        }
        Some(TextAlign::WebkitRight) if free > 0.0 && !has_auto(style) => {
            return (clamp_px(left + free), right);
        }
        _ => {}
    }
    let rtl = parent.is_some_and(|p| p.inherited.direction == Direction::Rtl);
    let (start, end, start_margin, end_margin) = if rtl {
        (style.margin.right, style.margin.left, right, left)
    } else {
        (style.margin.left, style.margin.right, left, right)
    };
    let (start_margin, end_margin) = match (start, end) {
        (LengthAuto::Auto, LengthAuto::Auto) => {
            let start = (free / 2.0).max(0.0);
            (start, clamp_px(free - start))
        }
        (LengthAuto::Auto, _) => (free.max(0.0), end_margin),
        (_, LengthAuto::Auto) => (start_margin, free.max(0.0)),
        _ if rtl => (start_margin, clamp_px(end_margin + free)),
        _ => (start_margin, end_margin),
    };
    // §10.3.3: a box wider than its container treats `auto` margins as 0
    // and over-constrains the end one, which Chrome reports only in rtl
    // (in ltr the end margin keeps its computed value).
    let (start_margin, end_margin) = if rtl && free < 0.0 {
        let start_margin = if start == LengthAuto::Auto {
            0.0
        } else {
            start_margin
        };
        let end_margin = clamp_px(space.available_width - width - start_margin);
        (start_margin, end_margin)
    } else {
        (start_margin, end_margin)
    };
    if rtl {
        (end_margin, start_margin)
    } else {
        (start_margin, end_margin)
    }
}

fn has_auto(style: &ComputedStyle) -> bool {
    style.margin.left == LengthAuto::Auto || style.margin.right == LengthAuto::Auto
}

fn parent_style<'a>(cx: &LayoutContext<'a>, id: BoxId) -> Option<&'a ComputedStyle> {
    let parent = cx.boxes.parent(id)?;
    Some(cx.styles.get(cx.boxes.get(parent)?.style))
}

/// What box `id` adds to its parent's min-/max-content width: its margin
/// box. Its [`IntrinsicWidths`] (border box, `width: auto`), replaced by an
/// absolute `width` if it has one, clamped by absolute `min-width` and
/// `max-width`, plus absolute margins.
///
/// Percentages have no base during intrinsic sizing and count as `auto`
/// (`none` for `max-width`), with two exceptions Chrome makes:
///
/// - A table's `width` is a minimum against its min-content width
///   (`table-min-content-wins`).
/// - A replaced element with a percentage `width` or `max-width` can
///   shrink to nothing: its min-content contribution is 0 (CSS Sizing 3
///   §5.2.2, "compressible"), which is what lets `max-width: 100%` images
///   sit in narrow table cells.
pub fn contribution(cx: &mut LayoutContext<'_>, id: BoxId) -> IntrinsicWidths {
    let styles = cx.styles;
    let Some((kind, style)) = cx.boxes.get(id).map(|b| (b.kind, styles.get(b.style))) else {
        return IntrinsicWidths::default();
    };
    let extras = intrinsic_extras(style);
    if kind == BoxKind::Replaced && replaced::ignores_own_width(cx, id) {
        return outer(cx.intrinsic_widths(id), style);
    }
    let absolute_width = match style.width {
        LengthAuto::Length(width) if width.is_absolute() => Some(width.px),
        _ => None,
    };
    let (mut min, mut max) = match absolute_width {
        Some(width) if kind == BoxKind::Table => {
            let width = border_box(width, style, extras).max(cx.intrinsic_widths(id).min);
            (width, width)
        }
        Some(width) => {
            let width = border_box(width, style, extras);
            (width, width)
        }
        None => {
            let intrinsic = cx.intrinsic_widths(id);
            (intrinsic.min, intrinsic.max)
        }
    };
    let (low, high) = width_limits(style, None, extras);
    min = min.min(high).max(low);
    max = max.min(high).max(low);
    if kind == BoxKind::Replaced && is_compressible(style) {
        min = 0.0;
    }
    outer(IntrinsicWidths { min, max }, style)
}

/// Left and right borders and paddings as intrinsic sizing sees them:
/// percentages count as 0.
fn intrinsic_extras(style: &ComputedStyle) -> f32 {
    let border = border(style);
    let padding = padding(style, 0.0);
    clamp_px(border.left + border.right + padding.left + padding.right)
}

/// A border-box contribution plus the box's absolute margins.
fn outer(widths: IntrinsicWidths, style: &ComputedStyle) -> IntrinsicWidths {
    let margins =
        clamp_px(length_or_zero(style.margin.left, 0.0) + length_or_zero(style.margin.right, 0.0));
    IntrinsicWidths {
        min: clamp_px(widths.min + margins).max(0.0),
        max: clamp_px(widths.max + margins).max(0.0),
    }
}

fn is_compressible(style: &ComputedStyle) -> bool {
    let width = matches!(style.width, LengthAuto::Length(w) if !w.is_absolute());
    let max_width = matches!(style.max_width, MaxSize::Length(w) if !w.is_absolute());
    width || max_width
}

/// The border-box height `style` fixes, if it fixes one: an absolute
/// `height`, or a percentage of a definite `containing_height`, clamped by
/// `min-height`/`max-height`. `None` means the height depends on the
/// content (`auto`, or a percentage of an indefinite height, §10.5).
/// `extras` is the box's top and bottom borders and paddings.
pub fn definite_height(
    style: &ComputedStyle,
    containing_height: Option<f32>,
    extras: f32,
) -> Option<f32> {
    let height = match style.height {
        LengthAuto::Auto => return None,
        LengthAuto::Length(height) => resolve_height(height, containing_height)?,
    };
    Some(clamp_height(
        style,
        containing_height,
        extras,
        border_box(height, style, extras),
    ))
}

/// The used border-box height: [`definite_height`] if there is one, else
/// the content height plus `extras`, clamped by `min-height` and
/// `max-height` (§10.6.3, §10.7).
pub fn used_height(
    style: &ComputedStyle,
    containing_height: Option<f32>,
    extras: f32,
    content_height: f32,
) -> f32 {
    definite_height(style, containing_height, extras).unwrap_or_else(|| {
        clamp_height(
            style,
            containing_height,
            extras,
            clamp_px(content_height.max(0.0) + extras),
        )
    })
}

fn resolve_height(height: LengthPercentage, containing_height: Option<f32>) -> Option<f32> {
    if height.is_absolute() {
        return Some(height.resolve(0.0));
    }
    containing_height.map(|base| height.resolve(base))
}

/// `height` clamped by `max-height` then `min-height` (min wins, §10.7).
fn clamp_height(
    style: &ComputedStyle,
    containing_height: Option<f32>,
    extras: f32,
    height: f32,
) -> f32 {
    let max = match style.max_height {
        MaxSize::Length(max) => resolve_height(max, containing_height)
            .map_or(MAX_COORDINATE, |max| border_box(max, style, extras)),
        MaxSize::None => MAX_COORDINATE,
    };
    let min = match style.min_height {
        LengthAuto::Length(min) => {
            resolve_height(min, containing_height).map_or(0.0, |min| border_box(min, style, extras))
        }
        LengthAuto::Auto => 0.0,
    };
    height.min(max).max(min).max(extras)
}

/// `width` clamped by `max-width` then `min-width` (min wins, §10.4),
/// percentages against `base`.
pub(in crate::layout) fn clamp_width(
    style: &ComputedStyle,
    base: f32,
    extras: f32,
    width: f32,
) -> f32 {
    let (min, max) = width_limits(style, Some(base), extras);
    width.min(max).max(min)
}

/// The border-box `min-width` and `max-width`, never below `extras`.
/// Without a `base` (intrinsic sizing) percentages are `auto` and `none`.
fn width_limits(style: &ComputedStyle, base: Option<f32>, extras: f32) -> (f32, f32) {
    let resolve = |length: LengthPercentage| match base {
        Some(base) => Some(length.resolve(base)),
        None => length.is_absolute().then_some(length.px),
    };
    let max = match style.max_width {
        MaxSize::Length(max) => {
            resolve(max).map_or(MAX_COORDINATE, |max| border_box(max, style, extras))
        }
        MaxSize::None => MAX_COORDINATE,
    };
    let min = match style.min_width {
        LengthAuto::Length(min) => resolve(min).map_or(0.0, |min| border_box(min, style, extras)),
        LengthAuto::Auto => 0.0,
    };
    (min.max(extras), max.max(extras))
}

/// A specified `width`/`height`-like value as a border-box size, given the
/// box's borders and paddings on that axis (`extras`): `box-sizing` decides
/// whether they are added, and a border box is never smaller than them.
pub(in crate::layout) fn border_box(value: f32, style: &ComputedStyle, extras: f32) -> f32 {
    let value = clamp_px(value).max(0.0);
    clamp_px(match style.box_sizing {
        BoxSizing::ContentBox => value + extras,
        BoxSizing::BorderBox => value.max(extras),
    })
}

/// A margin, `auto` as 0.
pub(in crate::layout) fn length_or_zero(length: LengthAuto, base: f32) -> f32 {
    match length {
        LengthAuto::Auto => 0.0,
        LengthAuto::Length(length) => length.resolve(base),
    }
}

fn map<T: Copy, U>(edges: Edges<T>, f: impl Fn(T) -> U) -> Edges<U> {
    Edges {
        top: f(edges.top),
        right: f(edges.right),
        bottom: f(edges.bottom),
        left: f(edges.left),
    }
}
