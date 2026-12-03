//! Scrolling arithmetic. The offset is a whole number of device pixels, so
//! the page lands on the pixel grid at every scale, and the overlay
//! scrollbar is drawn from the same numbers.

/// How far one wheel notch or arrow key press scrolls, in CSS px.
pub(super) const LINE: f32 = 48.0;

/// The raw wheel delta of one notch.
const WHEEL_DELTA: f32 = 120.0;

/// The scrollbar's width, in CSS px, and how far it sits from the edge.
pub(super) const BAR_WIDTH: f32 = 8.0;
pub(super) const BAR_MARGIN: f32 = 2.0;

/// The thumb never gets shorter than this, in CSS px.
const MIN_THUMB: f32 = 24.0;

/// The largest offset: the page's end at the viewport's bottom edge.
pub(super) fn max_offset(content: i32, viewport: i32) -> i32 {
    (content - viewport).max(0)
}

pub(super) fn clamp(offset: i32, content: i32, viewport: i32) -> i32 {
    offset.clamp(0, max_offset(content, viewport))
}

/// Device pixels a wheel turn of `delta` scrolls (negative is up), carrying
/// the fraction a high-resolution wheel leaves in `remainder`.
pub(super) fn wheel_pixels(delta: i16, scale: f32, remainder: &mut f32) -> i32 {
    let exact = -f32::from(delta) / WHEEL_DELTA * LINE * scale + *remainder;
    let whole = exact.trunc();
    *remainder = exact - whole;
    whole as i32
}

/// A page's worth, leaving a line of the old page in view.
pub(super) fn page(viewport: i32, scale: f32) -> i32 {
    (viewport - (LINE * scale) as i32).max(viewport / 2).max(1)
}

/// The scrollbar thumb, in device pixels from the viewport's top.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Thumb {
    pub top: f32,
    pub height: f32,
}

/// The thumb for a page of `content` px in a `viewport` px high window
/// scrolled to `offset`, or `None` when everything fits.
pub(super) fn thumb(content: i32, viewport: i32, offset: i32, scale: f32) -> Option<Thumb> {
    let max = max_offset(content, viewport);
    if max == 0 || viewport <= 0 {
        return None;
    }
    let track = viewport as f32;
    let height = (track * viewport as f32 / content as f32)
        .max(MIN_THUMB * scale)
        .min(track);
    let top = (track - height) * offset as f32 / max as f32;
    Some(Thumb { top, height })
}

/// The offset that puts the thumb's top at `top` (device px).
pub(super) fn offset_for_thumb(content: i32, viewport: i32, scale: f32, top: f32) -> i32 {
    let Some(thumb) = thumb(content, viewport, 0, scale) else {
        return 0;
    };
    let travel = viewport as f32 - thumb.height;
    if travel <= 0.0 {
        return 0;
    }
    let ratio = (top / travel).clamp(0.0, 1.0);
    (ratio * max_offset(content, viewport) as f32).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_are_clamped_to_the_page() {
        assert_eq!(clamp(-5, 2000, 500), 0);
        assert_eq!(clamp(900, 2000, 500), 900);
        assert_eq!(clamp(5000, 2000, 500), 1500);
        assert_eq!(clamp(10, 300, 500), 0, "a short page does not scroll");
        assert_eq!(max_offset(0, 0), 0);
    }

    #[test]
    fn wheel_notches_scroll_whole_pixels_and_keep_the_remainder() {
        let mut rest = 0.0;
        assert_eq!(wheel_pixels(-120, 1.0, &mut rest), 48);
        assert_eq!(wheel_pixels(120, 1.25, &mut rest), -60);
        // A high-resolution wheel: 1/8 notch at a time at 100%.
        let total: i32 = (0..8).map(|_| wheel_pixels(-15, 1.0, &mut rest)).sum();
        assert_eq!(total, 48);
    }

    #[test]
    fn a_page_leaves_a_line_in_view() {
        assert_eq!(page(800, 1.0), 752);
        assert_eq!(page(60, 1.0), 30);
        assert_eq!(page(0, 1.0), 1);
    }

    #[test]
    fn the_thumb_tracks_the_offset() {
        assert_eq!(thumb(400, 500, 0, 1.0), None);
        let start = thumb(2000, 500, 0, 1.0);
        let Some(start) = start else { panic!("thumb") };
        assert_eq!(start.top, 0.0);
        assert!((start.height - 125.0).abs() < 1e-3);
        let end = thumb(2000, 500, 1500, 1.0);
        let Some(end) = end else { panic!("thumb") };
        assert!((end.top + end.height - 500.0).abs() < 1e-3);
    }

    #[test]
    fn a_long_page_keeps_a_grabbable_thumb() {
        let Some(thumb) = thumb(1_000_000, 500, 0, 1.0) else {
            panic!("thumb")
        };
        assert_eq!(thumb.height, MIN_THUMB);
    }

    #[test]
    fn dragging_the_thumb_inverts_the_thumb_position() {
        for offset in [0, 1, 400, 1499, 1500] {
            let Some(at) = thumb(2000, 500, offset, 1.0) else {
                panic!("thumb")
            };
            let back = offset_for_thumb(2000, 500, 1.0, at.top);
            assert!((back - offset).abs() <= 4, "{offset} -> {back}");
        }
        assert_eq!(offset_for_thumb(2000, 500, 1.0, -50.0), 0);
        assert_eq!(offset_for_thumb(2000, 500, 1.0, 9999.0), 1500);
    }
}
