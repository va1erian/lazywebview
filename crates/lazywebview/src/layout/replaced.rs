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
//! - With alt text, it is the text after a 16 px icon, one line high. An
//!   inline one ignores its `width` and `height` (Chrome lays the text out
//!   as an inline box); a block-level one is sized like a block. The box is
//!   atomic here, so long alt text does not wrap.
//! - Without, it is the box its `width` and `height` give, 16 px (the
//!   icon) on a side that has none; `alt=""` makes such a side 0.
//! - In quirks mode, one with alt text whose `width` and `height` are both
//!   set is that box too (Chrome keeps the size the page asked for); the
//!   alt text is not drawn in it.
//!
//! Inline layout (C2) needs nothing special for any of these: it lays the
//! box out through [`LayoutContext::layout`] as an atomic inline and aligns
//! it by [`Laid::baselines`], which only the alt-text box has.
//!
//! `object-fit` does not change the box; [`size::object_fit`] gives the
//! rectangle the image is painted in.

pub mod size;

#[cfg(test)]
mod tests;

use self::size::{Constraints, Natural, used_size};
use super::block::sizing;
use super::context::{Baselines, IntrinsicWidths, Laid, LayoutContext, Sizing, Space};
use super::fragment::{BoxEdges, Child, FragmentKind};
use super::tree::BoxId;
use crate::dom::{NodeId, QuirksMode, known};
use crate::geom::{Edges, Point, Size};
use crate::host::{FontId, FontRequest};
use crate::limits::{MAX_COORDINATE, clamp_px};
use crate::style::computed::LengthAuto;
use crate::style::{ComputedStyle, Float, FontStyle, StyleId};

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
    let width = match source(cx, id, node, style) {
        Source::Alt(text) => alt_line(cx, style, text).size().width,
        Source::Natural(natural) => {
            let mut constraints = Constraints::of(style, 0.0, None, pb);
            constraints.width = None;
            constraints.min_width = 0.0;
            constraints.max_width = MAX_COORDINATE;
            used_size(natural, &constraints).width
        }
    };
    let width = clamp_px(width + pb.0);
    IntrinsicWidths {
        min: width,
        max: width,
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
        Source::Alt(text) => {
            let line = alt_line(cx, style, text);
            (
                alt_box(cx, id, style, space, line, pb.1),
                Some((text, line)),
            )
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
    let text = alt.map(|(text, line)| alt_fragment(cx, style_id, text, line, origin));
    let kids = text.as_ref().map(|(child, _)| *child);
    let kind = FragmentKind::Box {
        layout_box: id,
        edges,
    };
    let fragment = cx
        .fragments
        .push(kind, node, style_id, size, kids.as_slice());
    Laid {
        fragment,
        size,
        margin: edges.margin,
        baselines: text.map(|(_, baselines)| baselines),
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

/// The icon and the alt text on one line.
#[derive(Debug, Clone, Copy, PartialEq)]
struct AltLine {
    font: FontId,
    font_size: f32,
    ascent: f32,
    /// Ascent plus descent: the text fragment's height.
    glyphs: f32,
    /// The line height.
    line: f32,
    /// The text's advance.
    width: f32,
}

impl AltLine {
    fn size(&self) -> Size {
        Size {
            width: clamp_px(ICON + self.width),
            height: self.line.max(ICON),
        }
    }
}

fn alt_line(cx: &mut LayoutContext<'_>, style: &ComputedStyle, text: &str) -> AltLine {
    let request = FontRequest {
        families: cx.styles.family(style.inherited.font_family),
        weight: style.inherited.font_weight,
        italic: style.inherited.font_style != FontStyle::Normal,
    };
    let font_size = style.inherited.font_size;
    let font = cx.host.font(&request);
    let metrics = cx.host.font_metrics(font, font_size);
    let ascent = clamp_px(metrics.ascent).max(0.0);
    let glyphs = clamp_px(ascent + clamp_px(metrics.descent).max(0.0));
    let normal = clamp_px(glyphs + clamp_px(metrics.line_gap).max(0.0));
    AltLine {
        font,
        font_size,
        ascent,
        glyphs,
        line: style.line_height_px(normal).max(0.0),
        width: clamp_px(cx.host.text_width(font, font_size, text)).max(0.0),
    }
}

/// The content box of an image shown as its alt text: the line, or for a
/// block-level image a block's width and height around it.
fn alt_box(
    cx: &mut LayoutContext<'_>,
    id: BoxId,
    style: &ComputedStyle,
    space: Space,
    line: AltLine,
    vertical_extras: f32,
) -> Size {
    let block_level = style.float == Float::None && !style.display.is_inline_level();
    if !block_level {
        return line.size();
    }
    let frame = sizing::frame(cx, id, space);
    let height = sizing::used_height(
        style,
        space.containing_height,
        vertical_extras,
        line.size().height,
    );
    Size {
        width: frame.content_width(),
        height: clamp_px(height - vertical_extras).max(0.0),
    }
}

/// The alt text's fragment, after the icon on a line at the content box's
/// top-left `origin`, and the line's baseline.
fn alt_fragment(
    cx: &mut LayoutContext<'_>,
    style: StyleId,
    text: &str,
    line: AltLine,
    origin: Point,
) -> (Child, Baselines) {
    let top = clamp_px((line.line - line.glyphs) / 2.0);
    let kind = FragmentKind::Text {
        text: cx.fragments.push_text(text),
        font: line.font,
        font_size: line.font_size,
        baseline: line.ascent,
        justify: 0.0,
    };
    let size = Size {
        width: line.width,
        height: line.glyphs,
    };
    let fragment = cx.fragments.push(kind, None, style, size, &[]);
    let child = Child {
        offset: Point {
            x: clamp_px(origin.x + ICON),
            y: clamp_px(origin.y + top),
        },
        fragment,
    };
    let baseline = clamp_px(origin.y + top + line.ascent);
    let baselines = Baselines {
        first: baseline,
        last: baseline,
    };
    (child, baselines)
}
