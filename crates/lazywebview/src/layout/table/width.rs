//! The table box's width and margins in a [`Space`] (CSS 2.1 §10.3,
//! §17.5.2): block layout's sizing (`block/sizing.rs`) with the two rules
//! that make a table different. Its `width: auto` is shrink-to-fit even
//! where a block would stretch, and it is never narrower than its
//! min-content, whatever its `width` or `max-width` say
//! (`table-min-content-wins`).

use crate::geom::Edges;
use crate::layout::block::sizing;
use crate::layout::context::{IntrinsicWidths, LayoutContext, Sizing, Space};
use crate::layout::tree::BoxId;
use crate::style::ComputedStyle;
use crate::style::computed::LengthAuto;

/// The used border-box width and margins.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Horizontal {
    pub width: f32,
    pub margin: Edges<f32>,
}

/// Table `id`'s used width and margins in `space`, `intrinsic` being its
/// min- and max-content widths and `extras` its horizontal borders and
/// paddings (half borders and none when collapsing, which is why this does
/// not use the block's whole frame). `Exact` is the parent's decision and
/// is kept as it is (context.rs).
pub fn resolve(
    cx: &mut LayoutContext<'_>,
    id: BoxId,
    space: Space,
    intrinsic: IntrinsicWidths,
    extras: f32,
) -> Horizontal {
    let styles = cx.styles;
    let style = cx
        .boxes
        .get(id)
        .map_or(&ComputedStyle::INITIAL, |b| styles.get(b.style));
    let base = space.containing_width;
    let margin = |length| sizing::length_or_zero(length, base);
    let width = match (space.sizing, style.width) {
        (Sizing::Exact(width), _) => width,
        (_, LengthAuto::Length(width)) => {
            let width = sizing::border_box(width.resolve(base), style, extras);
            sizing::clamp_width(style, base, extras, width).max(intrinsic.min)
        }
        (_, LengthAuto::Auto) => {
            let room =
                space.available_width - margin(style.margin.left) - margin(style.margin.right);
            let fit = room.max(intrinsic.min).min(intrinsic.max);
            sizing::clamp_width(style, base, extras, fit).max(intrinsic.min)
        }
    };
    let (left, mut right) = sizing::inline_margins(cx, id, space, width);
    // Probed: an over-wide table with `margin-left: 10px; margin-right:
    // auto` reports the over-constrained right margin (-126 px), where
    // block sizing keeps an auto margin at 0.
    let over_constrained = !matches!(space.sizing, Sizing::Exact(_))
        && style.margin.right == LengthAuto::Auto
        && style.margin.left != LengthAuto::Auto;
    if over_constrained {
        right = space.available_width - width - left;
    }
    Horizontal {
        width,
        margin: Edges {
            top: margin(style.margin.top),
            right,
            bottom: margin(style.margin.bottom),
            left,
        },
    }
}
