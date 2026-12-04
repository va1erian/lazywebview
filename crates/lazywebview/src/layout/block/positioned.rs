//! Absolutely positioned and fixed boxes among blocks (CSS 2.1 §9.6,
//! §10.3.7, §10.6.4): out of flow, so they take no room and their margins
//! collapse with nothing.
//!
//! The computed style has no `top`, `right`, `bottom` or `left` yet, so
//! every inset is `auto` and a box goes to its static position: where it
//! would have started in flow, with the margins pending above it resolved
//! (`block-absolute-static-position`). Its containing block is taken to be
//! the initial one, as when no ancestor is positioned: it shrinks to fit
//! between its static left and the viewport's right edge. That edge is
//! measured from the formatting context's origin, exact for a box whose
//! formatting context is the root's and an overestimate inside a cell or
//! an inline-block.

use super::collapse::Cursor;
use super::flow::Container;
use crate::geom::Point;
use crate::layout::context::{LayoutContext, Sizing, Space};
use crate::layout::fragment::Child;
use crate::layout::tree::BoxId;
use crate::limits::clamp_px;
use crate::style::{ComputedStyle, Position};

/// Whether a box with `style` is out of flow.
pub(super) fn is_out_of_flow(style: &ComputedStyle) -> bool {
    matches!(style.position, Position::Absolute | Position::Fixed)
}

/// Lays out the out-of-flow child `id` and links it at its static
/// position, leaving `cursor` as it was.
pub(super) fn place(
    cx: &mut LayoutContext<'_>,
    id: BoxId,
    container: &Container,
    cursor: &Cursor,
    kids: &mut Vec<Child>,
) {
    let viewport = cx.viewport;
    let laid = cx.layout(
        id,
        Space {
            containing_width: viewport.width,
            available_width: clamp_px(viewport.width - container.x).max(0.0),
            containing_height: Some(viewport.height),
            sizing: Sizing::FitContent,
        },
    );
    // While the container's top is open its content box starts wherever
    // the margins collapsing into it put it, and so does the box.
    let top = if cursor.is_open() {
        0.0
    } else {
        clamp_px(cursor.content_bottom() + cursor.pending().resolve())
    };
    let origin = container.frame.content_origin();
    kids.push(Child {
        offset: Point {
            x: clamp_px(origin.x + laid.margin.left),
            y: clamp_px(origin.y + top + laid.margin.top),
        },
        fragment: laid.fragment,
    });
}
