//! Reads HTML on stdin and prints how many display items it became. With the
//! `engine` feature off it only counts bytes: the baseline every Rust
//! program pays, which `tools/lw.py size` subtracts.

use std::io::Read;

#[cfg(feature = "engine")]
struct Host;

#[cfg(feature = "engine")]
impl lazywebview::Host for Host {
    fn font(&mut self, _request: &lazywebview::FontRequest<'_>) -> lazywebview::FontId {
        lazywebview::FontId(0)
    }

    fn font_metrics(&mut self, _font: lazywebview::FontId, size: f32) -> lazywebview::FontMetrics {
        lazywebview::FontMetrics {
            ascent: size * 0.8,
            descent: size * 0.2,
            line_gap: 0.0,
            x_height: size * 0.5,
        }
    }

    fn text_width(&mut self, _font: lazywebview::FontId, size: f32, text: &str) -> f32 {
        // Depends on the input so the optimiser cannot fold layout away.
        text.len() as f32 * size * 0.5
    }

    fn image_size(&mut self, url: &str) -> Option<lazywebview::Size> {
        Some(lazywebview::Size {
            width: url.len() as f32,
            height: 1.0,
        })
    }
}

fn main() {
    let mut html = String::new();
    if std::io::stdin().read_to_string(&mut html).is_err() {
        std::process::exit(1);
    }
    #[cfg(feature = "engine")]
    let count = lazywebview::render(
        &html,
        &mut Host,
        &lazywebview::RenderOptions::new(800.0, 800.0),
    )
    .list
    .items()
    .len();
    #[cfg(not(feature = "engine"))]
    let count = html.len();
    println!("{count}");
}
