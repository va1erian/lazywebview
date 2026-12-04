//! Replaced elements (track C1): `<img>`, sized by CSS 2.1 §10.3.2 and
//! §10.6.2 from its `width`/`height` (the attributes reach layout as CSS,
//! through the cascade), its natural size from
//! [`Host::image_size`](crate::Host::image_size) (clamped to
//! [`MAX_IMAGE_DIMENSION`](crate::limits::MAX_IMAGE_DIMENSION)) and the ratio of that size, then constrained by
//! `min-*`/`max-*` keeping the ratio (§10.4's table).
//!
//! An image the host has no size for (not loaded, blocked, broken, or no
//! `src`) is drawn the way Chrome draws a broken image
//! (`inline-images-unloaded`):
//!
//! - With alt text, it is the alt text beside a 16 px icon, wrapping
//!   under it (`alt.rs`). An inline one ignores its `width` and `height`
//!   and shrinks to fit; a block-level one is sized like a block.
//! - Without, it is the box its `width` and `height` give, 16 px (the
//!   icon) on a side that has none; `alt=""` makes such a side 0.
//! - In quirks mode, one with alt text whose `width` and `height` are both
//!   set is that box too (Chrome keeps the size the page asked for); the
//!   alt text is not drawn in it.
//!
//! Inline layout lays the box out through [`LayoutContext::layout`] as an
//! atomic inline and aligns it by [`Laid::baselines`], which only the
//! alt-text box has.
//!
//! `object-fit` does not change the box; [`size::object_fit`] gives the
//! rectangle the image is painted in.

mod alt;
pub mod size;

#[cfg(test)]
mod tests;

use self::size::{Constraints, Natural, used_size};
use super::block::sizing;
use super::context::{Baselines, IntrinsicWidths, Laid, LayoutContext, Sizing, Space};
use super::fragment::{BoxEdges, FragmentKind};
use super::tree::BoxId;
use crate::dom::{NodeId, QuirksMode, known};
use crate::geom::{Edges, Point, Size};
use crate::limits::{MAX_COORDINATE, clamp_px};
use crate::style::computed::LengthAuto;
use crate::style::{ComputedStyle, Float, StyleId};

/// The broken-image icon Chrome shows, in CSS px.
const ICON: f32 = 16.0;

pub fn intrinsic_widths(cx: &mut LayoutContext<'_>, id: BoxId) -> IntrinsicWidths {
    let Some((node, style)) = parts(cx, id) else {
        return IntrinsicWidths::default();
    };
    let style = cx.styles.get(style);
    let pb = extras(style, 0.0);
    // Intrinsic widths ignore `width`, so they always follow the natural
    // size: the image's arrival can resize the columns around it.
    if cx.document.attribute(node, known::SRC).is_some() {
        cx.fragments.note_image_dependency(node);
    }
    let content = match source(cx, id, node, style) {
        Source::Alt(_) => alt::widths(cx, id),
        Source::Natural(natural) => {
            let mut constraints = Constraints::of(style, 0.0, None, pb);
            constraints.width = None;
            constraints.min_width = 0.0;
            constraints.max_width = MAX_COORDINATE;
            let width = used_size(natural, &constraints).width;
            IntrinsicWidths {
                min: width,
                max: width,
            }
        }
    };
    IntrinsicWidths {
        min: clamp_px(content.min + pb.0),
        max: clamp_px(content.max + pb.0),
    }
}

/// The alt text of image `id` when that is what it shows: the content
/// inline layout lays out for it.
pub fn alt_text<'d>(cx: &mut LayoutContext<'d>, id: BoxId) -> Option<&'d str> {
    let (node, style) = parts(cx, id)?;
    let style = cx.styles.get(style);
    match source(cx, id, node, style) {
        Source::Alt(text) => Some(text),
        Source::Natural(_) => None,
    }
}

pub fn layout(cx: &mut LayoutContext<'_>, id: BoxId, space: Space) -> Laid {
    let (node, style_id) = parts(cx, id).map_or((None, StyleId(0)), |(n, s)| (Some(n), s));
    let style = cx.styles.get(style_id);
    let base = space.containing_width;
    let pb = extras(style, base);
    let mut constraints = Constraints::of(style, base, space.containing_height, pb);
    if let Sizing::Exact(width) = space.sizing {
        constraints.width = Some(clamp_px(width - pb.0).max(0.0));
        (constraints.min_width, constraints.max_width) = (0.0, MAX_COORDINATE);
    }
    let fixed = constraints.width.is_some() && constraints.height.is_some();
    let source = node.map_or(Source::Natural(Natural::default()), |n| {
        source(cx, id, n, style)
    });
    let (content, alt) = match source {
        Source::Alt(_) => {
            let width = alt_width(cx, id, style, space, pb.0);
            let laid = alt::layout(cx, id, width);
            let height = alt_height(style, space, pb.1, laid.height);
            (Size { width, height }, Some(laid))
        }
        Source::Natural(natural) => (used_size(natural, &constraints), None),
    };
    if let Some(node) = node
        && (alt.is_some() || (!fixed && cx.document.attribute(node, known::SRC).is_some()))
    {
        cx.fragments.note_image_dependency(node);
    }
    let size = Size {
        width: clamp_px(content.width + pb.0),
        height: clamp_px(content.height + pb.1),
    };
    let (left, right) = sizing::inline_margins(cx, id, space, size.width);
    let edges = BoxEdges {
        margin: Edges {
            top: sizing::length_or_zero(style.margin.top, base),
            right,
            bottom: sizing::length_or_zero(style.margin.bottom, base),
            left,
        },
        border: sizing::border(style),
        padding: sizing::padding(style, base),
    };
    let origin = Point {
        x: clamp_px(edges.border.left + edges.padding.left),
        y: clamp_px(edges.border.top + edges.padding.top),
    };
    let (mut kids, baselines) = alt.map_or((Vec::new(), None), |laid| (laid.kids, laid.baselines));
    for kid in &mut kids {
        kid.offset.x = clamp_px(kid.offset.x + origin.x);
        kid.offset.y = clamp_px(kid.offset.y + origin.y);
    }
    let baselines = baselines.map(|b| Baselines {
        first: clamp_px(b.first + origin.y),
        last: clamp_px(b.last + origin.y),
    });
    let kind = FragmentKind::Box {
        layout_box: id,
        edges,
    };
    let fragment = cx.fragments.push(kind, node, style_id, size, &kids);
    Laid {
        fragment,
        size,
        margin: edges.margin,
        baselines,
    }
}

/// Whether `id` is an inline image shown as its alt text, whose `width`
/// and `height` therefore do not apply: intrinsic sizing must not apply
/// them either.
pub fn is_inline_alt_text(cx: &mut LayoutContext<'_>, id: BoxId) -> bool {
    let Some((node, style)) = parts(cx, id) else {
        return false;
    };
    let style = cx.styles.get(style);
    let inline = style.float != Float::None || style.display.is_inline_level();
    inline && matches!(source(cx, id, node, style), Source::Alt(_))
}

fn parts(cx: &LayoutContext<'_>, id: BoxId) -> Option<(NodeId, StyleId)> {
    let layout_box = cx.boxes.get(id)?;
    Some((layout_box.node?, layout_box.style))
}

/// What decides an image's size apart from CSS.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Source<'a> {
    /// Unknown size, with alt text to show instead.
    Alt(&'a str),
    Natural(Natural),
}

fn source<'d>(
    cx: &mut LayoutContext<'d>,
    id: BoxId,
    node: NodeId,
    style: &ComputedStyle,
) -> Source<'d> {
    if let Some(size) = image_size(cx, id, node) {
        return Source::Natural(Natural::of(size));
    }
    // A broken image's stand-in keeps no proportions: a `width` alone does
    // not scale the icon's height.
    let stand_in = |side: f32| {
        Source::Natural(Natural {
            ratio: None,
            ..Natural::of(Size {
                width: side,
                height: side,
            })
        })
    };
    let document = cx.document;
    let sized = document.quirks_mode == QuirksMode::Quirks
        && style.width != LengthAuto::Auto
        && style.height != LengthAuto::Auto;
    match document.attribute(node, known::ALT) {
        Some(alt) if !alt.is_empty() && !sized => Source::Alt(alt),
        Some("") => stand_in(0.0),
        _ => stand_in(ICON),
    }
}

/// The host's size for `node`'s image, asked once per box: intrinsic
/// sizing and layout both need it, and the host may decode to answer.
fn image_size(cx: &mut LayoutContext<'_>, id: BoxId, node: NodeId) -> Option<Size> {
    let index = id.index();
    if let Some(Some(known)) = cx.block_cache.image_sizes.get(index) {
        return *known;
    }
    let size = cx
        .document
        .attribute(node, known::SRC)
        .and_then(|url| cx.host.image_size(url));
    let cache = &mut cx.block_cache.image_sizes;
    if cache.len() < cx.boxes.len() {
        cache.resize(cx.boxes.len(), None);
    }
    if let Some(slot) = cache.get_mut(index) {
        *slot = Some(size);
    }
    size
}

/// Horizontal and vertical borders plus paddings.
fn extras(style: &ComputedStyle, base: f32) -> (f32, f32) {
    let border = sizing::border(style);
    let padding = sizing::padding(style, base);
    (
        clamp_px(border.left + border.right + padding.left + padding.right),
        clamp_px(border.top + border.bottom + padding.top + padding.bottom),
    )
}

/// The content width of an image shown as its alt text: a block-level
/// one's as a block's; an inline one shrinks to fit its content in the
/// available width.
fn alt_width(
    cx: &mut LayoutContext<'_>,
    id: BoxId,
    style: &ComputedStyle,
    space: Space,
    horizontal_extras: f32,
) -> f32 {
    if is_block_level(style) {
        // Sized like a block whatever space it is laid out in: block layout
        // asks images to fit their content, which suits a loaded one.
        let block = Space {
            sizing: Sizing::Stretch,
            ..space
        };
        return sizing::frame(cx, id, block).content_width();
    }
    let base = space.containing_width;
    let margins = sizing::length_or_zero(style.margin.left, base)
        + sizing::length_or_zero(style.margin.right, base);
    let available = clamp_px(space.available_width - margins - horizontal_extras);
    let content = alt::widths(cx, id);
    available.max(content.min).min(content.max).max(0.0)
}

/// The content height of an image shown as its alt text whose content is
/// `content` high: a block-level one's `height` applies.
fn alt_height(style: &ComputedStyle, space: Space, vertical_extras: f32, content: f32) -> f32 {
    if !is_block_level(style) {
        return content;
    }
    let height = sizing::used_height(style, space.containing_height, vertical_extras, content);
    clamp_px(height - vertical_extras).max(0.0)
}

fn is_block_level(style: &ComputedStyle) -> bool {
    style.float == Float::None && !style.display.is_inline_level()
}
