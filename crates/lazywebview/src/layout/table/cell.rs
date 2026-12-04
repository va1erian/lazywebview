//! One cell as its table sees it: what it asks of its columns, and laying
//! it out once at its final width.
//!
//! The two hooks [`intrinsic_widths`] and [`lay_out`] are the only places
//! the table reaches the content of its cells and captions, through the
//! layout context as the contract demands. Under `cfg(test)` they first consult the stand-in
//! content of `stand_in.rs`, so the table can be tested before block
//! layout exists.
//!
//! When borders collapse, a cell's border in the table's geometry (half of
//! each collapsed border, the `used` edges here) differs from the one its
//! style gives block layout. The cell is laid out with its style's borders
//! at a width that leaves its content box the size it should be, and its
//! fragment is re-pushed with the content moved by the difference.

use super::columns::CellConstraint;
use crate::dom::QuirksMode;
use crate::dom::known;
use crate::geom::{Edges, Point};
use crate::layout::context::{IntrinsicWidths, Laid, LayoutContext, Sizing, Space};
use crate::layout::fragment::FragmentKind;
use crate::layout::tree::BoxId;
use crate::style::computed::{LengthAuto, LengthPercentage, MaxSize, VerticalAlign};
use crate::style::{BoxSizing, ComputedStyle};

/// A cell's or caption's intrinsic widths: the one place the table asks
/// for them.
pub fn intrinsic_widths(cx: &mut LayoutContext<'_>, cell: BoxId) -> IntrinsicWidths {
    #[cfg(test)]
    if let Some(widths) = super::stand_in::intrinsic_widths(cx, cell) {
        return widths;
    }
    cx.intrinsic_widths(cell)
}

/// Lays a cell or caption out: the one place the table does.
pub fn lay_out(cx: &mut LayoutContext<'_>, cell: BoxId, space: Space) -> Laid {
    #[cfg(test)]
    if let Some(laid) = super::stand_in::layout(cx, cell, space) {
        return laid;
    }
    cx.layout(cell, space)
}

fn style_of<'a>(cx: &LayoutContext<'a>, cell: BoxId) -> &'a ComputedStyle {
    let styles = cx.styles;
    let style = cx.boxes.get(cell).map(|b| b.style);
    style.map_or(&ComputedStyle::INITIAL, |id| styles.get(id))
}

/// Horizontal padding and `used` borders: what a content-box `width` adds.
/// Percentage paddings count as 0, as in intrinsic sizing.
fn horizontal_extras(style: &ComputedStyle, used: Edges<f32>) -> f32 {
    style.padding.left.resolve(0.0).max(0.0)
        + style.padding.right.resolve(0.0).max(0.0)
        + used.left
        + used.right
}

/// An absolute `width`-like length as a border-box width.
fn border_box(px: f32, style: &ComputedStyle, extras: f32) -> f32 {
    match style.box_sizing {
        BoxSizing::BorderBox => px.max(extras),
        BoxSizing::ContentBox => px.max(0.0) + extras,
    }
}

/// What `cell` asks of its columns (LayoutNG's
/// `CreateCellInlineConstraint`): its min-content, its fixed `width` or
/// max-content, its percentage. A fixed `width` is a maximum, not a
/// minimum: the content still wins (`table-min-content-wins`).
pub fn constraint(cx: &mut LayoutContext<'_>, cell: BoxId, used: Edges<f32>) -> CellConstraint {
    let style = style_of(cx, cell);
    let widths = intrinsic_widths(cx, cell);
    let own = style.border_width.left + style.border_width.right;
    let content_min = (widths.min - own + used.left + used.right).max(0.0);
    let content_max = (widths.max - own + used.left + used.right).max(content_min);
    let extras = horizontal_extras(style, used);
    let absolute = |length: LengthAuto| match length {
        LengthAuto::Length(l) if l.is_absolute() => Some(border_box(l.px, style, extras)),
        _ => None,
    };
    let width = absolute(style.width);
    let min_width = absolute(style.min_width);
    let max_width = match style.max_width {
        MaxSize::Length(l) if l.is_absolute() => Some(border_box(l.px, style, extras)),
        _ => None,
    };
    let percent = match style.width {
        LengthAuto::Length(l) if !l.is_absolute() => Some(l.percent.max(0.0)),
        _ => None,
    };
    let mut min = content_min.max(min_width.unwrap_or(0.0));
    if let Some(width) = width
        && nowrap_quirk(cx, cell)
    {
        min = min.max(width);
    }
    let mut max = width.unwrap_or(content_max);
    if let Some(cap) = max_width {
        // Chrome clamps both contributions by `max-width` (the content
        // overflows the cell), then `min-width` wins over it
        // (`table-cell-max-width`).
        min = min.min(cap).max(min_width.unwrap_or(0.0));
        max = max.min(cap);
    }
    max = max.max(min).max(min_width.unwrap_or(0.0));
    CellConstraint {
        min,
        max,
        percent,
        // Probed: `max-width` alone caps the max-content but leaves the
        // column auto.
        constrained: width.is_some(),
    }
}

/// The quirks-mode rule that a `nowrap` cell's fixed width is also its
/// minimum (the quirks spec, "the table cell nowrap minimum width
/// calculation quirk").
fn nowrap_quirk(cx: &LayoutContext<'_>, cell: BoxId) -> bool {
    cx.document.quirks_mode == QuirksMode::Quirks
        && cx
            .boxes
            .get(cell)
            .and_then(|b| b.node)
            .and_then(|node| cx.document.attribute(node, known::NOWRAP))
            .is_some()
}

/// A first-row cell's width in fixed layout, as a border-box length plus a
/// percentage. A content-box percentage there is of the assignable width
/// with the padding and border added on top (probed: `width:20%` with 4 px
/// of padding and border in 398 px is 83.6 px); a border-box one already
/// holds them (probed: 79.6 px with 22 px of padding and border).
pub fn fixed_width(
    cx: &LayoutContext<'_>,
    cell: BoxId,
    used: Edges<f32>,
) -> Option<LengthPercentage> {
    let style = style_of(cx, cell);
    let LengthAuto::Length(width) = style.width else {
        return None;
    };
    let extras = horizontal_extras(style, used);
    let px = match style.box_sizing {
        BoxSizing::BorderBox if width.percent != 0.0 => width.px,
        _ => border_box(width.px, style, extras),
    };
    Some(LengthPercentage {
        px,
        percent: width.percent,
    })
}

/// How a cell's content sits in a row taller than it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Align {
    Top,
    Middle,
    Bottom,
    /// `baseline` and every value that is not one of the others (CSS 2.1
    /// §17.5.3).
    Baseline,
}

/// A cell laid out at its column width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LaidCell {
    pub laid: Laid,
    /// The border-box height its content needs, in the table's geometry.
    pub content_height: f32,
    /// What it asks of its rows: its content, or its `height` if more.
    pub min_height: f32,
    /// First baseline from its border-box top, before alignment; for a
    /// cell without lines, the bottom of its content box (CSS Tables 3).
    pub baseline: f32,
    /// From block layout's geometry to the table's (collapsed borders).
    pub shift: Point,
    pub align: Align,
    /// Its `used` borders, and its bottom padding.
    pub border: Edges<f32>,
    pub padding_bottom: f32,
}

/// The space a cell is laid out in: exactly `width` wide in the table's
/// geometry, and, for the second pass, exactly `height` high.
fn cell_space(
    style: &ComputedStyle,
    used: Edges<f32>,
    width: f32,
    height: Option<f32>,
    base: f32,
) -> Space {
    let own = style.border_width;
    let exact = (width - used.left - used.right + own.left + own.right).max(0.0);
    Space {
        containing_width: base,
        available_width: exact,
        containing_height: height
            .map(|h| (h - used.top - used.bottom + own.top + own.bottom).max(0.0)),
        sizing: Sizing::Exact(exact),
    }
}

/// Lays `cell` out `width` wide. `base` is what its percentages resolve
/// against (the table's content width); `height`, for the second pass of
/// a cell with percentage heights inside, is its final height.
pub fn lay_out_cell(
    cx: &mut LayoutContext<'_>,
    cell: BoxId,
    used: Edges<f32>,
    width: f32,
    height: Option<f32>,
    base: f32,
) -> LaidCell {
    let style = style_of(cx, cell);
    let laid = lay_out(cx, cell, cell_space(style, used, width, height, base));
    let own = style.border_width;
    let shift = Point {
        x: used.left - own.left,
        y: used.top - own.top,
    };
    let padding_top = style.padding.top.resolve(base).max(0.0);
    let padding_bottom = style.padding.bottom.resolve(base).max(0.0);
    // Block layout makes a cell at least as tall as its own `height` and,
    // in the second pass, as its row; what `vertical-align` moves is only
    // what the content needs, read off the fragment then.
    let own_height = height.is_some() || style.height != LengthAuto::Auto;
    let laid_height = if own_height {
        content_bottom(cx, &laid, own.top + padding_top) + padding_bottom + own.bottom
    } else {
        laid.size.height
    };
    let content_height = (laid_height - own.top - own.bottom + used.top + used.bottom).max(0.0);
    let vertical_extras = padding_top + padding_bottom + used.top + used.bottom;
    let specified = match style.height {
        LengthAuto::Length(l) if l.is_absolute() => match style.box_sizing {
            BoxSizing::BorderBox => l.px.max(vertical_extras),
            BoxSizing::ContentBox => l.px.max(0.0) + vertical_extras,
        },
        _ => 0.0,
    };
    let baseline = laid
        .baselines
        .map_or(content_height - used.bottom - padding_bottom, |b| {
            b.first + shift.y
        });
    LaidCell {
        laid,
        content_height,
        min_height: content_height.max(specified),
        baseline,
        shift,
        align: match style.vertical_align {
            VerticalAlign::Top => Align::Top,
            VerticalAlign::Middle => Align::Middle,
            VerticalAlign::Bottom => Align::Bottom,
            _ => Align::Baseline,
        },
        border: used,
        padding_bottom,
    }
}

/// The bottom of the margin boxes of a laid-out cell's children, from its
/// border-box top; `top` (its border and padding) when it has none. A
/// margin that collapsed through a child into its parent's is not on any
/// fragment, so it is missed: block layout knows the exact content height
/// but `Laid` does not carry it.
fn content_bottom(cx: &LayoutContext<'_>, laid: &Laid, top: f32) -> f32 {
    cx.fragments
        .kids(laid.fragment)
        .iter()
        .filter_map(|child| {
            let fragment = cx.fragments.get(child.fragment)?;
            let margin = match fragment.kind {
                FragmentKind::Box { edges, .. } => edges.margin.bottom,
                _ => 0.0,
            };
            Some(child.offset.y + fragment.size.height + margin)
        })
        .fold(top, f32::max)
}

/// Whether the cell is fixed-height for its rows: a `height` of its own.
pub fn has_fixed_height(cx: &LayoutContext<'_>, cell: BoxId) -> bool {
    matches!(style_of(cx, cell).height, LengthAuto::Length(l) if l.is_absolute())
}
