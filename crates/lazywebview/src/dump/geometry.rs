//! What the fragment tree says about each DOM node, gathered in one walk:
//! an element's box (its box fragments' bounds, as `getBoundingClientRect`
//! takes them), its used edges (its first box fragment's), and a text
//! node's rectangles (its text fragments, each line's split as `text_rects`
//! says).

use super::text_rects::{OpenLine, mark_wrapped_lines};
use crate::dom::{Document, NodeId, known};
use crate::geom::{Point, Rect, Size};
use crate::host::Host;
use crate::layout::fragment::BoxEdges;
use crate::layout::{FragmentKind, FragmentTree, Visit};
use crate::style::{Display, Styles};

/// Per-node geometry, indexed by [`NodeId`].
pub struct Geometry {
    boxes: Vec<Option<Bounds>>,
    edges: Vec<Option<BoxEdges>>,
    /// The rectangles of each text node, in document order.
    lines: Vec<Vec<Rect>>,
}

impl Geometry {
    pub fn gather(
        document: &Document,
        styles: &Styles,
        fragments: &FragmentTree,
        host: &mut dyn Host,
    ) -> Self {
        let mut geometry = Geometry {
            boxes: vec![None; document.len()],
            edges: vec![None; document.len()],
            lines: vec![Vec::new(); document.len()],
        };
        let mut open_lines: Vec<OpenLine> = Vec::new();
        let mut wrapped = vec![false; fragments.len()];
        for visit in crate::paint::walk_with_relative_offsets(fragments, styles) {
            match visit {
                Visit::Enter(id, origin) => {
                    let Some(fragment) = fragments.get(id) else {
                        continue;
                    };
                    let rect = at(origin, fragment.size);
                    mark_wrapped_lines(fragments, id, &mut wrapped);
                    match (&fragment.kind, fragment.node) {
                        (FragmentKind::Line { forced_break, .. }, _) => {
                            let soft_wrapped = wrapped.get(id.0 as usize).copied().unwrap_or(false);
                            open_lines.push(OpenLine::new(id, rect, *forced_break, soft_wrapped));
                        }
                        (FragmentKind::Box { edges, .. }, Some(node)) => {
                            geometry.add_box(node, rect, *edges);
                            // Layout's atomic inlines (`inline/items.rs`):
                            // inline-level boxes that are not inline, and
                            // `<img>`, the only replaced element.
                            let atomic = styles.get(fragment.style).display != Display::Inline
                                || document
                                    .element(node)
                                    .is_some_and(|e| e.is_html(known::IMG));
                            if let Some(line) = open_lines.last_mut().filter(|_| atomic) {
                                line.add_atomic();
                            }
                        }
                        (FragmentKind::Text { .. }, Some(node)) => match open_lines.last_mut() {
                            Some(line) => line.add_text(id, node, rect),
                            None => geometry.add_text_rect(node, rect),
                        },
                        _ => {}
                    }
                }
                Visit::Leave(id) => {
                    if open_lines.last().is_some_and(|line| line.id() == id)
                        && let Some(line) = open_lines.pop()
                    {
                        line.split(styles, fragments, host, &mut |node, rect| {
                            geometry.add_text_rect(node, rect);
                        });
                    }
                }
            }
        }
        geometry
    }

    fn add_box(&mut self, node: NodeId, rect: Rect, edges: BoxEdges) {
        if let Some(slot) = self.boxes.get_mut(node.index()) {
            *slot = Some(slot.map_or_else(|| Bounds::new(rect), |known| known.with(rect)));
        }
        if let Some(slot @ None) = self.edges.get_mut(node.index()) {
            *slot = Some(edges);
        }
    }

    fn add_text_rect(&mut self, node: NodeId, rect: Rect) {
        if let Some(lines) = self.lines.get_mut(node.index()) {
            lines.push(rect);
        }
    }

    /// The element's border box, `None` if it has no fragment.
    pub fn box_of(&self, node: NodeId) -> Option<[f32; 4]> {
        self.boxes
            .get(node.index())
            .copied()
            .flatten()
            .map(|bounds| array(bounds.rect()))
    }

    /// The used margins, borders and paddings of the element's first box.
    pub fn edges_of(&self, node: NodeId) -> Option<BoxEdges> {
        self.edges.get(node.index()).copied().flatten()
    }

    /// The rectangles `Range.getClientRects` gives for the text node.
    pub fn lines_of(&self, node: NodeId) -> Vec<[f32; 4]> {
        self.lines
            .get(node.index())
            .map(|lines| lines.iter().copied().map(array).collect())
            .unwrap_or_default()
    }
}

/// An element's fragment rectangles reduced as Chrome's
/// `getBoundingClientRect` does: the union of those with an area, or, when
/// none has one, the last (CSSOM View says the first; Blink's
/// `RectF::Union` replaces an empty rectangle by the next one:
/// `dump-box-empty-fragments`).
#[derive(Debug, Clone, Copy)]
struct Bounds {
    last: Rect,
    filled: Option<Rect>,
}

impl Bounds {
    fn new(rect: Rect) -> Self {
        Bounds {
            last: rect,
            filled: has_area(rect).then_some(rect),
        }
    }

    fn with(self, rect: Rect) -> Self {
        if !has_area(rect) {
            return Bounds { last: rect, ..self };
        }
        Bounds {
            last: rect,
            filled: Some(self.filled.map_or(rect, |known| union(known, rect))),
        }
    }

    fn rect(self) -> Rect {
        self.filled.unwrap_or(self.last)
    }
}

fn has_area(rect: Rect) -> bool {
    rect.width > 0.0 && rect.height > 0.0
}

fn at(origin: Point, size: Size) -> Rect {
    Rect {
        x: origin.x,
        y: origin.y,
        width: size.width,
        height: size.height,
    }
}

fn union(a: Rect, b: Rect) -> Rect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    Rect {
        x,
        y,
        width: (a.x + a.width).max(b.x + b.width) - x,
        height: (a.y + a.height).max(b.y + b.height) - y,
    }
}

fn array(rect: Rect) -> [f32; 4] {
    [rect.x, rect.y, rect.width, rect.height]
}
