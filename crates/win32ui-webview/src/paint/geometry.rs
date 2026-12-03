//! Converting the display list's geometry to Direct2D's, snapped to the
//! device pixel grid so edges stay crisp at any scale.

use lazywebview::{Color, Radii, Rect};
use win32ui::d2d::{Radius, RectF, Rgba, RoundedRect};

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
    let [tl, tr, br, bl] = radii.map(|r| (r.width.max(0.0), r.height.max(0.0)));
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
