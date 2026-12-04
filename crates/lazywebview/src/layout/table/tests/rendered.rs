//! What a test layout produced, gathered by node, and the assertions
//! against Chrome's boxes.

use std::collections::HashMap;

use crate::dom::NodeId;
use crate::geom::Rect;
use crate::layout::context::Laid;
use crate::layout::fragment::{BoxEdges, FragmentKind};
use crate::layout::tree::BoxId;
use crate::layout::{FragmentTree, Visit};

/// What a layout produced, by node.
pub struct Rendered {
    pub boxes: HashMap<NodeId, Rect>,
    /// The word fragments inside each element, in order.
    pub words: HashMap<NodeId, Vec<Rect>>,
    /// Boxes of anonymous table parts, in walk order.
    pub anonymous: Vec<Rect>,
    pub layouts: HashMap<BoxId, usize>,
    pub laid: Vec<Laid>,
    pub edges: HashMap<NodeId, BoxEdges>,
}

impl Rendered {
    pub(super) fn gather(
        fragments: &FragmentTree,
        layouts: HashMap<BoxId, usize>,
        laid: Vec<Laid>,
    ) -> Self {
        let mut rendered = Rendered {
            boxes: HashMap::new(),
            words: HashMap::new(),
            anonymous: Vec::new(),
            layouts,
            laid,
            edges: HashMap::new(),
        };
        // The element each open fragment belongs to.
        let mut open: Vec<Option<NodeId>> = Vec::new();
        for visit in fragments.walk() {
            let (id, origin) = match visit {
                Visit::Enter(id, origin) => (id, origin),
                Visit::Leave(_) => {
                    open.pop();
                    continue;
                }
            };
            let Some(fragment) = fragments.get(id) else {
                open.push(None);
                continue;
            };
            let rect = Rect {
                x: origin.x,
                y: origin.y,
                width: fragment.size.width,
                height: fragment.size.height,
            };
            match (&fragment.kind, fragment.node) {
                (FragmentKind::Box { edges, .. }, Some(node)) => {
                    rendered.boxes.insert(node, rect);
                    rendered.edges.insert(node, *edges);
                }
                (FragmentKind::Box { .. }, None) if !open.is_empty() => {
                    rendered.anonymous.push(rect);
                }
                (FragmentKind::Text { .. }, _) => {
                    if let Some(owner) = open.iter().rev().flatten().next() {
                        rendered.words.entry(*owner).or_default().push(rect);
                    }
                }
                _ => {}
            }
            open.push(fragment.node);
        }
        rendered
    }

    /// The box of `node`, as `[x, y, width, height]`.
    pub fn rect(&self, node: NodeId) -> [f32; 4] {
        self.boxes
            .get(&node)
            .map_or([f32::NAN; 4], |r| [r.x, r.y, r.width, r.height])
    }

    /// The first word fragment inside `node`, as `[x, y]`.
    pub fn first_word(&self, node: NodeId) -> [f32; 2] {
        self.words
            .get(&node)
            .and_then(|w| w.first())
            .map_or([f32::NAN; 2], |r| [r.x, r.y])
    }
}

/// Asserts that `node`'s box is Chrome's, to its rounding (two decimals of
/// LayoutUnit sixty-fourths).
#[track_caller]
pub fn assert_box(rendered: &Rendered, node: NodeId, chrome: [f32; 4]) {
    let ours = rendered.rect(node);
    let close = ours.iter().zip(chrome).all(|(a, b)| (a - b).abs() <= 0.05);
    assert!(close, "box {ours:?}, Chrome's {chrome:?}");
}

/// Asserts where the first word inside `node` is: Chrome puts glyphs on
/// whole pixels, hence the half-pixel tolerance the harness uses too.
#[track_caller]
pub fn assert_word(rendered: &Rendered, node: NodeId, chrome: [f32; 2]) {
    let ours = rendered.first_word(node);
    let close = ours.iter().zip(chrome).all(|(a, b)| (a - b).abs() <= 0.5);
    assert!(close, "first word at {ours:?}, Chrome's {chrome:?}");
}
