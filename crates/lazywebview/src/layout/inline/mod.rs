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
//! `emit.rs` its fragments, aligned by `text-align` (justification is
//! recorded in [`FragmentKind::Text`](super::fragment::FragmentKind)'s
//! `justify`). Atomic inlines (inline-blocks, inline tables, images) and
//! floats are laid out through [`LayoutContext::layout`] with
//! [`Sizing::FitContent`]; floats are placed through the [`FloatContext`]
//! beside the line they are met on, or below it when they do not fit.

pub mod breaks;
mod emit;
mod intrinsic;
mod items;
mod line_box;
mod pieces;
#[cfg(test)]
mod tests;
mod wrap;

use self::items::{ItemKind, Items, face_of, line_height};
use self::line_box::Vertical;
use self::pieces::Piece;
use self::wrap::{Breaker, Floats, Kind, Placed};
use super::block::sizing;
use super::context::{Baselines, IntrinsicWidths, Laid, LayoutContext, Sizing, Space};
use super::float::{FloatContext, Room};
use super::fragment::{BoxEdges, Child};
use super::tree::BoxId;
use crate::dom::QuirksMode;
use crate::geom::{Edges, Point, Size};
use crate::limits::clamp_px;
use crate::style::{ComputedStyle, Float, StyleId, TextAlign};

/// Fragments one container's lines may hold, per piece, item and text byte
/// of its content (a word cut anywhere makes a line per character): an
/// inline box spanning many lines is cut once per line, so a hostile page
/// nesting boxes deep around a long text could otherwise make depth × lines
/// of them. Lines past the budget are not laid out.
const FRAGMENTS_PER_PIECE: usize = 8;

/// C2's per-render memo: each container's prepared content, so intrinsic
/// sizing and every layout of it share one measurement.
#[derive(Debug, Default)]
pub struct Cache {
    prepared: Vec<Option<Prepared>>,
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
        let pieces = pieces::cut(cx, &items);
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

/// What one layout of a container's lines resolves for each item.
struct Resolved {
    /// See [`wrap::Context::widths`].
    widths: Vec<f32>,
    /// An inline box's used edges, on its `Open` item.
    edges: Vec<BoxEdges>,
    /// An atomic inline's or float's layout.
    atoms: Vec<Option<Laid>>,
}

fn resolve(cx: &mut LayoutContext<'_>, prepared: &Prepared, base: f32) -> Resolved {
    let count = prepared.items.items.len();
    let mut resolved = Resolved {
        widths: vec![0.0; count],
        edges: vec![BoxEdges::default(); count],
        atoms: vec![None; count],
    };
    let styles = cx.styles;
    for (index, item) in prepared.items.items.iter().enumerate() {
        let style = styles.get(item.style);
        let (width, edges, atom) = match item.kind {
            ItemKind::Open | ItemKind::Close => {
                let edges = inline_edges(style, base);
                let width = if item.kind == ItemKind::Open {
                    edges.margin.left + edges.border.left + edges.padding.left
                } else {
                    edges.margin.right + edges.border.right + edges.padding.right
                };
                (clamp_px(width), edges, None)
            }
            ItemKind::Atomic | ItemKind::Float => {
                let space = Space {
                    containing_width: base,
                    available_width: base,
                    containing_height: None,
                    sizing: Sizing::FitContent,
                };
                let laid = cx.layout(item.layout_box, space);
                let width = clamp_px(laid.margin.left + laid.size.width + laid.margin.right);
                (width, BoxEdges::default(), Some(laid))
            }
            _ => (0.0, BoxEdges::default(), None),
        };
        if let Some(slot) = resolved.widths.get_mut(index) {
            *slot = width.max(0.0);
        }
        if let Some(slot) = resolved.edges.get_mut(index) {
            *slot = edges;
        }
        if let Some(slot) = resolved.atoms.get_mut(index) {
            *slot = atom;
        }
    }
    resolved
}

/// An inline box's margins, borders and paddings, percentages of `base`.
fn inline_edges(style: &ComputedStyle, base: f32) -> BoxEdges {
    let margin = |m| sizing::length_or_zero(m, base);
    BoxEdges {
        margin: Edges {
            top: margin(style.margin.top),
            right: margin(style.margin.right),
            bottom: margin(style.margin.bottom),
            left: margin(style.margin.left),
        },
        border: sizing::border(style),
        padding: sizing::padding(style, base),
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
    let resolved = resolve(cx, prepared, lines.width);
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
        top: 0.0,
        line_top: 0.0,
        room: (0.0, lines.width),
        deferred: Vec::new(),
        out,
    };
    let mut breaker = Breaker::new();
    let mut placed = Vec::new();
    let mut vertical = Vertical::default();
    let mut kids = Vec::new();
    let mut baselines: Option<Baselines> = None;
    let mut indent = first_line_indent(cx, container, style, lines.width);
    let budget = FRAGMENTS_PER_PIECE
        .saturating_mul(
            prepared.pieces.len() + prepared.items.items.len() + prepared.items.text.len(),
        )
        .saturating_add(1024);
    let mut spent = 0usize;
    let mut y = 0.0f32;
    while !breaker.done(&context) && spent <= budget {
        placer.start_line(y, strut);
        let available = placer.room.1;
        let Some(line) = breaker.next_line(
            &context,
            &mut *cx.host,
            &mut placer,
            available,
            indent,
            &mut placed,
        ) else {
            break;
        };
        spent = spent.saturating_add(placed.len());
        let empty = is_empty(&placed, &resolved.edges);
        vertical.compute(&vertical_parts, &placed, empty);
        let (left, width) = placer.room;
        let placement = align(style, &placed, prepared, line, width, indent);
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
/// inline, break, or inline box with edges (CSS 2.1 §9.4.2).
fn is_empty(placed: &[Placed], edges: &[BoxEdges]) -> bool {
    placed.iter().all(|piece| match &piece.kind {
        Kind::Text(text) => text.is_empty(),
        Kind::Open { .. } | Kind::Close { .. } => {
            let edges = edges.get(piece.item as usize).copied().unwrap_or_default();
            piece.width == 0.0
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
    let free = clamp_px(width - line.width);
    let mut placement = emit::Placement {
        width,
        start: indent,
        justify: 0.0,
        forced: line.forced,
    };
    // Content that overflows starts at the start edge (CSS Text 3 §7.1).
    if free <= 0.0 {
        return placement;
    }
    match style.inherited.text_align {
        TextAlign::Right | TextAlign::End | TextAlign::WebkitRight => placement.start += free,
        TextAlign::Center | TextAlign::WebkitCenter => placement.start += free / 2.0,
        TextAlign::Justify if !line.last && !line.forced => {
            let separators = separators(placed, prepared, line.hang > 0.0);
            if separators > 0 {
                placement.justify = free / separators as f32;
            }
        }
        _ => {}
    }
    placement
}

/// The word separators justification can widen: every one on the line but
/// the hanging spaces at its end.
fn separators(placed: &[Placed], prepared: &Prepared, hanging: bool) -> usize {
    let mut count = 0usize;
    let mut trailing = 0usize;
    for piece in placed {
        if let Kind::Text(text) = &piece.kind {
            let string = prepared.items.text(text);
            count += string.chars().filter(|&c| emit::is_separator(c)).count();
            trailing = string.len() - string.trim_end_matches(' ').len();
        }
    }
    if hanging {
        count - trailing.min(count)
    } else {
        count
    }
}

/// Places the floats met among the lines.
struct Placer<'a, 'o> {
    floats: &'a mut FloatContext,
    atoms: &'a [Option<Laid>],
    prepared: &'a Prepared,
    styles: &'a crate::style::Styles,
    origin: Point,
    width: f32,
    /// The current line's top, from the content box.
    top: f32,
    line_top: f32,
    /// The current line's left edge and width.
    room: (f32, f32),
    /// Floats that did not fit beside their line: placed below it.
    deferred: Vec<u32>,
    out: &'o mut Vec<Child>,
}

impl Placer<'_, '_> {
    /// Starts a line at `top`: places the floats left from the line before
    /// and finds the room beside them.
    fn start_line(&mut self, top: f32, height: f32) {
        self.top = top;
        self.line_top = top;
        for item in std::mem::take(&mut self.deferred) {
            self.place(item);
        }
        self.room = self.room_at(height);
    }

    fn room_at(&self, height: f32) -> (f32, f32) {
        let room: Room = self
            .floats
            .room(clamp_px(self.origin.y + self.line_top), height);
        let left = clamp_px(room.left - self.origin.x).clamp(0.0, self.width);
        let right = clamp_px(room.left + room.width - self.origin.x).min(self.width);
        (left, (right - left).max(0.0))
    }

    fn place(&mut self, item: u32) {
        let Some(item_ref) = self.prepared.items.items.get(item as usize) else {
            return;
        };
        let Some(laid) = self.atoms.get(item as usize).copied().flatten() else {
            return;
        };
        let side = self.styles.get(item_ref.style).float;
        let side = if side == Float::None {
            Float::Left
        } else {
            side
        };
        let margin_box = Size {
            width: clamp_px(laid.size.width + laid.margin.left + laid.margin.right).max(0.0),
            height: clamp_px(laid.size.height + laid.margin.top + laid.margin.bottom).max(0.0),
        };
        let at = self
            .floats
            .place(side, margin_box, clamp_px(self.origin.y + self.top));
        // `place` knows the root's edges, not the container's: keep the
        // float inside its containing block.
        let x = clamp_px(at.x - self.origin.x)
            .min(self.width - margin_box.width)
            .max(0.0);
        self.out.push(Child {
            offset: Point {
                x: clamp_px(x + laid.margin.left),
                y: clamp_px(at.y - self.origin.y + laid.margin.top),
            },
            fragment: laid.fragment,
        });
    }

    /// The top of the line after `placed`, which a `<br clear>` ending it
    /// moves below the floats it clears.
    fn clear_after(&self, placed: &[Placed], y: f32) -> f32 {
        let clear = placed
            .iter()
            .rev()
            .find(|piece| piece.kind == Kind::Break)
            .and_then(|piece| self.prepared.items.items.get(piece.item as usize))
            .map(|item| self.styles.get(item.style).clear);
        match clear {
            Some(clear) => {
                let cleared = self.floats.clear(clear, clamp_px(self.origin.y + y));
                clamp_px(cleared - self.origin.y).max(y)
            }
            None => y,
        }
    }
}

impl Floats for Placer<'_, '_> {
    fn float(&mut self, item: u32, now: bool) -> Option<(f32, f32)> {
        if !now {
            self.deferred.push(item);
            return None;
        }
        self.place(item);
        self.room = self.room_at(0.0);
        Some(self.room)
    }
}
