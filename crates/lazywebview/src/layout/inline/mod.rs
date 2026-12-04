//! The inline formatting context (track C2): CSS 2.1 §9.4.2, §10.8, §16,
//! CSS Text 3.
//!
//! `block/` calls [`layout`] for a container whose children are inline
//! ([`LayoutBox::inline_content`](super::tree::LayoutBox)) and
//! [`intrinsic_widths`] from its own intrinsic sizing. Both start from the
//! container's content prepared once per render and kept in [`Cache`]:
//!
//! 1. `items.rs`: the inline boxes, text, breaks and atomic inlines as a
//!    flat list, white space collapsed and `text-transform` applied.
//! 2. `pieces.rs`: the items cut at their break opportunities
//!    ([`breaks`], UAX #14 tailored to Chrome) and measured through the
//!    host, once.
//!
//! Then `intrinsic.rs` sums the pieces, and [`layout`] lays lines out one
//! at a time: `wrap.rs` chooses what goes on the line, `line_box.rs` its
//! height and baselines (`vertical-align`, the line-height quirk),
//! `bidi.rs` its order in an `rtl` container, `emit.rs` its fragments,
//! aligned by `text-align` (justification is
//! recorded in [`FragmentKind::Text`](super::fragment::FragmentKind)'s
//! `justify`). Atomic inlines (inline-blocks, inline tables, images) and
//! floats are laid out through [`LayoutContext::layout`] with
//! [`Sizing::FitContent`]; floats are placed through the [`FloatContext`]
//! beside the line they are met on, or below it when they do not fit.

mod bidi;
pub mod breaks;
mod ellipsis;
mod emit;
mod intrinsic;
mod items;
mod line_box;
mod pieces;
mod placer;
mod resolve;
#[cfg(test)]
mod tests;
mod wrap;

use self::ellipsis::Ellipsis;
use self::items::{Items, face_of, line_height};
use self::line_box::Vertical;
use self::pieces::{Measure, Piece, PieceKind};
use self::placer::Placer;
use self::resolve::resolve;
use self::wrap::{Breaker, Kind, Placed};
use super::context::{Baselines, IntrinsicWidths, LayoutContext};
use super::float::FloatContext;
use super::fragment::{BoxEdges, Child};
use super::tree::{BoxId, BoxKind};
use crate::dom::QuirksMode;
use crate::geom::Point;
use crate::limits::{FRAGMENTS_PER_PIECE, clamp_px};
use crate::style::{ComputedStyle, Direction, StyleId, TextAlign};

/// C2's per-render memo: each container's prepared content, so intrinsic
/// sizing and every layout of it share one measurement.
#[derive(Debug, Default)]
pub struct Cache {
    prepared: Vec<Option<Prepared>>,
    glyphs: pieces::Glyphs,
}

/// A container's inline content, collected, cut and measured.
#[derive(Debug, Default)]
struct Prepared {
    items: Items,
    pieces: Vec<Piece>,
}

/// One block container's inline content to lay out.
pub struct Lines<'f> {
    /// The block container whose children are inline-level.
    pub container: BoxId,
    /// The container's content-box width: the line length before floats.
    pub width: f32,
    /// The container's content-box top-left in the coordinates of the
    /// formatting context's root, which is where `floats` measures from.
    pub origin: Point,
    /// What percentage heights of atomic inlines resolve against.
    pub containing_height: Option<f32>,
    /// Hold the floats for block layout to place
    /// ([`FloatContext::hold`]): the container has no line box and its
    /// top margin is still open.
    pub hold: bool,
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
    let prepared = take(cx, lines.container);
    let laid = lay_out(cx, &prepared, lines, out);
    put_back(cx, prepared, laid.0);
    laid.1
}

/// The min-content (widest unbreakable run, atomic inlines included) and
/// max-content (longest line with no soft wrap) widths of a container's
/// inline content, without its own padding and borders.
pub fn intrinsic_widths(cx: &mut LayoutContext<'_>, container: BoxId) -> IntrinsicWidths {
    let prepared = take(cx, container);
    let widths = intrinsic::widths(cx, container, &prepared);
    put_back(cx, prepared, container);
    widths
}

/// Whether the inline content of `container` makes a line box
/// ([`Items::make_a_line`]): one with only floats and collapsed white space
/// lets the margins around it collapse through. Percentages resolve against
/// `width`, as when the lines are laid out.
pub fn has_line(cx: &mut LayoutContext<'_>, container: BoxId, width: f32) -> bool {
    let prepared = take(cx, container);
    let full_quirks = cx.document.quirks_mode == QuirksMode::Quirks;
    let found = prepared.items.make_a_line(cx.styles, width, full_quirks);
    put_back(cx, prepared, container);
    found
}

/// The prepared content of `container`, out of the cache while it is used
/// (layout reenters the context for atomic inlines).
fn take(cx: &mut LayoutContext<'_>, container: BoxId) -> Prepared {
    let cached = cx
        .inline_cache
        .prepared
        .get_mut(container.index())
        .and_then(Option::take);
    cached.unwrap_or_else(|| {
        let items = items::collect(cx, container);
        let style = cx.boxes.get(container).map_or(StyleId(0), |b| b.style);
        let pieces = pieces::cut(cx, &items, style);
        Prepared { items, pieces }
    })
}

fn put_back(cx: &mut LayoutContext<'_>, prepared: Prepared, container: BoxId) {
    let cache = &mut cx.inline_cache.prepared;
    if cache.len() < cx.boxes.len() {
        cache.resize_with(cx.boxes.len(), || None);
    }
    if let Some(slot) = cache.get_mut(container.index()) {
        *slot = Some(prepared);
    }
}

/// Lays the lines out; returns the container (for putting the prepared
/// content back) and the result.
fn lay_out(
    cx: &mut LayoutContext<'_>,
    prepared: &Prepared,
    lines: Lines<'_>,
    out: &mut Vec<Child>,
) -> (BoxId, LinesLaid) {
    let container = lines.container;
    let styles = cx.styles;
    let style_id = cx.boxes.get(container).map_or(StyleId(0), |b| b.style);
    let style = styles.get(style_id);
    let root_face = face_of(cx, style);
    let strut = line_height(style, &root_face);
    let resolved = resolve(cx, prepared, lines.width, lines.containing_height);
    let context = wrap::Context {
        prepared,
        styles,
        widths: &resolved.widths,
    };
    let vertical_parts = line_box::Parts {
        styles,
        items: &prepared.items.items,
        atoms: &resolved.atoms,
        root_style: style_id,
        root_face,
        quirks: cx.document.quirks_mode != QuirksMode::NoQuirks,
    };
    let full_quirks = cx.document.quirks_mode == QuirksMode::Quirks;
    let emit_parts = emit::Parts {
        prepared,
        styles,
        atoms: &resolved.atoms,
        edges: &resolved.edges,
        style: style_id,
    };
    let mut placer = Placer {
        floats: lines.floats,
        atoms: &resolved.atoms,
        prepared,
        styles,
        origin: lines.origin,
        width: lines.width,
        hold: lines.hold,
        top: 0.0,
        room: (0.0, lines.width),
        deferred: Vec::new(),
        out,
    };
    let mut breaker = Breaker::new();
    let mut placed = Vec::new();
    let mut vertical = Vertical::default();
    let mut kids = Vec::new();
    let rtl = style.inherited.direction == Direction::Rtl;
    let ellipsis = Ellipsis::of(cx, clip_style(cx, container, style), root_face).filter(|_| !rtl);
    let mut reorder = bidi::Reorder::default();
    let bidi_parts = bidi::Parts {
        items: &prepared.items,
        styles,
    };
    let mut baselines: Option<Baselines> = None;
    let mut indent = first_line_indent(cx, container, style, lines.width);
    let budget = FRAGMENTS_PER_PIECE
        .saturating_mul(
            prepared.pieces.len() + prepared.items.items.len() + prepared.items.text.len(),
        )
        .saturating_add(1024);
    let mut spent = 0usize;
    // Floats of its own may narrow a line once it has started.
    let has_floats = prepared.pieces.iter().any(|p| p.kind == PieceKind::Float);
    let mut y = 0.0f32;
    while !breaker.done(&context) {
        if spent > budget {
            breaker.flatten();
        }
        placer.start_line(y, strut);
        let available = placer.room.1;
        let checkpoint = (has_floats || placer.narrowed()).then(|| breaker.checkpoint());
        let Some(line) = breaker.next_line(
            &context,
            &mut Measure {
                host: &mut *cx.host,
                glyphs: &mut cx.inline_cache.glyphs,
            },
            &mut placer,
            available,
            indent,
            &mut placed,
        ) else {
            break;
        };
        // A line whose first content does not fit beside the floats moves
        // down to where it does (CSS 2.1 §9.5), or below them.
        if let Some(checkpoint) = checkpoint
            && line.width - line.overhang > placer.room.1.min(available) + wrap::EPSILON
        {
            let lower = placer.fit(line.width - line.overhang, strut);
            if lower > y {
                breaker.restore(checkpoint);
                y = lower;
                continue;
            }
        }
        let empty = is_empty(&placed, &resolved.edges, full_quirks);
        let (left, width) = placer.room;
        let mut placement = align(style, &placed, prepared, line, width, indent);
        placement.flat = breaker.is_flat();
        // Past the fragment budget a line's boxes are not balanced, so it
        // stays in logical order.
        if rtl && !placement.flat {
            reorder.line(&bidi_parts, &mut placed);
        }
        vertical.compute(&vertical_parts, &placed, empty);
        let ellipsis_top = clamp_px(vertical.baseline - root_face.ascent);
        placement.cut =
            ellipsis.and_then(|e| e.cut(line.width, width, placement.start, ellipsis_top));
        spent = spent.saturating_add(placed.len());
        indent = 0.0;
        let fragment = emit::line(cx, &emit_parts, &placed, &vertical, placement, &mut kids);
        placer.out.push(Child {
            offset: Point { x: left, y },
            fragment,
        });
        if !empty {
            let baseline = clamp_px(y + vertical.baseline);
            baselines = Some(Baselines {
                first: baselines.map_or(baseline, |known| known.first),
                last: baseline,
            });
        }
        y = clamp_px(y + vertical.height);
        y = placer.clear_after(&placed, y);
    }
    placer.start_line(y, 0.0);
    (
        container,
        LinesLaid {
            height: y,
            baselines,
        },
    )
}

/// The style whose `overflow` and `text-overflow` cut the container's
/// lines: its own, or an anonymous block wrapper's block container's.
fn clip_style<'a>(
    cx: &LayoutContext<'a>,
    container: BoxId,
    style: &'a ComputedStyle,
) -> &'a ComputedStyle {
    let wrapper = cx
        .boxes
        .get(container)
        .is_some_and(|b| b.node.is_none() && b.kind == BoxKind::Block);
    let parent = cx
        .boxes
        .parent(container)
        .and_then(|p| cx.boxes.get(p))
        .filter(|p| {
            matches!(
                p.kind,
                BoxKind::Block | BoxKind::TableCell | BoxKind::TableCaption
            )
        });
    match parent.filter(|_| wrapper) {
        Some(parent) => cx.styles.get(parent.style),
        None => style,
    }
}

/// `text-indent`, for the container's first formatted line: an anonymous
/// block's only when it is its parent's first child (CSS Text 3 §8.1).
fn first_line_indent(
    cx: &LayoutContext<'_>,
    container: BoxId,
    style: &ComputedStyle,
    width: f32,
) -> f32 {
    let anonymous = cx.boxes.get(container).is_some_and(|b| b.node.is_none());
    let first = || {
        cx.boxes
            .parent(container)
            .and_then(|parent| cx.boxes.first_child(parent))
            == Some(container)
    };
    if anonymous && !first() {
        return 0.0;
    }
    style.inherited.text_indent.resolve(width)
}

/// Whether a line holds nothing that makes a line box: no text, atomic
/// inline, break, or inline box with edges (CSS 2.1 §9.4.2). In quirks
/// mode margins do not count (`inline-empty-margins-quirks`).
fn is_empty(placed: &[Placed], edges: &[BoxEdges], quirks: bool) -> bool {
    placed.iter().all(|piece| match &piece.kind {
        Kind::Text(text) => text.is_empty(),
        Kind::Open { .. } | Kind::Close { .. } => {
            let edges = edges.get(piece.item as usize).copied().unwrap_or_default();
            (quirks || piece.width == 0.0)
                && edges.border.left == 0.0
                && edges.border.right == 0.0
                && edges.padding.left == 0.0
                && edges.padding.right == 0.0
        }
        Kind::Atomic | Kind::Break | Kind::Newline => false,
    })
}

/// Where the line's content starts in its box (after `indent`, which
/// `line.width` includes), and the justification.
fn align(
    style: &ComputedStyle,
    placed: &[Placed],
    prepared: &Prepared,
    line: wrap::Line,
    width: f32,
    indent: f32,
) -> emit::Placement {
    let mut free = clamp_px(width - line.width);
    // Spaces ending the last line or a forced break hang only where they
    // do not fit (CSS Text 3 §4.1.3: they hang conditionally), so the part
    // that fits is aligned with the text (`inline-pre-wrap-align-spaces`).
    if line.forced || line.last {
        free = clamp_px(free - line.hang.min(free).max(0.0));
    }
    // `rtl`: the indent is on the right, inside `line.width`.
    let rtl = style.inherited.direction == Direction::Rtl;
    let mut placement = emit::Placement {
        width,
        start: if rtl { 0.0 } else { indent },
        justify: 0.0,
        widened: 0,
        forced: line.forced,
        flat: false,
        cut: None,
    };
    // Content that overflows starts at the start edge (CSS Text 3 §7.1).
    if free <= 0.0 {
        if rtl {
            placement.start = free;
        }
        return placement;
    }
    let to_start = if rtl { free } else { 0.0 };
    placement.start += match style.inherited.text_align {
        TextAlign::Right | TextAlign::WebkitRight => free,
        TextAlign::Left | TextAlign::WebkitLeft => 0.0,
        TextAlign::End => free - to_start,
        TextAlign::Center | TextAlign::WebkitCenter => free / 2.0,
        TextAlign::Justify if !line.last && !line.forced => {
            let separators = separators(placed, prepared, line.hang > 0.0);
            if separators > 0 {
                placement.justify = free / separators as f32;
                placement.widened = separators;
                0.0
            } else {
                to_start
            }
        }
        TextAlign::Start | TextAlign::Justify => to_start,
    };
    placement
}

/// The word separators justification can widen: every one on the line but
/// the hanging spaces at its end, which run back through text of spaces
/// alone (`inline-pre-wrap-hanging-spaces`).
fn separators(placed: &[Placed], prepared: &Prepared, hanging: bool) -> usize {
    let mut count = 0usize;
    let mut trailing = 0usize;
    for piece in placed {
        match &piece.kind {
            Kind::Text(text) => {
                let string = prepared.items.text(text);
                count += string.chars().filter(|&c| emit::is_separator(c)).count();
                let spaces = string.len() - string.trim_end_matches(' ').len();
                trailing = if spaces == string.len() {
                    trailing + spaces
                } else {
                    spaces
                };
            }
            // The hanging spaces stop there, as `wrap/end.rs` finds them.
            Kind::Atomic => trailing = 0,
            _ => {}
        }
    }
    if hanging {
        count - trailing.min(count)
    } else {
        count
    }
}
