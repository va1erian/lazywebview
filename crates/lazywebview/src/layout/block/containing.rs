//! Containing blocks of out-of-flow boxes (CSS 2.1 §10.1): the boxes that
//! find the anchors left in flow ([`positioned::anchor`]) and place them.
//!
//! A positioned block container is the containing block of the `absolute`
//! boxes in it; the viewport is that of the `fixed` ones and of the
//! `absolute` ones with no positioned ancestor. Their geometry is only
//! known once that box is laid out, and a fragment from
//! [`LayoutContext::layout`] may not depend on where it ends up (it is
//! cached per `Space`). So a box laid out in flow leaves an anchor, which
//! travels up with the fragments it is in, and the containing block, once
//! its own height is final, looks for the anchors below it ([`resolve`],
//! [`place_in_viewport`]) and lays their boxes out against its padding box.
//!
//! Each placed box takes its anchor's place: the fragments between the
//! containing block and the anchor are pushed again with it instead, so
//! tree order (paint order, reading order) and the opacity and link of the
//! boxes around it stay as in the document. A fragment that holds no anchor
//! is never entered, and one whose anchors are all placed holds none any
//! more, so each is searched by its containing block and only by the ones
//! further up while an anchor below it is still waiting.
//!
//! The owner of an anchor is decided in the box tree ([`owner`]). A
//! positioned table, row group or row places its boxes itself once its
//! geometry is final (`layout/table/place.rs`), and so does a cell, whose
//! final size only its table knows. A positioned inline cannot place
//! anything: the block containers right inside it stand in for it. An
//! anchor that ended up outside its owner's
//! fragment (a float released into an ancestor) is placed against the
//! owner's fragment if the search met it, and the viewport places whatever
//! is left, so no box is lost.

use std::collections::HashMap;

use super::positioned::{self, ContainingBlock};
use super::sizing::Frame;
use crate::geom::{Edges, Point, Size};
use crate::layout::context::LayoutContext;
use crate::layout::fragment::{Child, FragmentId, FragmentKind};
use crate::layout::tree::{BoxId, BoxKind};
use crate::limits::clamp_px;
use crate::style::{Direction, Position, StyleId};

/// Whether `id` places the `absolute` boxes in it: a positioned block
/// container, table, row group or row, or a block container standing in
/// for a positioned inline.
pub(in crate::layout) fn is_containing_block(cx: &LayoutContext<'_>, id: BoxId) -> bool {
    let kind = |id| cx.boxes.get(id).map(|b| b.kind);
    let positioned = |id| {
        cx.boxes
            .get(id)
            .is_some_and(|b| cx.styles.get(b.style).position != Position::Static)
    };
    match kind(id) {
        // Chrome places against the table's padding box, captions
        // included, and the row's or row group's box
        // (`block-absolute-positioned-table`, `block-absolute-positioned-row`).
        Some(BoxKind::Table | BoxKind::TableRowGroup | BoxKind::TableRow) => positioned(id),
        Some(BoxKind::Block | BoxKind::TableCell | BoxKind::TableCaption) => {
            let mut at = Some(id);
            while let Some(current) = at {
                if positioned(current) {
                    return true;
                }
                at = cx
                    .boxes
                    .parent(current)
                    .filter(|&p| kind(p) == Some(BoxKind::Inline));
            }
            false
        }
        _ => false,
    }
}

/// The box that places the out-of-flow box `id`: `None` for the viewport.
fn owner(cx: &LayoutContext<'_>, id: BoxId) -> Option<BoxId> {
    let fixed = cx
        .boxes
        .get(id)
        .is_some_and(|b| cx.styles.get(b.style).position == Position::Fixed);
    if fixed {
        return None;
    }
    let mut at = cx.boxes.parent(id);
    while let Some(current) = at {
        if is_containing_block(cx, current) {
            return Some(current);
        }
        at = cx.boxes.parent(current);
    }
    None
}

/// One containing block's search of its subtree.
struct Search {
    /// The box searching; `None` for the viewport.
    own: Option<BoxId>,
    block: ContainingBlock,
    /// The containing blocks met on the way, for anchors that are not
    /// below their owner's fragment.
    seen: HashMap<BoxId, ContainingBlock>,
}

/// If the block container `id` is a containing block, places the
/// `absolute` boxes anchored in `kids[start..]` (its children, offsets from
/// its border box) against its padding box: `frame`'s borders inside its
/// final `size`.
pub(super) fn resolve(
    cx: &mut LayoutContext<'_>,
    id: BoxId,
    frame: &Frame,
    size: Size,
    kids: &mut Vec<Child>,
    start: usize,
) {
    resolve_within(cx, id, frame.border, size, kids, start);
}

/// [`resolve`] for any box: its padding box is its `border` inside `size`.
pub(in crate::layout) fn resolve_within(
    cx: &mut LayoutContext<'_>,
    id: BoxId,
    border: Edges<f32>,
    size: Size,
    kids: &mut Vec<Child>,
    start: usize,
) {
    let tail = kids.get(start..).unwrap_or(&[]);
    if !is_containing_block(cx, id)
        || !tail
            .iter()
            .any(|kid| cx.fragments.holds_absolute(kid.fragment))
    {
        return;
    }
    let style = cx.boxes.get(id).map_or(StyleId(0), |b| b.style);
    let mut search = Search {
        own: Some(id),
        block: padding_box(border.left, border.top, border, size, cx, style),
        seen: HashMap::new(),
    };
    let tail = tail.to_vec();
    if let Some(placed) = relink(cx, &mut search, &tail, Point::default()) {
        kids.truncate(start);
        kids.extend(placed);
    }
}

/// Places the boxes whose containing block is the viewport, anchored
/// anywhere under the root fragment `root`, and any other box still
/// waiting, and returns the root's link: its fragment pushed again if a
/// box was placed.
pub fn place_in_viewport(cx: &mut LayoutContext<'_>, root: Child) -> Child {
    if !cx.fragments.holds_anchor(root.fragment) {
        return root;
    }
    let style = cx
        .fragments
        .get(root.fragment)
        .map_or(StyleId(0), |f| f.style);
    let mut search = Search {
        own: None,
        block: ContainingBlock {
            corner: Point {
                x: clamp_px(-root.offset.x),
                y: clamp_px(-root.offset.y),
            },
            size: cx.viewport,
            rtl: cx.styles.get(style).inherited.direction == Direction::Rtl,
        },
        seen: HashMap::new(),
    };
    let kids = cx.fragments.kids(root.fragment).to_vec();
    match relink(cx, &mut search, &kids, Point::default()) {
        Some(kids) => Child {
            offset: root.offset,
            fragment: repush(cx, root.fragment, &kids),
        },
        None => root,
    }
}

/// `kids` (offsets from a box whose border box is at `base` in the
/// searching block's coordinates) with the anchors `search` places replaced
/// by their boxes and the fragments holding them pushed again; `None` if
/// nothing changed.
fn relink(
    cx: &mut LayoutContext<'_>,
    search: &mut Search,
    kids: &[Child],
    base: Point,
) -> Option<Vec<Child>> {
    let mut relinked: Option<Vec<Child>> = None;
    for (index, kid) in kids.iter().enumerate() {
        let at = Point {
            x: clamp_px(base.x + kid.offset.x),
            y: clamp_px(base.y + kid.offset.y),
        };
        let replaced = if cx.fragments.is_anchor(kid.fragment) {
            place(cx, search, kid.fragment, at).map(|placed| {
                // The viewport's search is the last: the `fixed` boxes in
                // a box it places are its to place too.
                let inner = if search.own.is_none() && cx.fragments.holds_anchor(placed.fragment) {
                    let kids = cx.fragments.kids(placed.fragment).to_vec();
                    relink(cx, search, &kids, placed.offset)
                } else {
                    None
                };
                Child {
                    offset: Point {
                        x: clamp_px(placed.offset.x - base.x),
                        y: clamp_px(placed.offset.y - base.y),
                    },
                    fragment: inner
                        .map_or(placed.fragment, |kids| repush(cx, placed.fragment, &kids)),
                }
            })
        } else {
            note_containing_block(cx, search, kid.fragment, at);
            let wanted = match search.own {
                Some(_) => cx.fragments.holds_absolute(kid.fragment),
                None => cx.fragments.holds_anchor(kid.fragment),
            };
            if wanted {
                let inner = cx.fragments.kids(kid.fragment).to_vec();
                relink(cx, search, &inner, at).map(|inner| Child {
                    offset: kid.offset,
                    fragment: repush(cx, kid.fragment, &inner),
                })
            } else {
                None
            }
        };
        match (replaced, &mut relinked) {
            (Some(child), Some(list)) => list.push(child),
            (Some(child), None) => {
                let mut list = kids.get(..index).unwrap_or(&[]).to_vec();
                list.push(child);
                relinked = Some(list);
            }
            (None, Some(list)) => list.push(*kid),
            (None, None) => {}
        }
    }
    relinked
}

/// Lays out the box anchored by `anchor` at `at` if `search` places it,
/// and returns its link in the searching block's coordinates.
fn place(
    cx: &mut LayoutContext<'_>,
    search: &Search,
    anchor: FragmentId,
    at: Point,
) -> Option<Child> {
    let id = match cx.fragments.get(anchor)?.kind {
        FragmentKind::Box { layout_box, .. } => layout_box,
        _ => return None,
    };
    let owner = owner(cx, id);
    let block = if owner == search.own {
        search.block
    } else if let Some(seen) = owner.and_then(|owner| search.seen.get(&owner)) {
        *seen
    } else if search.own.is_none() {
        search.block
    } else {
        return None;
    };
    positioned::place(cx, id, &block, at)
}

/// Remembers `fragment`, at `at`, if it is a containing block's.
fn note_containing_block(
    cx: &LayoutContext<'_>,
    search: &mut Search,
    fragment: FragmentId,
    at: Point,
) {
    let Some(laid) = cx.fragments.get(fragment) else {
        return;
    };
    let FragmentKind::Box { layout_box, edges } = laid.kind else {
        return;
    };
    if !is_containing_block(cx, layout_box) {
        return;
    }
    let block = padding_box(
        clamp_px(at.x + edges.border.left),
        clamp_px(at.y + edges.border.top),
        edges.border,
        laid.size,
        cx,
        laid.style,
    );
    search.seen.insert(layout_box, block);
}

/// The padding box of a box sized `size` with `border`, its corner at `x`,
/// `y`.
fn padding_box(
    x: f32,
    y: f32,
    border: Edges<f32>,
    size: Size,
    cx: &LayoutContext<'_>,
    style: StyleId,
) -> ContainingBlock {
    ContainingBlock {
        corner: Point { x, y },
        size: Size {
            width: clamp_px(size.width - border.left - border.right).max(0.0),
            height: clamp_px(size.height - border.top - border.bottom).max(0.0),
        },
        rtl: cx.styles.get(style).inherited.direction == Direction::Rtl,
    }
}

/// `fragment` pushed again with `kids`.
pub(in crate::layout) fn repush(
    cx: &mut LayoutContext<'_>,
    fragment: FragmentId,
    kids: &[Child],
) -> FragmentId {
    let Some(laid) = cx.fragments.get(fragment) else {
        return fragment;
    };
    let (kind, node, style, size) = (laid.kind.clone(), laid.node, laid.style, laid.size);
    cx.fragments.push(kind, node, style, size, kids)
}
