//! The boxes a positioned cell placed by their `top` or `bottom` stay where
//! its padding box puts them when `vertical-align` moves its content down
//! (`block-absolute-positioned-cell`); one at its static position moves with
//! the content (`block-absolute-cell-static-position`).

use crate::geom::Point;
use crate::layout::block::containing::{self, repush};
use crate::layout::context::LayoutContext;
use crate::layout::fragment::{Child, FragmentId, FragmentKind};
use crate::layout::tree::BoxId;
use crate::limits::clamp_px;
use crate::style::Position;
use crate::style::computed::LengthAuto;

/// `kids`, a cell's content already moved `down`, with `down` taken back off
/// the `absolute` boxes the cell placed by an inset, however deep in its
/// content they are linked; `None` if there are none. A containing block
/// inside it holds its own boxes still, or moves them as it should.
pub fn hold(cx: &mut LayoutContext<'_>, kids: &[Child], down: f32) -> Option<Vec<Child>> {
    let mut held: Option<Vec<Child>> = None;
    for (index, kid) in kids.iter().enumerate() {
        let moved = if is_placed_by_inset(cx, kid.fragment) {
            Some(Child {
                offset: Point {
                    x: kid.offset.x,
                    y: clamp_px(kid.offset.y - down),
                },
                fragment: kid.fragment,
            })
        } else if is_open_box(cx, kid.fragment) {
            let inner = cx.fragments.kids(kid.fragment).to_vec();
            hold(cx, &inner, down).map(|inner| Child {
                offset: kid.offset,
                fragment: repush(cx, kid.fragment, &inner),
            })
        } else {
            None
        };
        match (moved, &mut held) {
            (Some(child), Some(list)) => list.push(child),
            (Some(child), None) => {
                let mut list = kids.get(..index).unwrap_or(&[]).to_vec();
                list.push(child);
                held = Some(list);
            }
            (None, Some(list)) => list.push(*kid),
            (None, None) => {}
        }
    }
    held
}

/// The box a fragment is, if it is not an anchor or text.
fn box_of(cx: &LayoutContext<'_>, fragment: FragmentId) -> Option<BoxId> {
    if cx.fragments.is_anchor(fragment) {
        return None;
    }
    match cx.fragments.get(fragment)?.kind {
        FragmentKind::Box { layout_box, .. } => Some(layout_box),
        _ => None,
    }
}

/// An `absolute` box placed, with a vertical inset, by the cell.
fn is_placed_by_inset(cx: &LayoutContext<'_>, fragment: FragmentId) -> bool {
    let Some(id) = box_of(cx, fragment) else {
        return false;
    };
    cx.boxes.get(id).is_some_and(|b| {
        let style = cx.styles.get(b.style);
        style.position == Position::Absolute
            && (style.inset.top != LengthAuto::Auto || style.inset.bottom != LengthAuto::Auto)
    })
}

/// A box whose content the cell's boxes may be linked in: not itself an
/// out-of-flow box, nor a containing block of its own.
fn is_open_box(cx: &LayoutContext<'_>, fragment: FragmentId) -> bool {
    box_of(cx, fragment).is_some_and(|id| {
        !containing::is_containing_block(cx, id)
            && cx
                .boxes
                .get(id)
                .is_some_and(|b| cx.styles.get(b.style).position != Position::Absolute)
    })
}
