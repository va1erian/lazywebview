//! Absolutely positioned and fixed boxes among blocks (CSS 2.1 §9.6,
//! §10.3.7, §10.6.4): out of flow, so they take no room and their margins
//! collapse with nothing.
//!
//! Met in flow, such a box only leaves an anchor at its static position
//! ([`anchor`]): where it would have started in flow, with the margins
//! pending above it resolved (`block-absolute-static-position`). Its
//! containing block places it once laid out, so at its final size
//! ([`containing`](super::containing)): [`place`] lays the box out against
//! that padding box by its `top`, `right`, `bottom` and `left`. An axis
//! whose two insets are `auto` keeps the static position.

use super::collapse::Cursor;
use super::flow::Container;
use super::sizing;
use crate::geom::{Point, Size};
use crate::layout::context::{LayoutContext, Sizing, Space};
use crate::layout::fragment::{Child, FragmentId, FragmentKind};
use crate::layout::tree::BoxId;
use crate::limits::clamp_px;
use crate::style::computed::LengthAuto;
use crate::style::{ComputedStyle, Position, StyleId};

/// Whether a box with `style` is out of flow.
pub(super) fn is_out_of_flow(style: &ComputedStyle) -> bool {
    matches!(style.position, Position::Absolute | Position::Fixed)
}

/// A containing block's padding box, with its corner in the coordinates of
/// the border box of the fragment that will link the boxes placed in it.
#[derive(Clone, Copy)]
pub(super) struct ContainingBlock {
    pub corner: Point,
    pub size: Size,
    /// A right-to-left containing block: with both horizontal insets set and
    /// no `auto` margin, `right` wins.
    pub rtl: bool,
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

/// Leaves the anchor of the out-of-flow child `id` in `kids`, at its
/// static position in `container`, leaving `cursor` as it was.
pub(super) fn anchor(
    cx: &mut LayoutContext<'_>,
    id: BoxId,
    style: StyleId,
    container: &Container,
    cursor: &Cursor,
    kids: &mut Vec<Child>,
) {
    let fixed = cx.styles.get(style).position == Position::Fixed;
    let origin = container.frame.content_origin();
    // While the container's top is open its content box starts wherever
    // the margins collapsing into it put it, and so does the box.
    let static_top = if cursor.is_open() {
        0.0
    } else {
        clamp_px(cursor.content_bottom() + cursor.pending().resolve())
    };
    kids.push(Child {
        offset: Point {
            x: origin.x,
            y: clamp_px(origin.y + static_top),
        },
        fragment: cx.fragments.push_anchor(id, style, fixed),
    });
}

/// Lays out the out-of-flow box `id` in `block`, its static position
/// `anchor` (in the coordinates of `block.corner`), and returns its link.
pub(super) fn place(
    cx: &mut LayoutContext<'_>,
    id: BoxId,
    block: &ContainingBlock,
    anchor: Point,
) -> Option<Child> {
    let styles = cx.styles;
    let style = cx.boxes.get(id).map(|b| styles.get(b.style))?;
    let static_start = Point {
        x: clamp_px(anchor.x - block.corner.x),
        y: clamp_px(anchor.y - block.corner.y),
    };
    let Size { width, height } = block.size;
    let inset = |length: LengthAuto, base: f32| match length {
        LengthAuto::Auto => None,
        LengthAuto::Length(length) => Some(length.resolve(base)),
    };
    let (left, right) = (
        inset(style.inset.left, width),
        inset(style.inset.right, width),
    );
    let (top, bottom) = (
        inset(style.inset.top, height),
        inset(style.inset.bottom, height),
    );
    let available = match (left, right) {
        (Some(left), Some(right)) => width - left - right,
        (Some(left), None) => width - left,
        (None, Some(right)) => width - right,
        (None, None) => width - static_start.x,
    };
    let space = Space {
        containing_width: width,
        available_width: clamp_px(available).max(0.0),
        containing_height: Some(height),
        sizing: if left.is_some() && right.is_some() {
            Sizing::Stretch
        } else {
            Sizing::FitContent
        },
    };
    let laid = match top.zip(bottom) {
        // Stretched between its insets, `auto` margins taken as 0.
        Some((top, bottom)) if style.height == LengthAuto::Auto => {
            let margins = sizing::length_or_zero(style.margin.top, width)
                + sizing::length_or_zero(style.margin.bottom, width);
            let stretched = clamp_px(height - top - bottom - margins);
            cx.layout_at_height(id, space, stretched)
        }
        _ => cx.layout(id, space),
    };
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
        end_wins: block.rtl,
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
    let y = vertical.offset(height);
    let fragment = with_used_margins(
        cx,
        laid.fragment,
        horizontal.used_margins(width, x),
        vertical.used_margins(height, y),
    );
    Some(Child {
        offset: Point {
            x: clamp_px(block.corner.x + x),
            y: clamp_px(block.corner.y + y),
        },
        fragment,
    })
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
