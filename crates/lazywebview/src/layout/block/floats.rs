//! What block layout does around floats (CSS 2.1 §9.5): places the floats
//! met among blocks, gives children with `clear` their clearance, and fits
//! boxes that may not overlap a float (tables, images, blocks that
//! establish a formatting context) beside the floats or below them.
//!
//! Floats met while the container's top margin is still open are held
//! ([`Held`]) and placed once something resolves that margin: a line, a
//! box with a border or padding on top, a box that establishes a formatting
//! context, clearance, or the container's end.

use super::collapse::{Cursor, Placed, Strut};
use super::flow::{Container, leading_margins};
use super::sizing;
use crate::geom::{Point, Size};
use crate::layout::context::{Baselines, LayoutContext, Sizing, Space};
use crate::layout::float::{FloatContext, Held, Room};
use crate::layout::fragment::Child;
use crate::layout::tree::{BoxId, BoxKind};
use crate::limits::clamp_px;
use crate::style::computed::LengthAuto;
use crate::style::{Clear, ComputedStyle};

/// The container's content box, as floats inside it see it.
fn within(container: &Container) -> Room {
    Room {
        left: container.x,
        width: container.frame.content_width(),
    }
}

pub(super) fn top_margin(style: &ComputedStyle, container: &Container) -> f32 {
    sizing::length_or_zero(style.margin.top, container.frame.content_width())
}

/// Places the held floats at `top` or below and links them into `kids`,
/// offset from `corner`: the formatting-context top-left of the box whose
/// children `kids` are.
pub(super) fn release(floats: &mut FloatContext, top: f32, corner: Point, kids: &mut Vec<Child>) {
    if !floats.holds() {
        return;
    }
    floats.release(top, |fragment, at| {
        kids.push(Child {
            offset: Point {
                x: clamp_px(at.x - corner.x),
                y: clamp_px(at.y - corner.y),
            },
            fragment,
        });
    });
}

/// Before a child that may not sit beside them or must clear them, the
/// floats waiting for an open container's top resolve it without the
/// child's margins, as Chrome does: the child then starts below that top.
fn resolve_for(
    floats: &mut FloatContext,
    container: &Container,
    cursor: &mut Cursor,
    kids: &mut Vec<Child>,
) {
    if cursor.is_open() && floats.holds() {
        cursor.close();
        let top = cursor.content_top();
        release(floats, top, container.corner(top), kids);
    }
}

/// Lays out a float found among blocks and places it where the next block
/// would start, or holds it while the container's top is open.
pub(super) fn float(
    cx: &mut LayoutContext<'_>,
    id: BoxId,
    style: &ComputedStyle,
    container: &Container,
    cursor: &Cursor,
    floats: &mut FloatContext,
    kids: &mut Vec<Child>,
) {
    let width = container.frame.content_width();
    let laid = cx.layout(
        id,
        Space {
            containing_width: width,
            available_width: width,
            containing_height: container.containing_height,
            sizing: Sizing::FitContent,
        },
    );
    let size = Size {
        width: clamp_px(laid.size.width + laid.margin.left + laid.margin.right).max(0.0),
        height: clamp_px(laid.size.height + laid.margin.top + laid.margin.bottom).max(0.0),
    };
    let float = Held {
        fragment: laid.fragment,
        side: style.float,
        size,
        margin: Point {
            x: laid.margin.left,
            y: laid.margin.top,
        },
        within: within(container),
    };
    floats.hold(float);
    if !cursor.is_open() {
        let corner = container.corner(cursor.content_top());
        // Nothing else is held once the top is resolved, so this places
        // only this float: below the floats it clears (§9.5.1 rule 10). A
        // held one ignores its `clear`.
        let top = floats.clear(style.clear, cursor.position());
        release(floats, top, corner, kids);
    }
}

/// Where a child with `clear` must start, if the floats push it below where
/// it would otherwise be (§9.5.2): its border-box top, in formatting-context
/// coordinates. `None` when it has no clearance. Held floats are placed
/// first, where the container's top would be without the child's margin,
/// as Chrome resolves it.
pub(super) fn clearance(
    cx: &LayoutContext<'_>,
    id: BoxId,
    style: &ComputedStyle,
    cursor: &mut Cursor,
    floats: &mut FloatContext,
    container: &Container,
    kids: &mut Vec<Child>,
) -> Option<f32> {
    if style.clear == Clear::None {
        return None;
    }
    resolve_for(floats, container, cursor, kids);
    let above = cursor.above();
    let base = container.frame.content_width();
    let own = Strut::top(style, top_margin(style, container)).join(leading_margins(cx, id, base));
    let hypothetical = above.resolved(above.strut.join(own));
    let cleared = floats.clear(style.clear, hypothetical);
    (cleared > hypothetical).then_some(cleared)
}

/// Lays out and places a child that establishes its own formatting context
/// (a table, an image, a cell, a block with `overflow` or `flow-root`):
/// its margins collapse with its siblings' but not with its children's,
/// and it goes beside the floats where it fits, else below them. Returns
/// its border-box top from the content box and its baselines.
#[allow(clippy::too_many_arguments)]
pub(super) fn independent(
    cx: &mut LayoutContext<'_>,
    id: BoxId,
    kind: BoxKind,
    style: &ComputedStyle,
    container: &Container,
    cursor: &mut Cursor,
    floats: &mut FloatContext,
    kids: &mut Vec<Child>,
) -> (f32, Option<Baselines>) {
    let width = container.frame.content_width();
    resolve_for(floats, container, cursor, kids);
    let cleared = clearance(cx, id, style, cursor, floats, container, kids);
    let top = cleared.unwrap_or_else(|| {
        let above = cursor.above();
        above.resolved(
            above
                .strut
                .join(Strut::top(style, top_margin(style, container))),
        )
    });
    let sizing = if matches!(kind, BoxKind::Table | BoxKind::Replaced) {
        Sizing::FitContent
    } else {
        Sizing::Stretch
    };
    let mut space = Space {
        containing_width: width,
        available_width: width,
        containing_height: container.containing_height,
        sizing,
    };
    let needed = needed_size(cx, id, kind, style, space);
    let (y, room) = floats.fit(top, needed, within(container));
    let (shift, available) = beside(style, container, room);
    space.available_width = available;
    let laid = cx.layout(id, space);
    // Moved down past floats, it is placed like a box with clearance.
    let y = if cleared.is_some() || y > top {
        cursor.place_cleared(
            y,
            laid.size.height,
            Strut::bottom(style, laid.margin.bottom),
        )
    } else {
        cursor.place(Placed {
            top: cursor.pending().join(Strut::top(style, laid.margin.top)),
            height: laid.size.height,
            bottom: Strut::bottom(style, laid.margin.bottom),
            through: false,
        })
    };
    let origin = container.frame.content_origin();
    kids.push(Child {
        offset: Point {
            x: clamp_px(origin.x + shift + laid.margin.left),
            y: clamp_px(origin.y + y),
        },
        fragment: laid.fragment,
    });
    (y, laid.baselines)
}

/// The border-box size a box must find room for beside the floats, known
/// without laying it out: a block that stretches shrinks into any room, a
/// table into its min-content width; anything else is as wide as its frame
/// says. Only a definite height is checked against the floats below.
fn needed_size(
    cx: &mut LayoutContext<'_>,
    id: BoxId,
    kind: BoxKind,
    style: &ComputedStyle,
    space: Space,
) -> Size {
    let auto = style.width == LengthAuto::Auto;
    let width = match kind {
        BoxKind::Table if auto => cx.intrinsic_widths(id).min,
        BoxKind::Table | BoxKind::Replaced => sizing::frame(cx, id, space).width,
        _ if auto => 0.0,
        _ => sizing::frame(cx, id, space).width,
    };
    let border = sizing::border(style);
    let padding = sizing::padding(style, space.containing_width);
    let extras = clamp_px(border.top + border.bottom + padding.top + padding.bottom);
    Size {
        width,
        height: sizing::definite_height(style, space.containing_height, extras).unwrap_or(0.0),
    }
}

/// How far right of the container's content-box left edge the box's
/// margin box starts, and the width it may take, in `room`. Its margins
/// may overlap the floats: its border box starts at the floats' edge or at
/// its own margin, whichever is further in (`block-float-bfc-fit`).
fn beside(style: &ComputedStyle, container: &Container, room: Room) -> (f32, f32) {
    let width = container.frame.content_width();
    let margin = |m| sizing::length_or_zero(m, width);
    let (left, right) = (margin(style.margin.left), margin(style.margin.right));
    let room_left = clamp_px(room.left - container.x);
    let room_right = clamp_px(room_left + room.width);
    // Where no float intrudes the room is the content box: the margins
    // alone decide, negative ones included.
    let start = if room_left > 0.0 {
        room_left.max(left)
    } else {
        left
    };
    let end = if room_right < width {
        room_right.min(width - right)
    } else {
        width - right
    };
    let shift = clamp_px(start - left);
    (shift, clamp_px(end - start + left + right).max(0.0))
}
