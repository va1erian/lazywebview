//! A laid-out line as fragments: one [`FragmentKind::Line`] whose
//! children are the line's text, atomic inlines, `<br>`s and the pieces of
//! the inline boxes on it, nested as the boxes are (paint draws an inline
//! box's background under its text and reads its decorations and links
//! from the boxes around a text fragment).
//!
//! An inline box's piece is as high as its face's glyphs plus its vertical
//! padding and borders, whatever the line height, as Chrome's
//! `getBoundingClientRect` reports it; a `<br>` is a zero-width box of its
//! face's height where the line's content ends; a preserved newline an
//! empty text fragment there.

use super::Prepared;
use super::ellipsis::Cut;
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
    /// How many of the line's separators, from its start, take `justify`:
    /// not the spaces hanging at its end.
    pub widened: usize,
    pub forced: bool,
    /// Leave the inline boxes out (past the container's fragment budget).
    pub flat: bool,
    /// The line overflows a box with `text-overflow: ellipsis`.
    pub cut: Option<Cut>,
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
    let mut run: Option<Run> = None;
    let mut x = placement.start;
    let mut cut = placement.cut;
    let mut widen = placement.widened;
    for (index, piece) in placed.iter().enumerate() {
        let Some(item) = parts.prepared.items.items.get(piece.item as usize) else {
            continue;
        };
        let baseline = vertical.baselines.get(index).copied().unwrap_or(0.0);
        let parent = frames.last().map_or(Point::default(), |f| f.origin);
        if let Kind::Text(text) = &piece.kind {
            let string = parts.prepared.items.text(text);
            let separators = string.chars().filter(|&c| is_separator(c)).count();
            let widened = separators.min(widen);
            widen -= widened;
            let width = clamp_px(piece.width + placement.justify * widened as f32);
            let tab = string == "	";
            match &mut run {
                Some(known) if known.extends(piece.item, text.start) && !tab => {
                    known.text.end = text.end;
                    known.width = clamp_px(known.width + width);
                }
                _ => {
                    flush(
                        cx,
                        parts,
                        run.take(),
                        placement.justify,
                        &mut cut,
                        parent,
                        kids,
                    );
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
        flush(
            cx,
            parts,
            run.take(),
            placement.justify,
            &mut cut,
            parent,
            kids,
        );
        match &piece.kind {
            Kind::Open { .. } | Kind::Close { .. } if placement.flat => {
                x = clamp_px(x + piece.width);
            }
            Kind::Open { edge } => {
                let edges = box_edges(parts, piece.item);
                let margin = if *edge { edges.margin.left } else { 0.0 };
                // On an empty line Chrome's 0×0 box sits at the line top,
                // moved only by its `vertical-align`.
                let top = if vertical.empty {
                    baseline - vertical.baseline
                } else {
                    baseline - item.face.ascent - edges.padding.top - edges.border.top
                };
                frames.push(Frame {
                    item: piece.item,
                    origin: Point {
                        x: clamp_px(x + margin),
                        y: clamp_px(top),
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
                if !*edge && holds_nothing(parts, &frame, kids.len()) {
                    continue;
                }
                let end = (x - right, *edge);
                let fragment = inline_box(cx, parts, item, &frame, end, vertical.empty, kids);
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
                if let Some(cut) = &mut cut {
                    cut.atomic(x);
                }
            }
            Kind::Break | Kind::Newline => {
                let bare = piece.kind == Kind::Break && vertical.without_metrics(index);
                let fragment = if piece.kind == Kind::Break {
                    break_box(cx, item, bare)
                } else {
                    text_fragment(cx, item, "", 0.0, 0.0)
                };
                let ascent = if bare { 0.0 } else { item.face.ascent };
                let at = Point {
                    x,
                    y: clamp_px(baseline - ascent),
                };
                kids.push(child(at, parent, fragment));
            }
            Kind::Text(_) => {}
        }
    }
    let parent = frames.last().map_or(Point::default(), |f| f.origin);
    flush(
        cx,
        parts,
        run.take(),
        placement.justify,
        &mut cut,
        parent,
        kids,
    );
    if let Some(ellipsis) = cut.and_then(|cut| cut.ellipsis(cx, parts)) {
        kids.push(ellipsis);
    }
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
    cut: &mut Option<Cut>,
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
    if let Some(cut) = cut
        && cut.run(cx, parts, item, string, run.at, run.width, parent, kids)
    {
        return;
    }
    let fragment = text_fragment(cx, item, string, run.width, justify);
    kids.push(child(run.at, parent, fragment));
}

/// Word separators, which `word-spacing` and justification widen.
pub fn is_separator(c: char) -> bool {
    matches!(c, ' ' | '\u{a0}')
}

pub(super) fn child(at: Point, parent: Point, fragment: FragmentId) -> Child {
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

/// Whether a box that goes on to the next line has nothing on this one:
/// no children (its text here was white space that collapsed at the line
/// end) and no start edge. Chrome gives it no fragment on such a line, so
/// its box starts on the next (`inline-leading-space-wraps`).
fn holds_nothing(parts: &Parts<'_>, frame: &Frame, kids: usize) -> bool {
    let edges = box_edges(parts, frame.item);
    let start = edges.margin.left + edges.border.left + edges.padding.left;
    kids == frame.kids && (!frame.edge || start == 0.0)
}

/// The piece of an inline box on this line, from `frame` to `right` (its
/// border box's right), with the children pushed since it opened.
fn inline_box(
    cx: &mut LayoutContext<'_>,
    parts: &Parts<'_>,
    item: &Item,
    frame: &Frame,
    (right, end_edge): (f32, bool),
    empty: bool,
    kids: &mut Vec<Child>,
) -> FragmentId {
    let mut edges = box_edges(parts, frame.item);
    if !frame.edge {
        (edges.margin.left, edges.border.left, edges.padding.left) = (0.0, 0.0, 0.0);
    }
    if !end_edge {
        (edges.margin.right, edges.border.right, edges.padding.right) = (0.0, 0.0, 0.0);
    }
    let height = item.face.height()
        + edges.padding.top
        + edges.padding.bottom
        + edges.border.top
        + edges.border.bottom;
    let size = Size {
        width: clamp_px(right - frame.origin.x).max(0.0),
        height: if empty { 0.0 } else { clamp_px(height) },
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

pub(super) fn text_fragment(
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

fn break_box(cx: &mut LayoutContext<'_>, item: &Item, bare: bool) -> FragmentId {
    let kind = FragmentKind::Box {
        layout_box: item.layout_box,
        edges: BoxEdges::default(),
    };
    let size = Size {
        width: 0.0,
        height: if bare { 0.0 } else { item.face.height() },
    };
    cx.fragments.push(kind, item.node, item.style, size, &[])
}
