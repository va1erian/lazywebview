use crate::geom::Size;
use crate::host::{FontId, FontMetrics, FontRequest, Host};

/// A host with no fonts: every code point is one em wide (as in the
/// harness's fixed mode) and image sizes come from the URL, so that
/// mutated pages reach replaced-element layout with sizes of every
/// magnitude. Deterministic, so a failure replays.
#[derive(Debug, Default, Clone, Copy)]
pub struct TrivialHost;

/// Natural sizes an image may have, picked by the URL's length: empty,
/// tiny, ordinary, thin, and far larger than any viewport.
const IMAGE_SIZES: [Option<(f32, f32)>; 6] = [
    None,
    Some((0.0, 0.0)),
    Some((1.0, 1.0)),
    Some((40.0, 20.0)),
    Some((1.0, 5000.0)),
    Some((1.0e9, 1.0e9)),
];

impl Host for TrivialHost {
    fn font(&mut self, request: &FontRequest<'_>) -> FontId {
        FontId(u32::from(request.weight) | u32::from(request.italic) << 16)
    }

    fn font_metrics(&mut self, _font: FontId, size: f32) -> FontMetrics {
        FontMetrics {
            ascent: size * 0.8,
            descent: size * 0.2,
            line_gap: 0.0,
            x_height: size * 0.5,
        }
    }

    fn text_width(&mut self, _font: FontId, size: f32, text: &str) -> f32 {
        text.chars().count() as f32 * size
    }

    fn image_size(&mut self, url: &str) -> Option<Size> {
        IMAGE_SIZES
            .get(url.len() % IMAGE_SIZES.len())
            .copied()
            .flatten()
            .map(|(width, height)| Size { width, height })
    }
}
