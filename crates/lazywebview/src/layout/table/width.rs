//! The table box's width and margins in a [`Space`] (CSS 2.1 §10.3,
//! §17.5.2). A private stand-in for the shared width resolution track C1
//! is writing in `block/sizing.rs`: replace it with that once it lands, and
//! keep the two table rules here (a table is never narrower than its
//! min-content, and is shrink-to-fit when its width is `auto`).

use crate::geom::Edges;
use crate::layout::context::{IntrinsicWidths, Sizing, Space};
use crate::style::computed::{LengthAuto, MaxSize};
use crate::style::{BoxSizing, ComputedStyle};

/// The used border-box width and margins.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Horizontal {
    pub width: f32,
    pub margin: Edges<f32>,
}

/// `style`'s used width: its `width` (border-box when `box-sizing` says
/// so, which Chrome's UA sheet does for tables) or shrink-to-fit, clamped
/// by `min-width`/`max-width`, and never less than `intrinsic.min`
/// (`table-min-content-wins`). `extras` is its horizontal borders and
/// paddings.
pub fn resolve(
    style: &ComputedStyle,
    space: &Space,
    intrinsic: IntrinsicWidths,
    extras: f32,
) -> Horizontal {
    let base = space.containing_width;
    let length = |value: LengthAuto| match value {
        LengthAuto::Length(l) => Some(l.resolve(base)),
        LengthAuto::Auto => None,
    };
    let border_box = |px: f32| match style.box_sizing {
        BoxSizing::BorderBox => px.max(extras),
        BoxSizing::ContentBox => px.max(0.0) + extras,
    };
    let left = length(style.margin.left);
    let right = length(style.margin.right);
    let fixed_margins = left.unwrap_or(0.0) + right.unwrap_or(0.0);
    let mut width = match (space.sizing, length(style.width)) {
        // The parent decided, its own width and limits aside (context.rs).
        (Sizing::Exact(width), _) => {
            return Horizontal {
                width,
                margin: Edges {
                    top: length(style.margin.top).unwrap_or(0.0),
                    right: right.unwrap_or(0.0),
                    bottom: length(style.margin.bottom).unwrap_or(0.0),
                    left: left.unwrap_or(0.0),
                },
            };
        }
        (_, Some(width)) => border_box(width),
        (_, None) => {
            let available = space.available_width - fixed_margins;
            intrinsic.max.min(available.max(intrinsic.min))
        }
    };
    if let MaxSize::Length(max) = style.max_width {
        width = width.min(border_box(max.resolve(base)));
    }
    if let Some(min) = length(style.min_width) {
        width = width.max(border_box(min));
    }
    width = width.max(intrinsic.min);
    let (left, right) = if space.sizing == Sizing::Stretch {
        auto_margins(left, right, space.available_width - width)
    } else {
        (left.unwrap_or(0.0), right.unwrap_or(0.0))
    };
    Horizontal {
        width,
        margin: Edges {
            top: length(style.margin.top).unwrap_or(0.0),
            right,
            bottom: length(style.margin.bottom).unwrap_or(0.0),
            left,
        },
    }
}

/// Auto margins in normal flow (§10.3.3): both auto centre the table
/// (`align=center`, `table-min-content-wins`), one auto takes what is
/// left. A table wider than its container gets no auto margin and, as
/// Chrome reports it, a negative right margin (the 480 px reference of
/// `table-min-content-wins`).
fn auto_margins(left: Option<f32>, right: Option<f32>, room: f32) -> (f32, f32) {
    let free = room - left.unwrap_or(0.0) - right.unwrap_or(0.0);
    match (left, right) {
        (Some(left), Some(right)) => (left, right),
        // Probed: with `margin-right: 10px` Chrome keeps the 10 px, not
        // the over-constrained value.
        (None, right) if free < 0.0 => (0.0, right.unwrap_or(free)),
        (None, None) => (free / 2.0, free / 2.0),
        (None, Some(right)) => (free, right),
        (Some(left), None) => (left, free),
    }
}
