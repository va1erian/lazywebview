//! `Item::Gradient`: a CSS linear gradient as a Direct2D one.

use lazywebview::Color;
use win32ui::d2d::{D2dCanvas, GradientStop, LinearGradient, PointF, RectF};

use super::geometry::rgba;
use crate::limits::MAX_GRADIENT_STOPS;

/// The start and end points of the gradient line CSS draws across `rect` at
/// `angle` degrees (0 is up, 90 is right): through the centre, long enough
/// that the corners get exactly the first and last colours.
pub(super) fn line(rect: RectF, angle: f32) -> (PointF, PointF) {
    let radians = angle.to_radians();
    let (dx, dy) = (radians.sin(), -radians.cos());
    let length = (rect.width() * dx).abs() + (rect.height() * dy).abs();
    let (cx, cy) = (
        (rect.left + rect.right) / 2.0,
        (rect.top + rect.bottom) / 2.0,
    );
    let (hx, hy) = (dx * length / 2.0, dy * length / 2.0);
    (PointF::new(cx - hx, cy - hy), PointF::new(cx + hx, cy + hy))
}

/// Stops with offsets that never decrease (CSS pulls a stop up to the one
/// before it) and a bounded count.
fn stops(stops: &[(f32, Color)]) -> Vec<GradientStop> {
    let mut at = 0.0f32;
    stops
        .iter()
        .take(MAX_GRADIENT_STOPS)
        .map(|&(offset, color)| {
            at = if offset.is_finite() {
                at.max(offset.clamp(0.0, 1.0))
            } else {
                at
            };
            GradientStop::new(at, rgba(color))
        })
        .collect()
}

/// Fills `rect` with the gradient. A gradient with one stop is that colour.
pub(super) fn fill(canvas: &mut D2dCanvas<'_>, rect: RectF, angle: f32, colors: &[(f32, Color)]) {
    match colors {
        [] => {}
        [(_, only)] => canvas.fill_rect_rgba(rect, rgba(*only)),
        _ => {
            let (start, end) = line(rect, if angle.is_finite() { angle } else { 180.0 });
            canvas.fill_rect_linear(rect, &LinearGradient::new(start, end, stops(colors)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: PointF, x: f32, y: f32) -> bool {
        (a.x - x).abs() < 1e-3 && (a.y - y).abs() < 1e-3
    }

    #[test]
    fn up_goes_from_the_bottom_edge_to_the_top_edge() {
        let (start, end) = line(RectF::new(0.0, 0.0, 100.0, 50.0), 0.0);
        assert!(close(start, 50.0, 50.0) && close(end, 50.0, 0.0));
    }

    #[test]
    fn to_bottom_and_to_right() {
        let rect = RectF::new(10.0, 20.0, 110.0, 70.0);
        let (start, end) = line(rect, 180.0);
        assert!(close(start, 60.0, 20.0) && close(end, 60.0, 70.0));
        let (start, end) = line(rect, 90.0);
        assert!(close(start, 10.0, 45.0) && close(end, 110.0, 45.0));
    }

    #[test]
    fn a_diagonal_reaches_the_corners() {
        let (start, end) = line(RectF::new(0.0, 0.0, 100.0, 100.0), 135.0);
        assert!(close(start, 0.0, 0.0) && close(end, 100.0, 100.0));
    }

    #[test]
    fn stop_offsets_never_decrease() {
        let c = Color {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        };
        let out = stops(&[(0.5, c), (0.2, c), (f32::NAN, c), (2.0, c)]);
        let offsets: Vec<f32> = out.iter().map(|s| s.position).collect();
        assert_eq!(offsets, [0.5, 0.5, 0.5, 1.0]);
    }

    #[test]
    fn stops_are_bounded() {
        let c = Color {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        };
        let many = vec![(0.5, c); MAX_GRADIENT_STOPS * 3];
        assert_eq!(stops(&many).len(), MAX_GRADIENT_STOPS);
    }
}
