//! A laid-out line as fragments: one [`FragmentKind::Line`] whose
//! children are the line's text, atomic inlines, `<br>`s and the pieces of
//! the inline boxes on it, nested as the boxes are (paint draws an inline
//! box's background under its text and reads its decorations and links
//! from the boxes around a text fragment).
//!
//! An inline box's piece is as high as its face's glyphs plus its vertical
//! padding and borders, whatever the line height, as Chrome's
//! `getBoundingClientRect` reports it; a `<br>` is a zero-width box of its
//! face's height where the line's content ends.

use super::Prepared;
use super::items::{Face, Item};
use super::line_box::{Vertical, atomic_extent};
use super::wrap::{Kind, Placed};
use crate::geom::{Point, Size};
use crate::layout::context::{Laid, LayoutContext};
use crate::layout::fragment::{BoxEdges, Child, FragmentId, FragmentKind};
use crate::limits::clamp_px;
use crate::style::{StyleId, Styles};

/// What emitting reads besides the line.
pub struct Parts<'a> {
    pub prepared: &'a Prepared,
    pub styles: &'a Styles,
    pub atoms: &'a [Option<Laid>],
    /// Per inline box's `Open` item: its used edges.
    pub edges: &'a [BoxEdges],
    /// The container's style, which line fragments carry.
    pub style: StyleId,
}

/// Where the line's content starts and how much each space grows.
#[derive(Debug, Clone, Copy)]
pub struct Placement {
    /// The line box's width.
    pub width: f32,
    /// From the line box's left to its first piece (alignment).
    pub start: f32,
    /// Extra advance per word separator (`text-align: justify`).
    pub justify: f32,
    pub forced: bool,
}

/// An inline box open while emitting.
struct Frame {
    item: u32,
    /// Its border box's top-left, from the line's.
    origin: Point,
    /// Where its children start in the shared list.
    kids: usize,
    edge: bool,
}

/// Pushes the fragments of one line and returns the line's.
pub fn line(
    cx: &mut LayoutContext<'_>,
    parts: &Parts<'_>,
    placed: &[Placed],
    vertical: &Vertical,
    placement: Placement,
    kids: &mut Vec<Child>,
) -> FragmentId {
    let base = kids.len();
    let mut frames: Vec<Frame> = Vec::new();
    let mut x = placement.start;
    for (index, piece) in placed.iter().enumerate() {
        let Some(item) = parts.prepared.items.items.get(piece.item as usize) else {
            continue;
        };
        let baseline = vertical.baselines.get(index).copied().unwrap_or(0.0);
        let parent = frames.last().map_or(Point::default(), |f| f.origin);
        match &piece.kind {
            Kind::Open { edge } => {
                let edges = box_edges(parts, piece.item);
                let margin = if *edge { edges.margin.left } else { 0.0 };
                frames.push(Frame {
                    item: piece.item,
                    origin: Point {
                        x: clamp_px(x + margin),
                        y: clamp_px(baseline - item.face.ascent - edges.padding.top - edges.border.top),
                    },
                    kids: kids.len(),
                    edge: *edge,
                });
                x = clamp_px(x + piece.width);
            }
            Kind::Close { edge } => {
                x = clamp_px(x + piece.width);
                let Some(frame) = frames.pop() else {
                    continue;
                };
                let right = if *edge {
                    box_edges(parts, frame.item).margin.right
                } else {
                    0.0
                };
                let fragment = inline_box(cx, parts, item, &frame, *edge, x - right, kids);
                let outer = frames.last().map_or(Point::default(), |f| f.origin);
                kids.push(child(frame.origin, outer, fragment));
            }
            Kind::Text(text) => {
                let string = parts.prepared.items.text(text);
                let separators = string.chars().filter(|&c| is_separator(c)).count();
                let width = clamp_px(piece.width + placement.justify * separators as f32);
                if !string.is_empty() {
                    let fragment = text_fragment(cx, item, string, width, placement.justify);
                    let at = Point {
                        x,
                        y: clamp_px(baseline - item.face.ascent),
                    };
                    kids.push(child(at, parent, fragment));
                }
                x = clamp_px(x + width);
            }
            Kind::Atomic => {
                if let Some(laid) = parts.atoms.get(piece.item as usize).copied().flatten() {
                    let style = parts.styles.get(item.style);
                    let ascent = atomic_extent(style, &laid).ascent;
                    let at = Point {
                        x: clamp_px(x + laid.margin.left),
                        y: clamp_px(baseline - ascent + laid.margin.top),
                    };
                    kids.push(child(at, parent, laid.fragment));
                }
                x = clamp_px(x + piece.width);
            }
            Kind::Break => {
                let fragment = break_box(cx, item);
                let at = Point {
                    x,
                    y: clamp_px(baseline - item.face.ascent),
                };
                kids.push(child(at, parent, fragment));
            }
            Kind::Newline => {}
        }
    }
    let kind = FragmentKind::Line {
        baseline: vertical.baseline,
        forced_break: placement.forced,
    };
    let size = Size {
        width: placement.width,
        height: vertical.height,
    };
    let fragment = cx
        .fragments
        .push(kind, None, parts.style, size, kids.get(base..).unwrap_or(&[]));
    kids.truncate(base);
    fragment
}

/// Word separators, which `word-spacing` and justification widen.
pub fn is_separator(c: char) -> bool {
    matches!(c, ' ' | '\u{a0}')
}

fn child(at: Point, parent: Point, fragment: FragmentId) -> Child {
    Child {
        offset: Point {
            x: clamp_px(at.x - parent.x),
            y: clamp_px(at.y - parent.y),
        },
        fragment,
    }
}

fn box_edges(parts: &Parts<'_>, item: u32) -> BoxEdges {
    parts.edges.get(item as usize).copied().unwrap_or_default()
}

/// The piece of an inline box on this line, from `frame` to `right` (its
/// border box's right), with the children pushed since it opened.
fn inline_box(
    cx: &mut LayoutContext<'_>,
    parts: &Parts<'_>,
    item: &Item,
    frame: &Frame,
    end_edge: bool,
    right: f32,
    kids: &mut Vec<Child>,
) -> FragmentId {
    let mut edges = box_edges(parts, frame.item);
    if !frame.edge {
        (edges.margin.left, edges.border.left, edges.padding.left) = (0.0, 0.0, 0.0);
    }
    if !end_edge {
        (edges.margin.right, edges.border.right, edges.padding.right) = (0.0, 0.0, 0.0);
    }
    let size = Size {
        width: clamp_px(right - frame.origin.x).max(0.0),
        height: clamp_px(
            item.face.height()
                + edges.padding.top
                + edges.padding.bottom
                + edges.border.top
                + edges.border.bottom,
        ),
    };
    let kind = FragmentKind::Box {
        layout_box: item.layout_box,
        edges,
    };
    let fragment = cx.fragments.push(
        kind,
        item.node,
        item.style,
        size,
        kids.get(frame.kids..).unwrap_or(&[]),
    );
    kids.truncate(frame.kids);
    fragment
}

fn text_fragment(
    cx: &mut LayoutContext<'_>,
    item: &Item,
    text: &str,
    width: f32,
    justify: f32,
) -> FragmentId {
    let face: &Face = &item.face;
    let kind = FragmentKind::Text {
        text: cx.fragments.push_text(text),
        font: face.font,
        font_size: face.size,
        baseline: face.ascent,
        justify,
    };
    let size = Size {
        width,
        height: face.height(),
    };
    cx.fragments.push(kind, item.node, item.style, size, &[])
}

fn break_box(cx: &mut LayoutContext<'_>, item: &Item) -> FragmentId {
    let kind = FragmentKind::Box {
        layout_box: item.layout_box,
        edges: BoxEdges::default(),
    };
    let size = Size {
        width: 0.0,
        height: item.face.height(),
    };
    cx.fragments.push(kind, item.node, item.style, size, &[])
}
