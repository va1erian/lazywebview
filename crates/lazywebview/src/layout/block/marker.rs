//! A list item's outside marker ([`list::marker`]): beside the item's
//! first line, or, when the item has none, on a line of its own at the
//! top of its content, which makes an empty `<li>` one line high
//! (`block-lists-markers`).

use super::collapse::{Cursor, Placed, Strut};
use super::floats::release;
use super::flow::Container;
use crate::layout::context::{Baselines, LayoutContext};
use crate::layout::float::FloatContext;
use crate::layout::fragment::Child;
use crate::layout::list::marker;
use crate::layout::tree::BoxKind;
use crate::limits::clamp_px;
use crate::style::ListStylePosition;

/// Lays out and places the outside marker of `container`, if it has one,
/// given its content's `baselines` (from its border box); returns its
/// baselines with the marker's line counted.
pub(super) fn place(
    cx: &mut LayoutContext<'_>,
    container: &Container,
    cursor: &mut Cursor,
    floats: &mut FloatContext,
    baselines: Option<Baselines>,
    kids: &mut Vec<Child>,
) -> Option<Baselines> {
    let boxes = cx.boxes;
    let Some(id) = boxes.first_child(container.id) else {
        return baselines;
    };
    let outside = boxes.get(id).is_some_and(|b| {
        matches!(b.kind, BoxKind::Marker(_))
            && cx.styles.get(b.style).inherited.list_style_position == ListStylePosition::Outside
    });
    if !outside {
        return baselines;
    }
    let Some(laid) = marker::layout(cx, id) else {
        return baselines;
    };
    let origin = container.frame.content_origin();
    if let Some(baselines) = baselines {
        kids.push(marker::outside(&laid, origin.x, baselines.first));
        return Some(baselines);
    }
    let y = if cursor.is_open() {
        let y = cursor.place(Placed {
            top: cursor.pending(),
            height: laid.height,
            bottom: Strut::default(),
            through: false,
        });
        let top = cursor.content_top();
        release(floats, top, container.corner(top), kids);
        y
    } else {
        cursor.reach(laid.height);
        0.0
    };
    let baseline = clamp_px(origin.y + y + laid.baseline);
    kids.push(marker::outside(&laid, origin.x, baseline));
    Some(Baselines {
        first: baseline,
        last: baseline,
    })
}
