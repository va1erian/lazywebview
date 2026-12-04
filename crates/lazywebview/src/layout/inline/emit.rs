//! A laid-out line as fragments: one [`FragmentKind::Line`] whose
//! children are the line's text, atomic inlines, `<br>`s and the pieces of
//! the inline boxes on it, nested as the boxes are (paint draws an inline
//! box's background under its text and reads its decorations and links
//! from the boxes around a text fragment).
//!
//! An inline box's piece is as high as its face's glyphs plus its vertical
//! padding and borders, whatever the line height, as Chrome's
//! `getBoundingClientRect` reports it; on a line that holds nothing (an
//! empty `<a></a>` alone) it is as high as its padding and borders only, at
//! the line's top (`inline-box-around-block`); a `<br>` is a zero-width box of its
//! face's height where the line's content ends; a preserved newline an
//! empty text fragment there.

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
    /// Leave the inline boxes out (past the container's fragment budget).
    pub flat: bool,
}

/// An inline box open while emitting.
struct Frame {
    /// The line holds nothing, so the box has no glyph height.
    hollow: bool,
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
    let hollow = holds_nothing(placed, parts.edges);
    let mut frames: Vec<Frame> = Vec::new();
    let mut run: Option<Run> = None;
    let mut x = placement.start;
    for (index, piece) in placed.iter().enumerate() {
        let Some(item) = parts.prepared.items.items.get(piece.item as usize) else {
            continue;
        };
        let baseline = vertical.baselines.get(index).copied().unwrap_or(0.0);
        let parent = frames.last().map_or(Point::default(), |f| f.origin);
        if let Kind::Text(text) = &piece.kind {
            let string = parts.prepared.items.text(text);
            let separators = string.chars().filter(|&c| is_separator(c)).count();
            let width = clamp_px(piece.width + placement.justify * separators as f32);
            let tab = string == "	";
            match &mut run {
                Some(known) if known.extends(piece.item, text.start) && !tab => {
                    known.text.end = text.end;
                    known.width = clamp_px(known.width + width);
                }
                _ => {
                    flush(cx, parts, run.take(), placement.justify, parent, kids);
                    run = Some(Run {
                        item: piece.item,
                        text: text.clone(),
                        at: Point {
                            x,
                            y: clamp_px(baseline - item.face.ascent),
                        },
                        width,
                        tab,
                    });
                }
            }
            x = clamp_px(x + width);
            continue;
        }
        flush(cx, parts, run.take(), placement.justify, parent, kids);
        match &piece.kind {
            Kind::Open { .. } | Kind::Close { .. } if placement.flat => {
                x = clamp_px(x + piece.width);
            }
            Kind::Open { edge } => {
                let edges = box_edges(parts, piece.item);
                let margin = if *edge { edges.margin.left } else { 0.0 };
                let top = if hollow {
                    0.0
                } else {
                    clamp_px(baseline - item.face.ascent - edges.padding.top - edges.border.top)
                };
                frames.push(Frame {
                    hollow,
                    item: piece.item,
                    origin: Point {
                        x: clamp_px(x + margin),
                        y: top,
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
            Kind::Break | Kind::Newline => {
                let fragment = if piece.kind == Kind::Break {
                    break_box(cx, item)
                } else {
                    text_fragment(cx, item, "", 0.0, 0.0)
                };
                let at = Point {
                    x,
                    y: clamp_px(baseline - item.face.ascent),
                };
                kids.push(child(at, parent, fragment));
            }
            Kind::Text(_) => {}
        }
    }
    let parent = frames.last().map_or(Point::default(), |f| f.origin);
    flush(cx, parts, run.take(), placement.justify, parent, kids);
    let kind = FragmentKind::Line {
        baseline: vertical.baseline,
        forced_break: placement.forced,
    };
    let size = Size {
        width: placement.width,
        height: vertical.height,
    };
    let fragment = cx.fragments.push(
        kind,
        None,
        parts.style,
        size,
        kids.get(base..).unwrap_or(&[]),
    );
    kids.truncate(base);
    fragment
}

/// Consecutive text of one item on a line, made one fragment. A tab is
/// a fragment of its own, as in Chrome (its text items split at tabs and
/// preserved newlines, which `getClientRects` reports apart).
struct Run {
    item: u32,
    text: std::ops::Range<u32>,
    /// The fragment's top-left, from the line's.
    at: Point,
    width: f32,
    tab: bool,
}

impl Run {
    fn extends(&self, item: u32, start: u32) -> bool {
        self.item == item && self.text.end == start && !self.tab
    }
}

fn flush(
    cx: &mut LayoutContext<'_>,
    parts: &Parts<'_>,
    run: Option<Run>,
    justify: f32,
    parent: Point,
    kids: &mut Vec<Child>,
) {
    let Some(run) = run else {
        return;
    };
    let Some(item) = parts.prepared.items.items.get(run.item as usize) else {
        return;
    };
    let string = parts.prepared.items.text(&run.text);
    if string.is_empty() {
        return;
    }
    let fragment = text_fragment(cx, item, string, run.width, justify);
    kids.push(child(run.at, parent, fragment));
}

/// Whether the line holds nothing that makes a line box: no text, atomic
/// inline, break, or inline box with horizontal edges (CSS 2.1 §9.4.2).
/// The same test as the line's height uses (`inline/mod.rs`).
fn holds_nothing(placed: &[Placed], edges: &[BoxEdges]) -> bool {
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
    let glyphs = if frame.hollow {
        0.0
    } else {
        item.face.height()
    };
    let size = Size {
        width: clamp_px(right - frame.origin.x).max(0.0),
        height: clamp_px(
            glyphs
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
