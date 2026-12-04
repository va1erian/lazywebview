//! Replaced elements (track C1): `<img>`, sized by CSS 2.1 §10.3.2 and
//! §10.6.2 from its `width`/`height` (the attributes reach layout as CSS,
//! through the cascade), its natural size from
//! [`Host::image_size`](crate::Host::image_size) (clamped to
//! [`MAX_IMAGE_DIMENSION`](crate::limits::MAX_IMAGE_DIMENSION)) and the ratio of that size, then constrained by
//! `min-*`/`max-*` keeping the ratio (§10.4's table).
//!
//! An image the host has no size for (not loaded, blocked, broken, or no
//! `src`) is laid out the way Chrome lays out a broken image: an empty box
//! of the size the page gives it, or its alt text beside a 16 px icon,
//! wrapping under it (`alt.rs`); `unloaded.rs` says which, and with what
//! `width` and `height`. An inline alt-text box shrinks to fit, as does an
//! inline-block or floated one with an `auto` width; any other is sized
//! like a block.
//!
//! Inline layout lays the box out through [`LayoutContext::layout`] as an
//! atomic inline and aligns it by [`Laid::baselines`], which only the
//! alt-text box and an unloaded image laid out as its fallback content
//! have.
//!
//! `object-fit` does not change the box; [`size::object_fit`] gives the
//! rectangle the image is painted in.

mod alt;
pub mod size;
mod unloaded;

#[cfg(test)]
mod tests;

use self::size::{Constraints, Natural, used_size};
use self::unloaded::{Fallback, Shown, unloaded};
use super::block::sizing;
use super::context::{Baselines, IntrinsicWidths, Laid, LayoutContext, Sizing, Space};
use super::fragment::{BoxEdges, FragmentKind};
use super::tree::BoxId;
use crate::dom::{NodeId, known};
use crate::geom::{Edges, Point, Size};
use crate::limits::{MAX_COORDINATE, clamp_px};
use crate::style::computed::{LengthAuto, MaxSize};
use crate::style::{ComputedStyle, Display, Float, StyleId};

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
        Source::Alt { .. } => alt::widths(cx, id),
        Source::Natural { natural, sizes, .. } => {
            let mut constraints = Constraints::of(style, sizes, 0.0, None, pb);
            // The caller applies the image's own `width` and its limits,
            // taking a percentage as `auto`; when the width is not the
            // image's own (`ignores_own_width`), that is done here.
            let own = sizes.0 == style.width;
            if own || !is_absolute(sizes.0) {
                constraints.width = None;
            }
            if own || !is_absolute(style.min_width) {
                constraints.min_width = 0.0;
            }
            if own || !matches!(style.max_width, MaxSize::Length(l) if l.is_absolute()) {
                constraints.max_width = MAX_COORDINATE;
            }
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
        Source::Alt { text, .. } => Some(text),
        Source::Natural { .. } => None,
    }
}

pub fn layout(cx: &mut LayoutContext<'_>, id: BoxId, space: Space) -> Laid {
    let (node, style_id) = parts(cx, id).map_or((None, StyleId(0)), |(n, s)| (Some(n), s));
    let style = cx.styles.get(style_id);
    let base = space.containing_width;
    let pb = extras(style, base);
    let source = node.map_or(Source::loaded(Natural::default(), style), |n| {
        source(cx, id, n, style)
    });
    let mut fallback_baseline = None;
    let (content, alt, fixed) = match source {
        Source::Alt { ratio, .. } => {
            let width = alt_width(cx, id, style, space, pb.0);
            let laid = alt::layout(cx, id, width);
            let height = alt_height(style, space, pb.1, laid.height, ratio.map(|r| width / r));
            (Size { width, height }, Some(laid), false)
        }
        Source::Natural {
            natural,
            sizes,
            fallback,
            fills,
        } => {
            let mut constraints = Constraints::of(style, sizes, base, space.containing_height, pb);
            // A stand-in's width is the container's, not the page's: the
            // image's arrival still resizes it.
            let filled = fills && constraints.width.is_none();
            if let Sizing::Exact(width) = space.sizing {
                constraints.width = Some(clamp_px(width - pb.0).max(0.0));
                (constraints.min_width, constraints.max_width) = (0.0, MAX_COORDINATE);
            } else if filled {
                let block = Space {
                    sizing: Sizing::Stretch,
                    ..space
                };
                constraints.width = Some(sizing::frame(cx, id, block).content_width());
            }
            // Sides quirks mode copied (`unloaded.rs`) do not fix the box:
            // the image's arrival still resizes it.
            let fixed = !filled
                && constraints.width.is_some()
                && constraints.height.is_some()
                && sizes == (style.width, style.height);
            let mut content = used_size(natural, &constraints);
            if let Some(fallback) = fallback.filter(|f| f.by_ratio) {
                // The content is the minimum of an `auto` height while
                // `min-height` is `auto`; `max-height` caps it and the
                // baseline (`inline-images-unloaded-baseline`).
                let height = fallback.height().min(constraints.max_height);
                if sizes.1 == LengthAuto::Auto && style.min_height == LengthAuto::Auto {
                    content.height = content.height.max(height);
                }
                fallback_baseline = Some(height);
            } else if let Some(fallback) = fallback {
                let baseline = fallback.sized_baseline(sizes.1, style.max_height, content.height);
                fallback_baseline = Some(baseline);
            }
            (content, None, fixed)
        }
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
    let (mut kids, baselines) = alt.map_or_else(
        || {
            let baselines = fallback_baseline.map(|b| Baselines { first: b, last: b });
            (Vec::new(), baselines)
        },
        |laid| (laid.kids, laid.baselines),
    );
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

/// Whether `id` is an image whose own `width` does not apply: an unloaded
/// inline one, or one whose `width` quirks mode took from its `height`
/// (`unloaded.rs`). Intrinsic sizing must not apply it either.
pub fn ignores_own_width(cx: &mut LayoutContext<'_>, id: BoxId) -> bool {
    let Some((node, style)) = parts(cx, id) else {
        return false;
    };
    let style = cx.styles.get(style);
    match source(cx, id, node, style) {
        Source::Alt { .. } => style.display == Display::Inline,
        Source::Natural { sizes, .. } => sizes.0 != style.width,
    }
}

fn parts(cx: &LayoutContext<'_>, id: BoxId) -> Option<(NodeId, StyleId)> {
    let layout_box = cx.boxes.get(id)?;
    Some((layout_box.node?, layout_box.style))
}

/// What decides an image's size apart from CSS.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Source<'a> {
    /// Unknown size, with alt text to show instead, and the ratio its
    /// `width` and `height` attributes give that box.
    Alt { text: &'a str, ratio: Option<f32> },
    /// A natural size (or an unloaded image's stand-in for one), the
    /// `width` and `height` the box is laid out with, and the fallback
    /// content an unloaded one is laid out as.
    Natural {
        natural: Natural,
        sizes: (LengthAuto, LengthAuto),
        fallback: Option<Fallback>,
        /// A stand-in, which Chrome lays out as a block container: a
        /// block-level one without a `width` is as wide as a block
        /// (`inline-images-unloaded-block`).
        fills: bool,
    },
}

impl Source<'_> {
    fn loaded(natural: Natural, style: &ComputedStyle) -> Self {
        Source::Natural {
            natural,
            sizes: (style.width, style.height),
            fallback: None,
            fills: false,
        }
    }
}

fn source<'d>(
    cx: &mut LayoutContext<'d>,
    id: BoxId,
    node: NodeId,
    style: &ComputedStyle,
) -> Source<'d> {
    if let Some(size) = image_size(cx, id, node) {
        return Source::loaded(Natural::of(size), style);
    }
    let unloaded = unloaded(cx.document, node, style);
    match unloaded.shown {
        Shown::Alt { text, ratio } => Source::Alt { text, ratio },
        Shown::Box { natural, fallback } => Source::Natural {
            natural,
            sizes: (unloaded.width, unloaded.height),
            fallback: Some(fallback),
            fills: false,
        },
        Shown::StandIn { side } => Source::Natural {
            natural: Natural {
                ratio: None,
                ..Natural::of(Size {
                    width: side,
                    height: side,
                })
            },
            sizes: (unloaded.width, unloaded.height),
            fallback: None,
            fills: is_block_level(style),
        },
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

fn is_absolute(length: LengthAuto) -> bool {
    matches!(length, LengthAuto::Length(length) if length.is_absolute())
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
/// one's as a block's, as is a floated or inline-block one's with a
/// `width`; any other shrinks to fit its content in the available width.
fn alt_width(
    cx: &mut LayoutContext<'_>,
    id: BoxId,
    style: &ComputedStyle,
    space: Space,
    horizontal_extras: f32,
) -> f32 {
    let keeps_width = style.display != Display::Inline && style.width != LengthAuto::Auto;
    if is_block_level(style) || keeps_width {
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
/// `content` high: unless it is inline, its `height` applies, and with
/// none, the attributes' ratio makes it at least `proportional` high.
fn alt_height(
    style: &ComputedStyle,
    space: Space,
    vertical_extras: f32,
    content: f32,
    proportional: Option<f32>,
) -> f32 {
    if style.display == Display::Inline {
        return content;
    }
    let content = content.max(proportional.unwrap_or(0.0));
    let height = sizing::used_height(style, space.containing_height, vertical_extras, content);
    clamp_px(height - vertical_extras).max(0.0)
}

fn is_block_level(style: &ComputedStyle) -> bool {
    style.float == Float::None && !style.display.is_inline_level()
}
