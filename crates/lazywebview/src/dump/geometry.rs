//! What the fragment tree says about each DOM node, gathered in one walk:
//! an element's box (the union of its box fragments), its used edges (its
//! first box fragment's), and a text node's line rectangles (its text
//! fragments, merged per line box).

use crate::dom::{Document, NodeId};
use crate::geom::{Point, Rect, Size};
use crate::layout::fragment::{BoxEdges, FragmentId};
use crate::layout::{FragmentKind, FragmentTree, Visit};

/// Per-node geometry, indexed by [`NodeId`].
pub struct Geometry {
    boxes: Vec<Option<Rect>>,
    edges: Vec<Option<BoxEdges>>,
    /// The line box each rectangle is on, and the rectangle.
    lines: Vec<Vec<(Option<FragmentId>, Rect)>>,
}

impl Geometry {
    pub fn gather(document: &Document, fragments: &FragmentTree) -> Self {
        let mut geometry = Geometry {
            boxes: vec![None; document.len()],
            edges: vec![None; document.len()],
            lines: vec![Vec::new(); document.len()],
        };
        let mut open_lines = Vec::new();
        for visit in fragments.walk() {
            match visit {
                Visit::Enter(id, origin) => {
                    let Some(fragment) = fragments.get(id) else {
                        continue;
                    };
                    let rect = at(origin, fragment.size);
                    match (&fragment.kind, fragment.node) {
                        (FragmentKind::Line { .. }, _) => open_lines.push(id),
                        (FragmentKind::Box { edges, .. }, Some(node)) => {
                            geometry.add_box(node, rect, *edges);
                        }
                        (FragmentKind::Text { .. }, Some(node)) => {
                            geometry.add_line(node, open_lines.last().copied(), rect);
                        }
                        _ => {}
                    }
                }
                Visit::Leave(id) => {
                    if open_lines.last() == Some(&id) {
                        open_lines.pop();
                    }
                }
            }
        }
        geometry
    }

    fn add_box(&mut self, node: NodeId, rect: Rect, edges: BoxEdges) {
        if let Some(slot) = self.boxes.get_mut(node.index()) {
            *slot = Some(slot.map_or(rect, |known| union(known, rect)));
        }
        if let Some(slot @ None) = self.edges.get_mut(node.index()) {
            *slot = Some(edges);
        }
    }

    fn add_line(&mut self, node: NodeId, line: Option<FragmentId>, rect: Rect) {
        let Some(lines) = self.lines.get_mut(node.index()) else {
            return;
        };
        match lines.last_mut() {
            Some((on, known)) if *on == line => *known = union(*known, rect),
            _ => lines.push((line, rect)),
        }
    }

    /// The element's border box, `None` if it has no fragment.
    pub fn box_of(&self, node: NodeId) -> Option<[f32; 4]> {
        self.boxes.get(node.index()).copied().flatten().map(array)
    }

    /// The used margins, borders and paddings of the element's first box.
    pub fn edges_of(&self, node: NodeId) -> Option<BoxEdges> {
        self.edges.get(node.index()).copied().flatten()
    }

    /// One rectangle per line box the text node has glyphs on.
    pub fn lines_of(&self, node: NodeId) -> Vec<[f32; 4]> {
        self.lines
            .get(node.index())
            .map(|lines| lines.iter().map(|&(_, rect)| array(rect)).collect())
            .unwrap_or_default()
    }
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
