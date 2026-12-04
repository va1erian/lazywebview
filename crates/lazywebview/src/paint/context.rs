//! The painting order (CSS 2.1 appendix E), over the nodes of the
//! [`Scene`](super::scene::Scene).
//!
//! The page and each *context* inside it is painted in five passes over
//! its nodes:
//!
//! 0. positioned boxes with a negative `z-index`, each painted whole;
//! 1. the decoration (background and border) of in-flow blocks, in tree
//!    order, table parts in their layers;
//! 2. floats, each painted whole;
//! 3. inline content in tree order: the decoration of inline boxes, text and
//!    its decorations, images, and inline-blocks and inline-tables, each
//!    painted whole;
//! 4. positioned boxes (`relative`, `absolute`, `fixed`), each painted
//!    whole: `z-index: auto` and 0 in tree order, then the positive ones
//!    by `z-index` (steps 8 and 9 of appendix E).
//!
//! A positioned box is a context whatever its `z-index`, and the positioned
//! boxes inside it belong to it, not to the context around it. Chrome gives
//! a `z-index: auto` box no context of its own, so a positioned descendant
//! of one is ordered with the boxes outside it; here it stays inside.
//!
//! A float, an inline-block and a box whose content is clipped are painted
//! *whole*: as a context of their own, all three passes over their subtree
//! at the place where the parent's pass meets them. For a clipped box this
//! departs from Chrome, which paints its content with the surrounding
//! passes; it keeps one clip around everything inside, which matters more
//! (AGENTS.md: no clip per box) than the order of overlapping content from
//! different boxes.
//!
//! Contexts nest only as deep as the box tree does; they run on an explicit
//! stack, and the stack has a limit anyway.

use super::own;
use super::painter::Painter;
use super::scene::{Flow, Scene};
use super::{canvas, image, text};
use crate::display_list::Item;
use crate::limits::MAX_BOX_DEPTH;

/// Contexts nest through floats, inline-blocks and clipped boxes, each a
/// level of the box tree, so a page cannot legitimately go past this.
const MAX_CONTEXT_DEPTH: usize = MAX_BOX_DEPTH + 1;

#[derive(Clone, Copy, PartialEq)]
enum Pass {
    Negative,
    Blocks,
    Floats,
    Inline,
    Positioned,
}

/// A context being painted.
struct Context {
    root: usize,
    pass: Pass,
    /// The next node of the pass.
    cursor: usize,
    /// Whether a clip was pushed for it, so it must be popped.
    clip_open: bool,
    /// The clip is empty, so everything inside it is cut away.
    hidden: bool,
    /// The positioned boxes of this context, by `z-index` and then tree
    /// order: node index and `z-index`.
    layers: Vec<(usize, i32)>,
    /// How many of `layers` are painted.
    painted_layers: usize,
}

/// What a pass found at a node.
enum Step {
    /// Look at the node's children next.
    Descend,
    /// Nothing below this node belongs to this pass.
    Skip,
    /// Paint this node whole, as a context.
    Nested,
}

/// Paints the whole page.
pub(super) fn paint_page(painter: &mut Painter<'_>) {
    canvas::paint(painter);
    let mut stack: Vec<Context> = Vec::new();
    if let Some(root) = begin(painter, 0) {
        stack.push(root);
    }
    while let Some(context) = stack.last_mut() {
        match advance(painter, context) {
            Some(child) => {
                if stack.len() < MAX_CONTEXT_DEPTH
                    && let Some(child) = begin(painter, child)
                {
                    stack.push(child);
                }
            }
            None => finish_pass(painter, &mut stack),
        }
    }
}

/// Starts the context at `index`: its own decoration, then its clip.
fn begin(painter: &mut Painter<'_>, index: usize) -> Option<Context> {
    let node = painter.scene.node(index)?;
    own::paint_self(painter, index);
    let mut clip_open = false;
    let mut hidden = false;
    if node.clipped {
        let geometry = super::geometry::BoxGeometry::of(node);
        clip_open = painter
            .push(Item::PushClip {
                rect: geometry.padding,
                radii: geometry.padding_radii,
            })
            .is_some();
        // A clip with no area shows nothing: drawing the content without it
        // would show what the page meant to hide (the preheader trick).
        hidden = !clip_open;
    }
    if !hidden {
        own::paint_parts(painter, index);
        image::paint(painter, index);
    }
    Some(Context {
        root: index,
        pass: Pass::Negative,
        cursor: index + 1,
        clip_open,
        hidden,
        layers: if hidden {
            Vec::new()
        } else {
            layers(painter.scene, index)
        },
        painted_layers: 0,
    })
}

/// Moves a context to its next pass, or ends it.
fn finish_pass(painter: &mut Painter<'_>, stack: &mut Vec<Context>) {
    let Some(context) = stack.last_mut() else {
        return;
    };
    context.pass = match context.pass {
        Pass::Negative => Pass::Blocks,
        Pass::Blocks => Pass::Floats,
        Pass::Floats => Pass::Inline,
        Pass::Inline => Pass::Positioned,
        Pass::Positioned => {
            if context.clip_open {
                painter.push(Item::PopClip);
            }
            stack.pop();
            return;
        }
    };
    context.cursor = context.root + 1;
}

/// Runs the context's current pass from its cursor until it needs a nested
/// context (returned) or the pass is done (`None`).
fn advance(painter: &mut Painter<'_>, context: &mut Context) -> Option<usize> {
    let scene = painter.scene;
    if matches!(context.pass, Pass::Negative | Pass::Positioned) {
        return next_layer(context);
    }
    let end = if context.hidden {
        0
    } else {
        scene.node(context.root).map_or(0, |root| root.end)
    };
    while context.cursor < end {
        let index = context.cursor;
        let node = scene.node(index)?;
        let step = match context.pass {
            Pass::Blocks => blocks(painter, index),
            Pass::Floats => floats(painter, index),
            Pass::Inline => inline(painter, index),
            Pass::Negative | Pass::Positioned => return None,
        };
        let next = node.end.max(index + 1);
        match step {
            Step::Descend => context.cursor = index + 1,
            Step::Skip => context.cursor = next,
            Step::Nested => {
                context.cursor = next;
                return Some(index);
            }
        }
    }
    None
}

/// The next positioned box of the pass, if it is of the pass's kind: the
/// layers are sorted, so the negative ones come first.
fn next_layer(context: &mut Context) -> Option<usize> {
    let &(index, z) = context.layers.get(context.painted_layers)?;
    if (z < 0) != (context.pass == Pass::Negative) {
        return None;
    }
    context.painted_layers += 1;
    Some(index)
}

/// The positioned boxes that belong to the context at `root`, sorted by
/// `z-index` (stably, so by tree order within one). A context nested in it
/// (a float, an inline-block, a clipped or a positioned box) keeps its own.
fn layers(scene: &Scene<'_>, root: usize) -> Vec<(usize, i32)> {
    let mut layers = Vec::new();
    if !scene.has_positioned {
        return layers;
    }
    let end = scene.node(root).map_or(0, |node| node.end);
    let mut index = root + 1;
    while index < end {
        let Some(node) = scene.node(index) else {
            break;
        };
        let next = node.end.max(index + 1);
        if node.positioned {
            layers.push((index, node.style.z_index.unwrap_or(0)));
        }
        let own_context = node.positioned
            || matches!(node.flow, Flow::Hidden | Flow::Float | Flow::AtomicInline)
            || (node.flow == Flow::Block && node.clipped);
        index = if own_context { next } else { index + 1 };
    }
    layers.sort_by_key(|&(_, z)| z);
    layers
}

fn blocks(painter: &mut Painter<'_>, index: usize) -> Step {
    let Some(node) = painter.scene.node(index) else {
        return Step::Skip;
    };
    if node.positioned {
        return Step::Skip;
    }
    match node.flow {
        Flow::Block if node.clipped => Step::Nested,
        Flow::Block => {
            own::paint(painter, index);
            Step::Descend
        }
        Flow::Hidden | Flow::Float | Flow::AtomicInline => Step::Skip,
        // Inline content, and anything in it, belongs to the later passes.
        Flow::InlineBox | Flow::Line | Flow::Text => Step::Skip,
    }
}

fn floats(painter: &mut Painter<'_>, index: usize) -> Step {
    let Some(node) = painter.scene.node(index) else {
        return Step::Skip;
    };
    if node.positioned {
        return Step::Skip;
    }
    match node.flow {
        Flow::Float => Step::Nested,
        Flow::Hidden | Flow::AtomicInline | Flow::Text => Step::Skip,
        Flow::Block if node.clipped => Step::Skip,
        Flow::Block | Flow::InlineBox | Flow::Line => Step::Descend,
    }
}

fn inline(painter: &mut Painter<'_>, index: usize) -> Step {
    let Some(node) = painter.scene.node(index) else {
        return Step::Skip;
    };
    if node.positioned {
        return Step::Skip;
    }
    match node.flow {
        Flow::Hidden | Flow::Float => Step::Skip,
        Flow::AtomicInline => Step::Nested,
        // Painted whole in the first pass, if it is a block.
        Flow::Block if node.clipped => Step::Skip,
        Flow::Block => {
            image::paint(painter, index);
            Step::Descend
        }
        Flow::InlineBox => {
            own::paint(painter, index);
            image::paint(painter, index);
            Step::Descend
        }
        Flow::Line => Step::Descend,
        Flow::Text => {
            text::paint(painter, index);
            Step::Skip
        }
    }
}
