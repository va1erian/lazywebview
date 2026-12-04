//! The block formatting context (track C1): CSS 2.1 §9.4.1, §10.3, §10.6,
//! §8.3.1.
//!
//! [`layout`] lays out a block container that establishes a formatting
//! context (the root, a cell, a caption, an inline-block, a float, a block
//! whose `overflow` is not `visible`, `flow-root`): it resolves the box's
//! width and margins from the [`Space`] ([`sizing`], which every track
//! calls), creates the context's [`FloatContext`], stacks the in-flow
//! children with their margins collapsed (`flow.rs`, `collapse.rs`) or
//! hands inline content to `inline::layout`, and sizes the height. Its own
//! margins never collapse with its children's.
//!
//! Heights that percentages resolve against ([`Space::containing_height`]
//! of the children): a definite `height`; else, in quirks mode, the
//! containing height passed through (Chrome resolves a percentage against
//! the nearest ancestor with a height), and `html` and `body` fill the
//! viewport. For a table cell the space's containing height, when C3 gives
//! one, is the cell's own border-box height from its row, so its children
//! resolve percentages against the cell's content box.

mod collapse;
pub(in crate::layout) mod containing;
mod floats;
mod flow;
mod marker;
mod positioned;
pub mod sizing;

#[cfg(test)]
pub(crate) mod fixture;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

pub use self::containing::place_in_viewport;

use self::collapse::Cursor;
use self::flow::Container;
use super::context::{IntrinsicWidths, Laid, LayoutContext, Space};
use super::float::FloatContext;
use super::fragment::{Child, FragmentId, FragmentKind};
use super::inline;
use super::tree::{BoxId, BoxKind, LayoutBox};
use crate::dom::{QuirksMode, known};
use crate::geom::Size;
use crate::limits::clamp_px;
use crate::style::computed::LengthAuto;
use crate::style::{Clear, ComputedStyle, Display, Float, Overflow, StyleId};

/// C1's per-render memo, held by the [`LayoutContext`].
#[derive(Debug, Default)]
pub struct Cache {
    /// Child-link buffers, reused: one is in use per formatting context on
    /// the stack, so a render allocates as many as the deepest nesting of
    /// contexts, not one per box.
    buffers: Vec<Vec<Child>>,
    /// Per box, what the host said about an image's size once asked
    /// (`replaced.rs`): intrinsic sizing and layout both need it.
    pub(in crate::layout) image_sizes: Vec<Option<Option<Size>>>,
    /// Per table cell fragment, the height its content gives it
    /// ([`cell_content_height`]).
    cell_content_heights: HashMap<FragmentId, f32>,
}

/// The border-box height a table cell's content gives it, laid out as
/// `fragment`: its children with the margins that collapse through them
/// into the cell, plus its own vertical borders and paddings, before its
/// own `height` and its row stretch it. What `vertical-align: middle` and
/// `bottom` place the content by (`table-cell-collapsed-margin-align`: the
/// margins are on no fragment, so they cannot be read off the tree).
/// `None` if `fragment` is not a cell laid out by [`layout`].
pub fn cell_content_height(cx: &LayoutContext<'_>, fragment: FragmentId) -> Option<f32> {
    cx.block_cache.cell_content_heights.get(&fragment).copied()
}

/// The intrinsic widths of a block container (a block, a table cell or a
/// caption): its inline content's, or its block children's
/// ([`block_children_widths`]), plus its own borders and paddings.
pub fn intrinsic_widths(cx: &mut LayoutContext<'_>, id: BoxId) -> IntrinsicWidths {
    let styles = cx.styles;
    let Some(container) = cx.boxes.get(id) else {
        return IntrinsicWidths::default();
    };
    let style = styles.get(container.style);
    let content = if container.inline_content {
        inline::intrinsic_widths(cx, id)
    } else {
        block_children_widths(cx, id)
    };
    let border = sizing::border(style);
    let padding = sizing::padding(style, 0.0);
    let extras = clamp_px(border.left + border.right + padding.left + padding.right);
    IntrinsicWidths {
        min: clamp_px(content.min + extras),
        max: clamp_px(content.max + extras),
    }
}

/// The widths of block children ([`sizing::contribution`]): min-content is
/// the widest child's; for max-content, floats in a row sit side by side,
/// as Blink measures them (`block-float-intrinsic-width`). A float, or a
/// box that establishes a formatting context, goes beside the floats
/// before it unless it clears them; an in-flow block starts a new row.
fn block_children_widths(cx: &mut LayoutContext<'_>, id: BoxId) -> IntrinsicWidths {
    let (boxes, styles) = (cx.boxes, cx.styles);
    let mut widths = IntrinsicWidths::default();
    let (mut left, mut right) = (0.0f32, 0.0f32);
    for child in boxes.children(id) {
        let Some(child_box) = boxes.get(child) else {
            continue;
        };
        let style = styles.get(child_box.style);
        if matches!(child_box.kind, BoxKind::Marker(_)) || positioned::is_out_of_flow(style) {
            continue;
        }
        let beside_floats = style.float != Float::None
            || matches!(child_box.kind, BoxKind::Table | BoxKind::Replaced)
            || establishes_formatting_context(style);
        if beside_floats {
            widths.max = widths.max.max(clamp_px(left + right));
            if matches!(style.clear, Clear::Left | Clear::Both) {
                left = 0.0;
            }
            if matches!(style.clear, Clear::Right | Clear::Both) {
                right = 0.0;
            }
        }
        let contribution = sizing::contribution(cx, child);
        widths.min = widths.min.max(contribution.min);
        match style.float {
            Float::Left => left = clamp_px(left + contribution.max),
            Float::Right => right = clamp_px(right + contribution.max),
            Float::None => {
                let floats = clamp_px(left + right);
                let beside = if beside_floats { floats } else { 0.0 };
                widths.max = widths
                    .max
                    .max(floats)
                    .max(clamp_px(beside + contribution.max));
                (left, right) = (0.0, 0.0);
            }
        }
    }
    widths.max = widths.max.max(clamp_px(left + right));
    widths
}

/// Lays out a block container that establishes a formatting context in
/// `space`, its border box `forced` high if given
/// ([`LayoutContext::layout_at_height`]).
pub fn layout(cx: &mut LayoutContext<'_>, id: BoxId, space: Space, forced: Option<f32>) -> Laid {
    let frame = sizing::frame(cx, id, space);
    let styles = cx.styles;
    let (node, style_id) = cx
        .boxes
        .get(id)
        .map_or((None, StyleId(0)), |b| (b.node, b.style));
    let style = styles.get(style_id);
    let extras = frame.vertical_extras();
    let fill = quirks_fill(cx, id, space.containing_height, &frame);
    let cell = is_cell_in_row(cx, id);
    // Not taller than its content needs: `min-height` and `max-height`
    // clamp it as they clamp a content height.
    let forced = forced
        .map(|height| sizing::used_height(style, space.containing_height, extras, height - extras));
    let containing_height = if let Some(height) = forced {
        Some(clamp_px(height - extras).max(0.0))
    } else if cell {
        space
            .containing_height
            .map(|height| clamp_px(height - extras).max(0.0))
    } else {
        children_containing_height(cx, id, style, space.containing_height, extras, fill)
    };
    let container = Container {
        id,
        x: 0.0,
        containing_height,
        quirky: is_quirky_container(cx, id),
        frame,
    };
    let mut floats = FloatContext::new(frame.content_width());
    let mut cursor = Cursor::closed(0.0, Default::default());
    if container.quirky {
        cursor.start_quirky();
    }
    let mut kids = cx.block_cache.buffers.pop().unwrap_or_default();
    let baselines = flow::content(cx, &container, &mut cursor, &mut floats, &mut kids);
    let baselines = marker::place(
        cx,
        &container,
        &mut cursor,
        &mut floats,
        baselines,
        &mut kids,
    );
    // A formatting context root contains its children's margins and its
    // floats (§10.6.7).
    let content =
        clamp_px(cursor.content_bottom() + container.end(cursor.pending())).max(floats.bottom());
    let needed = clamp_px(content + extras);
    let height = if let Some(height) = forced {
        height
    } else if cell {
        // A cell is as tall as its row (C3's second pass) and at least its
        // own `height`, which in a table is a minimum.
        let own = sizing::definite_height(style, None, extras).unwrap_or(0.0);
        needed.max(own).max(space.containing_height.unwrap_or(0.0))
    } else {
        sizing::used_height(style, space.containing_height, extras, content)
            .max(fill.unwrap_or(0.0))
    };
    let size = Size {
        width: frame.width,
        height,
    };
    // A cell's final size is its row's: its table places its boxes.
    if !cell {
        containing::resolve(cx, id, &frame, size, &mut kids, 0);
    }
    let kind = FragmentKind::Box {
        layout_box: id,
        edges: frame.edges(),
    };
    let fragment = cx.fragments.push(kind, node, style_id, size, &kids);
    if cell {
        cx.block_cache.cell_content_heights.insert(fragment, needed);
    }
    kids.clear();
    cx.block_cache.buffers.push(kids);
    Laid {
        fragment,
        size,
        margin: frame.margin,
        baselines,
    }
}

/// Whether a block-level box of kind `Block` styled `style` establishes a
/// formatting context of its own (CSS 2.1 §9.4.1), and so is laid out
/// through [`LayoutContext::layout`] rather than in its parent's flow.
/// `overflow: clip` does not (CSS Overflow 3).
fn establishes_formatting_context(style: &ComputedStyle) -> bool {
    let scrolls = |overflow| !matches!(overflow, Overflow::Visible | Overflow::Clip);
    style.float != Float::None
        || scrolls(style.overflow_x)
        || scrolls(style.overflow_y)
        || matches!(
            style.display,
            Display::FlowRoot | Display::InlineBlock | Display::TableCell | Display::TableCaption
        )
}

/// Whether `id` is a cell in a row, whose containing height C3 sets to
/// the row's. A cell anywhere else (before C3's fix-up wraps it) is sized
/// like a block.
fn is_cell_in_row(cx: &LayoutContext<'_>, id: BoxId) -> bool {
    let kind = |id| cx.boxes.get(id).map(|b| b.kind);
    kind(id) == Some(BoxKind::TableCell)
        && cx.boxes.parent(id).and_then(kind) == Some(BoxKind::TableRow)
}

/// Whether `id`'s parent is a table cell.
fn is_cell_child(cx: &LayoutContext<'_>, id: BoxId) -> bool {
    cx.boxes
        .parent(id)
        .and_then(|parent| cx.boxes.get(parent))
        .is_some_and(|b| b.kind == BoxKind::TableCell)
}

/// What percentage heights of `id`'s children resolve against: its
/// content height if its height is definite (or it fills the viewport,
/// `fill`), else in quirks mode its own containing height unless it is a
/// table cell's child (Blink's `IsTableCellChild`: `table-cell-percent-content-quirks`),
/// else nothing. An anonymous block, or the wrapper standing for an inline
/// around blocks, passes its own through: Chrome skips anonymous wrappers
/// when it looks for the block a percentage is of.
fn children_containing_height(
    cx: &LayoutContext<'_>,
    id: BoxId,
    style: &ComputedStyle,
    containing_height: Option<f32>,
    extras: f32,
    fill: Option<f32>,
) -> Option<f32> {
    let element_style = |b: &LayoutBox| b.node.and_then(|node| cx.styles.of(node)) == Some(b.style);
    if cx.boxes.get(id).is_some_and(|b| !element_style(b)) {
        return containing_height;
    }
    let own = sizing::definite_height(style, containing_height, extras).or(fill);
    match own {
        Some(height) => Some(clamp_px(height - extras).max(0.0)),
        None if cx.document.quirks_mode == QuirksMode::Quirks && !is_cell_child(cx, id) => {
            containing_height
        }
        None => None,
    }
}

/// In quirks mode `html` and an in-flow `body` with `height: auto` are at least as
/// tall as their containing block less their margins: the viewport, then
/// `html`'s content box (`parse-quirks-no-doctype`: body is 784 px high in
/// an 800 px viewport). The border-box height they fill, if this is one.
fn quirks_fill(
    cx: &LayoutContext<'_>,
    id: BoxId,
    containing_height: Option<f32>,
    frame: &sizing::Frame,
) -> Option<f32> {
    if cx.document.quirks_mode != QuirksMode::Quirks {
        return None;
    }
    let layout_box = cx.boxes.get(id)?;
    let style = cx.styles.get(layout_box.style);
    if style.height != LengthAuto::Auto || style.float != Float::None {
        return None;
    }
    if cx.boxes.root() != Some(id) && !is_body(cx, id) {
        return None;
    }
    let margins = frame.margin.top + frame.margin.bottom;
    containing_height.map(|height| clamp_px(height - margins).max(0.0))
}

/// Whether `id` is the body's box: the root's child for the `body` element.
fn is_body(cx: &LayoutContext<'_>, id: BoxId) -> bool {
    cx.boxes.parent(id).is_some()
        && cx.boxes.parent(id) == cx.boxes.root()
        && cx
            .boxes
            .get(id)
            .and_then(|b| b.node)
            .and_then(|node| cx.document.element(node))
            .is_some_and(|element| element.is_html(known::BODY))
}

/// Whether `id` drops quirky margins at its edges: in quirks mode, the body
/// and table cells (Blink's `IsQuirkyContainer`).
fn is_quirky_container(cx: &LayoutContext<'_>, id: BoxId) -> bool {
    cx.document.quirks_mode == QuirksMode::Quirks
        && (cx.boxes.get(id).map(|b| b.kind) == Some(BoxKind::TableCell) || is_body(cx, id))
}
