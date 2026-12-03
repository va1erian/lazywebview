//! Zero-size layout, so the pipeline runs end to end before the formatting
//! contexts exist: every box gets a zero-size fragment at its parent's
//! origin, which is enough for the dump to report a `box` for every rendered
//! element. Each track replaces its calls to [`subtree`] with real layout;
//! [`empty`] stays as what the dispatcher returns for a box that is not a
//! formatting context.

use super::context::{Laid, LayoutContext};
use super::fragment::{BoxEdges, Child, FragmentKind};
use super::tree::{BoxId, BoxKind};
use crate::geom::{Edges, Point, Size};
use crate::style::StyleId;

/// A zero-size fragment for `id` alone.
pub fn empty(cx: &mut LayoutContext<'_>, id: BoxId) -> Laid {
    zero(cx, id, &[])
}

/// Zero-size fragments for `id` and every box below it except text and
/// markers, which have no element to report.
pub fn subtree(cx: &mut LayoutContext<'_>, id: BoxId) -> Laid {
    let mut kids = Vec::new();
    for child in cx.boxes.children(id) {
        let is_text = matches!(
            cx.boxes.get(child).map(|b| b.kind),
            Some(BoxKind::Text | BoxKind::Marker(_))
        );
        if !is_text {
            kids.push(Child {
                offset: Point::default(),
                fragment: subtree(cx, child).fragment,
            });
        }
    }
    zero(cx, id, &kids)
}

fn zero(cx: &mut LayoutContext<'_>, id: BoxId, kids: &[Child]) -> Laid {
    let (node, style) = cx
        .boxes
        .get(id)
        .map_or((None, StyleId(0)), |b| (b.node, b.style));
    let kind = FragmentKind::Box {
        layout_box: id,
        edges: BoxEdges::default(),
    };
    let fragment = cx.fragments.push(kind, node, style, Size::default(), kids);
    Laid {
        fragment,
        size: Size::default(),
        margin: Edges::default(),
        baselines: None,
    }
}
