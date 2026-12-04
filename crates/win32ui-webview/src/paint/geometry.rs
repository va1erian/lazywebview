//! Converting the display list's geometry to Direct2D's, snapped to the
//! device pixel grid so edges stay crisp at any scale.

use lazywebview::{Color, Radii, Rect};
use win32ui::d2d::{
    D2dCanvas, Path, PathBuilder, PointF, Radius, RectF, Rgba, RoundedRect, Stroke,
};

/// The device pixels per CSS pixel of a frame.
#[derive(Debug, Clone, Copy)]
pub(super) struct Scale(pub f32);

impl Scale {
    /// `value` moved to the nearest device pixel.
    pub fn snap(self, value: f32) -> f32 {
        (value * self.0).round() / self.0
    }

    /// `rect` with both edges on device pixels, as Chrome snaps boxes.
    pub fn rect(self, rect: Rect) -> RectF {
        RectF::new(
            self.snap(rect.x),
            self.snap(rect.y),
            self.snap(rect.x + rect.width),
            self.snap(rect.y + rect.height),
        )
    }

    /// A border width: at least one device pixel when it is not zero.
    pub fn width(self, width: f32) -> f32 {
        if width > 0.0 {
            (width * self.0).round().max(1.0) / self.0
        } else {
            0.0
        }
    }
}

pub(super) fn rgba(color: Color) -> Rgba {
    Rgba::with_alpha(color.r, color.g, color.b, color.a)
}

/// Whether every number of `rect` is finite; a hostile page can still make
/// the engine produce one that is not, and Direct2D must not see it.
pub(super) fn finite(rect: Rect) -> bool {
    [rect.x, rect.y, rect.width, rect.height]
        .iter()
        .all(|n| n.is_finite())
}

/// The corner radii of `rect` as Direct2D wants them, or `None` for square
/// corners. Radii that do not fit are scaled down together, as CSS says.
pub(super) fn rounded(rect: RectF, radii: &Radii) -> Option<RoundedRect> {
    if radii.iter().all(|r| !(r.width > 0.0 && r.height > 0.0)) {
        return None;
    }
    let finite_radius = |n: f32| if n.is_finite() { n.max(0.0) } else { 0.0 };
    let [tl, tr, br, bl] = radii.map(|r| (finite_radius(r.width), finite_radius(r.height)));
    let fit = |side: f32, a: f32, b: f32| if a + b > side { side / (a + b) } else { 1.0 };
    let factor = fit(rect.width(), tl.0, tr.0)
        .min(fit(rect.width(), bl.0, br.0))
        .min(fit(rect.height(), tl.1, bl.1))
        .min(fit(rect.height(), tr.1, br.1))
        .max(0.0);
    let radius = |(x, y): (f32, f32)| Radius::new(x * factor, y * factor);
    Some(RoundedRect::new(
        rect,
        [radius(tl), radius(tr), radius(br), radius(bl)],
    ))
}

/// How far a cubic Bézier's control points sit along a quarter ellipse's
/// tangents to trace it to within 0.03%.
const KAPPA: f32 = 0.552_284_8;

/// The outline of `round` as a path, for corners that differ.
///
/// win32ui's own per-corner path is not usable: it ends each arc where the
/// radius says but sizes it with twice the radius, so a corner comes out
/// flatter than asked (`docs/WIN32UI-NEEDS.md`, item 11).
fn outline(round: RoundedRect) -> Option<Path> {
    let mut path = PathBuilder::new().ok()?;
    add_figure(&mut path, round);
    path.build().ok()
}

/// Adds `round`'s outline to `path` as one closed figure.
pub(super) fn add_figure(path: &mut PathBuilder, round: RoundedRect) {
    let rect = round.rect;
    let [tl, tr, br, bl] = round.radii;
    let at = PointF::new;
    path.move_to(at(rect.left + tl.x, rect.top))
        .line_to(at(rect.right - tr.x, rect.top))
        .cubic_to(
            at(rect.right - tr.x * (1.0 - KAPPA), rect.top),
            at(rect.right, rect.top + tr.y * (1.0 - KAPPA)),
            at(rect.right, rect.top + tr.y),
        )
        .line_to(at(rect.right, rect.bottom - br.y))
        .cubic_to(
            at(rect.right, rect.bottom - br.y * (1.0 - KAPPA)),
            at(rect.right - br.x * (1.0 - KAPPA), rect.bottom),
            at(rect.right - br.x, rect.bottom),
        )
        .line_to(at(rect.left + bl.x, rect.bottom))
        .cubic_to(
            at(rect.left + bl.x * (1.0 - KAPPA), rect.bottom),
            at(rect.left, rect.bottom - bl.y * (1.0 - KAPPA)),
            at(rect.left, rect.bottom - bl.y),
        )
        .line_to(at(rect.left, rect.top + tl.y))
        .cubic_to(
            at(rect.left, rect.top + tl.y * (1.0 - KAPPA)),
            at(rect.left + tl.x * (1.0 - KAPPA), rect.top),
            at(rect.left + tl.x, rect.top),
        )
        .close();
}

/// Fills `round`; win32ui's rounded rectangle when the corners agree.
pub(super) fn fill_rounded(canvas: &mut D2dCanvas<'_>, round: RoundedRect, color: Rgba) {
    if round.is_uniform() {
        canvas.fill_rounded(round, color);
    } else if let Some(path) = outline(round) {
        canvas.fill_path(&path, color);
    }
}

/// Outlines `round`; win32ui's rounded rectangle when the corners agree.
pub(super) fn stroke_rounded(
    canvas: &mut D2dCanvas<'_>,
    round: RoundedRect,
    color: Rgba,
    stroke: Stroke,
) {
    if round.is_uniform() {
        canvas.stroke_rounded(round, color, stroke);
    } else if let Some(path) = outline(round) {
        canvas.stroke_path(&path, color, stroke);
    }
}

/// Clips to `round` and returns how many clips it pushed (to be popped with
/// [`pop_clips`]); none if the layer could not be made.
///
/// win32ui can clip to a rounded rectangle with one radius only (its
/// per-corner one has the arc fault of [`outline`]). Corners that differ are
/// clipped one at a time, each by a rectangle with that corner's radius that
/// reaches past the box on the sides of the other corners; all of them
/// together cut exactly the box's outline.
pub(super) fn clip_rounded(canvas: &mut D2dCanvas<'_>, round: RoundedRect) -> usize {
    if round.is_uniform() {
        return usize::from(canvas.push_clip_rounded(round).is_ok());
    }
    let r = round.rect;
    let [tl, tr, br, bl] = round.radii;
    let corners = [
        (
            tl,
            RectF::new(r.left, r.top, r.right + tl.x, r.bottom + tl.y),
        ),
        (
            tr,
            RectF::new(r.left - tr.x, r.top, r.right, r.bottom + tr.y),
        ),
        (
            br,
            RectF::new(r.left - br.x, r.top - br.y, r.right, r.bottom),
        ),
        (
            bl,
            RectF::new(r.left, r.top - bl.y, r.right + bl.x, r.bottom),
        ),
    ];
    let mut pushed = 0;
    for (radius, rect) in corners {
        if radius.x > 0.0 && radius.y > 0.0 {
            let layer = RoundedRect::new(rect, [radius; 4]);
            if canvas.push_clip_rounded(layer).is_err() {
                break;
            }
            pushed += 1;
        }
    }
    pushed
}

/// Pops `count` clips.
pub(super) fn pop_clips(canvas: &mut D2dCanvas<'_>, count: usize) {
    for _ in 0..count {
        let _ = canvas.pop_clip();
    }
}

/// `rounded` shrunk by `inset` on every side: the path of a stroke that is
/// `2 * inset` wide and ends on the original outline.
pub(super) fn inset(rounded: RoundedRect, inset: f32) -> RoundedRect {
    let rect = RectF::new(
        rounded.rect.left + inset,
        rounded.rect.top + inset,
        rounded.rect.right - inset,
        rounded.rect.bottom - inset,
    );
    RoundedRect::new(
        rect,
        rounded
            .radii
            .map(|r| Radius::new((r.x - inset).max(0.0), (r.y - inset).max(0.0))),
    )
}

#[cfg(test)]
mod tests {
    use lazywebview::Size;

    use super::*;

    fn radii(x: f32, y: f32) -> Radii {
        [Size {
            width: x,
            height: y,
        }; 4]
    }

    #[test]
    fn snapping_lands_on_device_pixels() {
        let scale = Scale(1.25);
        assert_eq!(scale.snap(10.1), 10.4);
        let rect = scale.rect(Rect {
            x: 0.3,
            y: 0.3,
            width: 10.0,
            height: 10.0,
        });
        assert!((rect.left * 1.25).fract().abs() < 1e-4);
        assert!((rect.right * 1.25).fract().abs() < 1e-4);
    }

    #[test]
    fn a_border_is_never_thinner_than_a_device_pixel() {
        assert_eq!(Scale(1.0).width(0.2), 1.0);
        assert_eq!(Scale(2.0).width(0.2), 0.5);
        assert_eq!(Scale(1.0).width(0.0), 0.0);
        assert_eq!(Scale(1.0).width(3.4), 3.0);
    }

    #[test]
    fn square_corners_need_no_rounding() {
        assert!(rounded(RectF::new(0.0, 0.0, 10.0, 10.0), &radii(0.0, 0.0)).is_none());
        assert!(rounded(RectF::new(0.0, 0.0, 10.0, 10.0), &radii(0.0, 5.0)).is_none());
    }

    #[test]
    fn radii_that_do_not_fit_are_scaled_together() {
        let r = rounded(RectF::new(0.0, 0.0, 20.0, 100.0), &radii(20.0, 20.0));
        let Some(r) = r else { panic!("rounded") };
        assert!(
            r.radii
                .iter()
                .all(|c| (c.x - 10.0).abs() < 1e-4 && (c.y - 10.0).abs() < 1e-4)
        );
    }

    #[test]
    fn insetting_shrinks_the_corners_too() {
        let r = RoundedRect::uniform(RectF::new(0.0, 0.0, 40.0, 40.0), 8.0);
        let inner = inset(r, 2.0);
        assert_eq!(inner.rect, RectF::new(2.0, 2.0, 38.0, 38.0));
        assert_eq!(inner.radii[0].x, 6.0);
        assert_eq!(inset(r, 20.0).radii[0].x, 0.0);
    }

    #[test]
    fn non_finite_rectangles_are_detected() {
        let nan = Rect {
            x: f32::NAN,
            y: 0.0,
            width: 1.0,
            height: 1.0,
        };
        assert!(!finite(nan));
    }
}
