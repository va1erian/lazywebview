//! `Item::Border`: per-side widths, colours and styles, and rounded corners.

use lazywebview::{BorderStyle, Color, Edges, Radii, Rect};
use win32ui::d2d::{
    Cap, D2dCanvas, DashStyle, PathBuilder, PointF, Radius, RectF, RoundedRect, Stroke,
};

use super::geometry::{Scale, add_figure, finite, inset, rgba, rounded, stroke_rounded};

/// One side of a box.
#[derive(Clone, Copy)]
enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

const SIDES: [Side; 4] = [Side::Top, Side::Right, Side::Bottom, Side::Left];

/// What one side draws.
#[derive(Clone, Copy)]
struct Stroked {
    side: Side,
    width: f32,
    color: Color,
    style: BorderStyle,
}

fn pick<T: Copy>(edges: &Edges<T>, side: Side) -> T {
    match side {
        Side::Top => edges.top,
        Side::Right => edges.right,
        Side::Bottom => edges.bottom,
        Side::Left => edges.left,
    }
}

/// Draws a border just inside `rect`.
///
/// Rounded corners are honoured when all four sides share one width, colour
/// and style (the `border: 1px solid` of every button and card), and when
/// the sides are solid and one colour whatever their widths (`border-bottom:
/// 3px solid` on a rounded card). Sides that differ in colour, or are dashed
/// or dotted with different widths, are drawn square.
pub(super) fn draw(
    canvas: &mut D2dCanvas<'_>,
    scale: Scale,
    rect: Rect,
    radii: &Radii,
    widths: &Edges<f32>,
    colors: &Edges<Color>,
    styles: &Edges<BorderStyle>,
) {
    if !finite(rect) {
        return;
    }
    let sides: Vec<Stroked> = SIDES
        .iter()
        .map(|&side| Stroked {
            side,
            width: scale.width(pick(widths, side).min(rect.width.max(rect.height))),
            color: pick(colors, side),
            style: pick(styles, side),
        })
        .filter(|s| s.width > 0.0 && s.style != BorderStyle::None && s.color.a > 0)
        .collect();
    let Some(first) = sides.first().copied() else {
        return;
    };
    let outer = scale.rect(rect);
    let uniform = sides.len() == 4
        && sides
            .iter()
            .all(|s| s.width == first.width && s.color == first.color && s.style == first.style);
    if uniform && let Some(round) = rounded(outer, radii) {
        let stroke = stroke(first.style, first.width);
        stroke_rounded(
            canvas,
            inset(round, first.width / 2.0),
            rgba(first.color),
            stroke,
        );
        return;
    }
    let same_colour = sides.iter().all(|s| s.color == first.color);
    let solid = sides.iter().all(|s| s.style == BorderStyle::Solid);
    if solid
        && same_colour
        && let Some(round) = rounded(outer, radii)
    {
        fill_ring(canvas, round, around(&sides), rgba(first.color));
        return;
    }
    for stroked in &sides {
        if solid && same_colour {
            strip(canvas, outer, &sides, *stroked);
        } else {
            side(canvas, scale, outer, &sides, *stroked);
        }
    }
}

/// The band between `outer` and the same shape shrunk by `widths` (top,
/// right, bottom, left): each corner's radii lose the widths on its two
/// sides, as CSS has it.
fn fill_ring(
    canvas: &mut D2dCanvas<'_>,
    outer: RoundedRect,
    [top, right, bottom, left]: [f32; 4],
    color: win32ui::d2d::Rgba,
) {
    let Ok(mut path) = PathBuilder::new() else {
        return;
    };
    add_figure(&mut path, outer);
    let rect = outer.rect;
    let hole = RectF::new(
        rect.left + left,
        rect.top + top,
        rect.right - right,
        rect.bottom - bottom,
    );
    if hole.width() > 0.0 && hole.height() > 0.0 {
        let [tl, tr, br, bl] = outer.radii;
        let shrink =
            |r: Radius, x: f32, y: f32| Radius::new((r.x - x).max(0.0), (r.y - y).max(0.0));
        let radii = [
            shrink(tl, left, top),
            shrink(tr, right, top),
            shrink(br, right, bottom),
            shrink(bl, left, bottom),
        ];
        // Radii that no longer fit the hole shrink together, as for the outer
        // outline.
        let fit = |side: f32, a: f32, b: f32| if a + b > side { side / (a + b) } else { 1.0 };
        let factor = fit(hole.width(), radii[0].x, radii[1].x)
            .min(fit(hole.width(), radii[3].x, radii[2].x))
            .min(fit(hole.height(), radii[0].y, radii[3].y))
            .min(fit(hole.height(), radii[1].y, radii[2].y));
        let radii = radii.map(|r| Radius::new(r.x * factor, r.y * factor));
        add_figure(&mut path, RoundedRect::new(hole, radii));
    }
    if let Ok(path) = path.build() {
        canvas.fill_path(&path, color);
    }
}

fn stroke(style: BorderStyle, width: f32) -> Stroke {
    match style {
        BorderStyle::Dashed => Stroke::solid(width).dash(DashStyle::Dashed),
        BorderStyle::Dotted => Stroke::solid(width).dash(DashStyle::Dotted).cap(Cap::Round),
        _ => Stroke::solid(width),
    }
}

fn width_of(sides: &[Stroked], side_of: fn(&Stroked) -> bool) -> f32 {
    sides.iter().find(|s| side_of(s)).map_or(0.0, |s| s.width)
}

/// The widths of the four sides, 0 for one that is not drawn.
fn around(sides: &[Stroked]) -> [f32; 4] {
    [
        width_of(sides, |s| matches!(s.side, Side::Top)),
        width_of(sides, |s| matches!(s.side, Side::Right)),
        width_of(sides, |s| matches!(s.side, Side::Bottom)),
        width_of(sides, |s| matches!(s.side, Side::Left)),
    ]
}

/// A solid side as a plain rectangle; the top and bottom span the corners,
/// the left and right run between them.
fn strip(canvas: &mut D2dCanvas<'_>, outer: RectF, sides: &[Stroked], stroked: Stroked) {
    let [top, _, bottom, _] = around(sides);
    let w = stroked.width;
    let rect = match stroked.side {
        Side::Top => RectF::new(outer.left, outer.top, outer.right, outer.top + w),
        Side::Bottom => RectF::new(outer.left, outer.bottom - w, outer.right, outer.bottom),
        Side::Left => RectF::new(
            outer.left,
            outer.top + top,
            outer.left + w,
            outer.bottom - bottom,
        ),
        Side::Right => RectF::new(
            outer.right - w,
            outer.top + top,
            outer.right,
            outer.bottom - bottom,
        ),
    };
    canvas.fill_rect_rgba(rect, rgba(stroked.color));
}

/// One side in its own style: solid sides are mitred trapezoids so two
/// colours meet on the diagonal; dashed, dotted and double sides are strokes
/// along the side's middle.
fn side(
    canvas: &mut D2dCanvas<'_>,
    scale: Scale,
    outer: RectF,
    sides: &[Stroked],
    stroked: Stroked,
) {
    let [top, right, bottom, left] = around(sides);
    let w = stroked.width;
    let color = rgba(stroked.color);
    match stroked.style {
        BorderStyle::Solid => {
            let (l, t, r, b) = (outer.left, outer.top, outer.right, outer.bottom);
            let corners = match stroked.side {
                Side::Top => [(l, t), (r, t), (r - right, t + w), (l + left, t + w)],
                Side::Bottom => [(l + left, b - w), (r - right, b - w), (r, b), (l, b)],
                Side::Left => [(l, t), (l + w, t + top), (l + w, b - bottom), (l, b)],
                Side::Right => [(r - w, t + top), (r, t), (r, b), (r - w, b - bottom)],
            };
            fill_polygon(canvas, &corners, color);
        }
        BorderStyle::Double if w >= 3.0 / scale.0 => {
            let third = scale.width(w / 3.0);
            for offset in [0.0, w - third] {
                line(
                    canvas,
                    outer,
                    stroked.side,
                    offset + third / 2.0,
                    third,
                    color,
                    BorderStyle::Solid,
                );
            }
        }
        style => line(canvas, outer, stroked.side, w / 2.0, w, color, style),
    }
}

/// A stroke `width` wide along `side`, its middle `inset` inside `outer`.
fn line(
    canvas: &mut D2dCanvas<'_>,
    outer: RectF,
    side: Side,
    inset: f32,
    width: f32,
    color: win32ui::d2d::Rgba,
    style: BorderStyle,
) {
    let (from, to) = match side {
        Side::Top => (
            (outer.left, outer.top + inset),
            (outer.right, outer.top + inset),
        ),
        Side::Bottom => (
            (outer.left, outer.bottom - inset),
            (outer.right, outer.bottom - inset),
        ),
        Side::Left => (
            (outer.left + inset, outer.top),
            (outer.left + inset, outer.bottom),
        ),
        Side::Right => (
            (outer.right - inset, outer.top),
            (outer.right - inset, outer.bottom),
        ),
    };
    canvas.draw_line_rgba(
        PointF::new(from.0, from.1),
        PointF::new(to.0, to.1),
        color,
        stroke(style, width),
    );
}

fn fill_polygon(canvas: &mut D2dCanvas<'_>, corners: &[(f32, f32); 4], color: win32ui::d2d::Rgba) {
    let Ok(mut path) = PathBuilder::new() else {
        return;
    };
    let [first, rest @ ..] = corners;
    path.move_to(PointF::new(first.0, first.1));
    for corner in rest {
        path.line_to(PointF::new(corner.0, corner.1));
    }
    path.close();
    if let Ok(path) = path.build() {
        canvas.fill_path(&path, color);
    }
}
