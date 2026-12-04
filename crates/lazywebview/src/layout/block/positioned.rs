//! Absolutely positioned and fixed boxes among blocks (CSS 2.1 §9.6,
//! §10.3.7, §10.6.4): out of flow, so they take no room and their margins
//! collapse with nothing.
//!
//! A box is placed by its `top`, `right`, `bottom` and `left` against its
//! containing block's padding box: the nearest positioned ancestor's for
//! `absolute`, else the initial containing block (the viewport); the
//! viewport for `fixed` (a snapshot has no scroll). An axis whose two
//! insets are `auto` keeps the box at its static position
//! (`block-absolute-static-position`): where it would have started in flow,
//! with the margins pending above it resolved.
//!
//! What this file cannot reach, because a box only sees its parent
//! container here (`flow.rs` passes nothing else): a positioned ancestor
//! that is not that container. Its padding box is taken to be the
//! container's, which is right when the boxes between them are as wide and
//! start together (a wrapper `div`), and the box's offset inside a
//! formatting context that is not the root's is measured from that
//! context's origin. Nor can the height of an `auto`-high containing block
//! be known while it is being laid out: `bottom` and a percentage height
//! use what is laid out so far. A box with both `top` and `bottom` and an
//! `auto` height keeps its content height instead of stretching: layout has
//! no way to ask a box for a height.

use super::collapse::Cursor;
use super::flow::Container;
use super::sizing;
use crate::geom::{Point, Size};
use crate::layout::context::{LayoutContext, Sizing, Space};
use crate::layout::fragment::{Child, FragmentId, FragmentKind};
use crate::layout::tree::{BoxId, BoxKind};
use crate::limits::clamp_px;
use crate::style::computed::LengthAuto;
use crate::style::{ComputedStyle, Direction, Position};

/// Whether a box with `style` is out of flow.
pub(super) fn is_out_of_flow(style: &ComputedStyle) -> bool {
    matches!(style.position, Position::Absolute | Position::Fixed)
}

/// A containing block's padding box, with its corner in the coordinates of
/// the border box of the container the out-of-flow box is a child of.
struct ContainingBlock {
    corner: Point,
    size: Size,
    /// Its height does not depend on content still to be laid out, so
    /// percentage heights inside can resolve against it.
    definite_height: bool,
}

/// One axis of an out-of-flow box, from the containing block's padding-box
/// start (§10.3.7 for the horizontal, §10.6.4 for the vertical axis).
struct Axis {
    start: Option<f32>,
    end: Option<f32>,
    /// The box's border-box size once laid out.
    size: f32,
    margin_start: f32,
    margin_end: f32,
    margin_start_auto: bool,
    margin_end_auto: bool,
    /// Where the box would start in flow.
    static_start: f32,
    /// With both insets set and nothing auto, the end inset wins (a
    /// right-to-left containing block's horizontal axis).
    end_wins: bool,
    /// Equal `auto` margins never go negative on the horizontal axis
    /// (§10.3.7); on the vertical one they may (§10.6.4).
    keep_in_start: bool,
}

impl Axis {
    /// The border-box start, from the containing block's start, of a box
    /// in a containing block `extent` long.
    fn offset(&self, extent: f32) -> f32 {
        let Axis {
            start,
            end,
            size,
            margin_start,
            margin_end,
            ..
        } = *self;
        let from_end = |end: f32| extent - end - margin_end - size;
        let offset = match (start, end) {
            (None, None) => self.static_start + margin_start,
            (Some(start), None) => start + margin_start,
            (None, Some(end)) => from_end(end),
            (Some(start), Some(end)) => {
                let free = extent - start - end - size - margin_start - margin_end;
                match (self.margin_start_auto, self.margin_end_auto) {
                    (true, true) if self.keep_in_start => start + (free / 2.0).max(0.0),
                    (true, true) => start + free / 2.0,
                    (true, false) => start + margin_start + free,
                    (false, true) => start + margin_start,
                    (false, false) if self.end_wins => from_end(end),
                    (false, false) => start + margin_start,
                }
            }
        };
        clamp_px(offset)
    }

    /// The margins an `auto` margin resolved to between two insets, from
    /// the border-box start `offset`; `None` when no `auto` margin was used.
    fn used_margins(&self, extent: f32, offset: f32) -> Option<(f32, f32)> {
        let (start, end) = self.start.zip(self.end)?;
        (self.margin_start_auto || self.margin_end_auto).then(|| {
            (
                clamp_px(offset - start),
                clamp_px(extent - end - self.size - offset),
            )
        })
    }
}

/// Lays out the out-of-flow child `id` and links it where its insets put
/// it, leaving `cursor` as it was.
pub(super) fn place(
    cx: &mut LayoutContext<'_>,
    id: BoxId,
    container: &Container,
    cursor: &Cursor,
    kids: &mut Vec<Child>,
) {
    let styles = cx.styles;
    let Some(style) = cx.boxes.get(id).map(|b| styles.get(b.style)) else {
        return;
    };
    let block = containing_block(cx, style, container, cursor);
    let origin = container.frame.content_origin();
    // While the container's top is open its content box starts wherever
    // the margins collapsing into it put it, and so does the box.
    let static_top = if cursor.is_open() {
        0.0
    } else {
        clamp_px(cursor.content_bottom() + cursor.pending().resolve())
    };
    let static_start = Point {
        x: clamp_px(origin.x - block.corner.x),
        y: clamp_px(origin.y + static_top - block.corner.y),
    };
    let width = block.size.width;
    let inset = |length: LengthAuto, base: f32| match length {
        LengthAuto::Auto => None,
        LengthAuto::Length(length) => Some(length.resolve(base)),
    };
    let (left, right) = (
        inset(style.inset.left, width),
        inset(style.inset.right, width),
    );
    let (top, bottom) = (
        inset(style.inset.top, block.size.height),
        inset(style.inset.bottom, block.size.height),
    );
    let available = match (left, right) {
        (Some(left), Some(right)) => width - left - right,
        (Some(left), None) => width - left,
        (None, Some(right)) => width - right,
        (None, None) => width - static_start.x,
    };
    let laid = cx.layout(
        id,
        Space {
            containing_width: width,
            available_width: clamp_px(available).max(0.0),
            containing_height: block.definite_height.then_some(block.size.height),
            sizing: if left.is_some() && right.is_some() {
                Sizing::Stretch
            } else {
                Sizing::FitContent
            },
        },
    );
    let is_auto = |length: LengthAuto| matches!(length, LengthAuto::Auto);
    let horizontal = Axis {
        start: left,
        end: right,
        size: laid.size.width,
        margin_start: laid.margin.left,
        margin_end: laid.margin.right,
        margin_start_auto: is_auto(style.margin.left),
        margin_end_auto: is_auto(style.margin.right),
        static_start: static_start.x,
        end_wins: container_direction(cx, container) == Direction::Rtl,
        keep_in_start: true,
    };
    let vertical = Axis {
        start: top,
        end: bottom,
        size: laid.size.height,
        margin_start: laid.margin.top,
        margin_end: laid.margin.bottom,
        margin_start_auto: is_auto(style.margin.top),
        margin_end_auto: is_auto(style.margin.bottom),
        static_start: static_start.y,
        end_wins: false,
        keep_in_start: false,
    };
    let x = horizontal.offset(width);
    let y = vertical.offset(block.size.height);
    let fragment = with_used_margins(
        cx,
        laid.fragment,
        horizontal.used_margins(width, x),
        // With `height: auto` Chrome stretches the box and its auto margins
        // are 0 (§10.6.4 rule 5), which is what the fragment says.
        vertical
            .used_margins(block.size.height, y)
            .filter(|_| style.height != LengthAuto::Auto),
    );
    kids.push(Child {
        offset: Point {
            x: clamp_px(block.corner.x + x),
            y: clamp_px(block.corner.y + y),
        },
        fragment,
    });
}

/// `fragment`, pushed again with the margins its `auto` margins resolved
/// to, which the dump reports as Chrome does (`block-absolute-auto-margins`);
/// `fragment` itself when there are none. Its layout is cached with the
/// margins sizing gave it, which knows nothing of the insets.
fn with_used_margins(
    cx: &mut LayoutContext<'_>,
    fragment: FragmentId,
    horizontal: Option<(f32, f32)>,
    vertical: Option<(f32, f32)>,
) -> FragmentId {
    if horizontal.is_none() && vertical.is_none() {
        return fragment;
    }
    let Some(laid) = cx.fragments.get(fragment) else {
        return fragment;
    };
    let FragmentKind::Box {
        layout_box,
        mut edges,
    } = laid.kind
    else {
        return fragment;
    };
    if let Some((left, right)) = horizontal {
        (edges.margin.left, edges.margin.right) = (left, right);
    }
    if let Some((top, bottom)) = vertical {
        (edges.margin.top, edges.margin.bottom) = (top, bottom);
    }
    let (node, style, size) = (laid.node, laid.style, laid.size);
    let kids = cx.fragments.kids(fragment).to_vec();
    let kind = FragmentKind::Box { layout_box, edges };
    cx.fragments.push(kind, node, style, size, &kids)
}

fn container_direction(cx: &LayoutContext<'_>, container: &Container) -> Direction {
    cx.boxes.get(container.id).map_or(Direction::Ltr, |b| {
        cx.styles.get(b.style).inherited.direction
    })
}

/// The containing block of an out-of-flow box styled `style` among
/// `container`'s children.
fn containing_block(
    cx: &LayoutContext<'_>,
    style: &ComputedStyle,
    container: &Container,
    cursor: &Cursor,
) -> ContainingBlock {
    if style.position == Position::Absolute && has_positioned_ancestor(cx, container.id) {
        padding_box(cx, container, cursor)
    } else {
        initial(cx, container, cursor)
    }
}

/// Whether `id` or one of its ancestors is positioned.
fn has_positioned_ancestor(cx: &LayoutContext<'_>, id: BoxId) -> bool {
    let mut at = Some(id);
    while let Some(current) = at {
        let positioned = cx
            .boxes
            .get(current)
            .is_some_and(|b| cx.styles.get(b.style).position != Position::Static);
        if positioned {
            return true;
        }
        at = cx.boxes.parent(current);
    }
    false
}

/// The padding box of `container`. Its height is known if its `height` is
/// definite; else it is as high as its content so far.
fn padding_box(cx: &LayoutContext<'_>, container: &Container, cursor: &Cursor) -> ContainingBlock {
    let frame = &container.frame;
    let paddings = clamp_px(frame.padding.top + frame.padding.bottom);
    let has_height = cx
        .boxes
        .get(container.id)
        .is_some_and(|b| cx.styles.get(b.style).height != LengthAuto::Auto);
    let definite = container.containing_height.filter(|_| has_height);
    let content = definite.unwrap_or_else(|| cursor.content_bottom());
    ContainingBlock {
        corner: Point {
            x: frame.border.left,
            y: frame.border.top,
        },
        size: Size {
            width: clamp_px(frame.width - frame.border.left - frame.border.right).max(0.0),
            height: clamp_px(content + paddings).max(0.0),
        },
        definite_height: definite.is_some(),
    }
}

/// The viewport, which is the initial containing block and where `fixed`
/// boxes sit, seen from `container`.
fn initial(cx: &LayoutContext<'_>, container: &Container, cursor: &Cursor) -> ContainingBlock {
    let corner = container.corner(cursor.content_top());
    let context = formatting_context_origin(cx, container.id);
    ContainingBlock {
        corner: Point {
            x: clamp_px(-(context.x + corner.x)),
            y: clamp_px(-(context.y + corner.y)),
        },
        size: cx.viewport,
        definite_height: true,
    }
}

/// Where the content box of the formatting context `id` is in, on the page:
/// known for the root's, whose box starts at its margin; a nested one is
/// taken to be at the origin.
fn formatting_context_origin(cx: &LayoutContext<'_>, id: BoxId) -> Point {
    let mut root = id;
    while let Some(parent) = cx.boxes.parent(root) {
        let Some(layout_box) = cx.boxes.get(root) else {
            break;
        };
        let style = cx.styles.get(layout_box.style);
        if layout_box.kind != BoxKind::Block || super::establishes_formatting_context(style) {
            return Point::default();
        }
        root = parent;
    }
    let Some(style) = cx.boxes.get(root).map(|b| cx.styles.get(b.style)) else {
        return Point::default();
    };
    let base = cx.viewport.width;
    let (border, padding) = (sizing::border(style), sizing::padding(style, base));
    Point {
        x: clamp_px(sizing::length_or_zero(style.margin.left, base) + border.left + padding.left),
        y: clamp_px(sizing::length_or_zero(style.margin.top, base) + border.top + padding.top),
    }
}
