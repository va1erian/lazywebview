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
//! [`place_in_viewport`]), lays their boxes out against its padding box,
//! and links them as its own children.
//!
//! The search only enters subtrees that hold an anchor and stops at a
//! nested containing block, which has claimed its own; the viewport's
//! looks through those for `fixed` boxes only. Each fragment is visited by
//! its nearest containing block and at most once more by the viewport's.
//!
//! A positioned box of another kind (a table, an inline) cannot place
//! anything: the search passes through it to the next containing block up.

use super::positioned::{self, ContainingBlock};
use super::sizing::Frame;
use crate::geom::{Point, Size};
use crate::layout::context::LayoutContext;
use crate::layout::fragment::{Child, FragmentId, FragmentKind};
use crate::layout::tree::{BoxId, BoxKind};
use crate::limits::clamp_px;
use crate::style::{Direction, Position, StyleId};

/// Which anchors a search claims.
#[derive(Clone, Copy, PartialEq)]
enum Claim {
    /// A positioned box's: every `absolute` box below it.
    Absolute,
    /// The viewport's: `fixed` boxes anywhere, `absolute` ones outside
    /// every positioned box.
    Viewport,
}

/// An anchor a search claimed.
struct Found {
    /// The index of the searched box's child that holds it.
    slot: usize,
    /// Whether that child is the anchor itself.
    direct: bool,
    /// The static position, from the searched box's border box.
    at: Point,
    id: BoxId,
}

/// Whether the box `id`, laid out by this module's callers, places the
/// `absolute` boxes in it: a positioned block container.
pub(super) fn is_containing_block(cx: &LayoutContext<'_>, id: BoxId) -> bool {
    cx.boxes.get(id).is_some_and(|b| {
        matches!(
            b.kind,
            BoxKind::Block | BoxKind::TableCell | BoxKind::TableCaption
        ) && cx.styles.get(b.style).position != Position::Static
    })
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
    let holds = |kid: &Child| cx.fragments.holds_anchor(kid.fragment);
    if !kids.get(start..).unwrap_or(&[]).iter().any(holds) || !is_containing_block(cx, id) {
        return;
    }
    let style = cx.boxes.get(id).map_or(StyleId(0), |b| b.style);
    let block = ContainingBlock {
        corner: Point {
            x: frame.border.left,
            y: frame.border.top,
        },
        size: Size {
            width: clamp_px(size.width - frame.border.left - frame.border.right).max(0.0),
            height: clamp_px(size.height - frame.border.top - frame.border.bottom).max(0.0),
        },
        rtl: cx.styles.get(style).inherited.direction == Direction::Rtl,
    };
    let found = search(cx, kids.get(start..).unwrap_or(&[]), Claim::Absolute, false);
    splice(cx, &block, found, kids, start);
}

/// Places the boxes whose containing block is the viewport, anchored
/// anywhere under the root fragment `root`, and returns the root's link,
/// its fragment pushed again with them as children if there are any.
pub fn place_in_viewport(cx: &mut LayoutContext<'_>, root: Child) -> Child {
    if !cx.fragments.holds_anchor(root.fragment) {
        return root;
    }
    let Some(fragment) = cx.fragments.get(root.fragment) else {
        return root;
    };
    let (kind, node, style, size) = (
        fragment.kind.clone(),
        fragment.node,
        fragment.style,
        fragment.size,
    );
    let mut kids = cx.fragments.kids(root.fragment).to_vec();
    let inside =
        matches!(kind, FragmentKind::Box { layout_box, .. } if is_containing_block(cx, layout_box));
    let found = search(cx, &kids, Claim::Viewport, inside);
    if found.is_empty() {
        return root;
    }
    let rtl = cx.styles.get(style).inherited.direction == Direction::Rtl;
    let block = ContainingBlock {
        corner: Point {
            x: clamp_px(-root.offset.x),
            y: clamp_px(-root.offset.y),
        },
        size: cx.viewport,
        rtl,
    };
    splice(cx, &block, found, &mut kids, 0);
    Child {
        offset: root.offset,
        fragment: cx.fragments.push(kind, node, style, size, &kids),
    }
}

/// What a search does with one fragment.
enum Step {
    /// An anchor it claims.
    Take(BoxId),
    /// Look inside; whether that is inside a containing block.
    Enter(FragmentId, bool),
    Skip,
}

/// The anchors under `kids` that `claim` takes, in tree order. `inside`:
/// the searched box is itself a containing block, so the viewport's search
/// takes only `fixed` boxes in it.
fn search(cx: &LayoutContext<'_>, kids: &[Child], claim: Claim, inside: bool) -> Vec<Found> {
    let mut found = Vec::new();
    // Open fragments: id, border-box corner, next child, inside a
    // containing block.
    let mut open: Vec<(FragmentId, Point, usize, bool)> = Vec::new();
    for (slot, kid) in kids.iter().enumerate() {
        let mut step = visit(cx, kid.fragment, claim, inside);
        let (mut at, mut direct) = (kid.offset, true);
        loop {
            match step {
                Step::Take(id) => found.push(Found {
                    slot,
                    direct,
                    at,
                    id,
                }),
                Step::Enter(fragment, inside) => open.push((fragment, at, 0, inside)),
                Step::Skip => {}
            }
            let Some((id, corner, next, inside)) = open.last_mut() else {
                break;
            };
            match cx.fragments.kids(*id).get(*next) {
                None => {
                    open.pop();
                    step = Step::Skip;
                }
                Some(child) => {
                    *next += 1;
                    at = Point {
                        x: clamp_px(corner.x + child.offset.x),
                        y: clamp_px(corner.y + child.offset.y),
                    };
                    direct = false;
                    step = visit(cx, child.fragment, claim, *inside);
                }
            }
        }
    }
    found
}

/// What a search claiming `claim` does with `fragment`, `inside` a
/// containing block or not. A nested containing block has claimed the
/// `absolute` boxes in it, so only the viewport's search enters it.
fn visit(cx: &LayoutContext<'_>, fragment: FragmentId, claim: Claim, inside: bool) -> Step {
    let fragments = &cx.fragments;
    if fragments.is_anchor(fragment) {
        return takes(cx, fragment, claim, inside).map_or(Step::Skip, Step::Take);
    }
    if !fragments.holds_anchor(fragment) {
        return Step::Skip;
    }
    let nested = matches!(
        fragments.get(fragment).map(|f| &f.kind),
        Some(FragmentKind::Box { layout_box, .. }) if is_containing_block(cx, *layout_box)
    );
    match claim {
        Claim::Absolute if nested => Step::Skip,
        _ => Step::Enter(fragment, inside || nested),
    }
}

/// The out-of-flow box anchored by `anchor`, if `claim` takes it.
fn takes(cx: &LayoutContext<'_>, anchor: FragmentId, claim: Claim, inside: bool) -> Option<BoxId> {
    let fragment = cx.fragments.get(anchor)?;
    let FragmentKind::Box { layout_box, .. } = fragment.kind else {
        return None;
    };
    let fixed = cx.styles.get(fragment.style).position == Position::Fixed;
    let taken = match claim {
        Claim::Absolute => !fixed,
        Claim::Viewport => fixed || !inside,
    };
    taken.then_some(layout_box)
}

/// Lays out the boxes `found` under `kids[start..]` in `block` and links
/// each where its anchor was if that was one of `kids`, else right after
/// the child holding it, so that tree order (which paint and the reading
/// order follow) stays close to document order.
fn splice(
    cx: &mut LayoutContext<'_>,
    block: &ContainingBlock,
    found: Vec<Found>,
    kids: &mut Vec<Child>,
    start: usize,
) {
    if found.is_empty() {
        return;
    }
    let tail = kids.split_off(start.min(kids.len()));
    let mut found = found.into_iter().peekable();
    for (slot, kid) in tail.into_iter().enumerate() {
        let mut kept = false;
        while let Some(next) = found.next_if(|f| f.slot == slot) {
            if !next.direct && !kept {
                kids.push(kid);
                kept = true;
            }
            if let Some(placed) = positioned::place(cx, next.id, block, next.at) {
                kids.push(placed);
            }
            // The anchor itself is spent.
            kept |= next.direct;
        }
        if !kept {
            kids.push(kid);
        }
    }
}
