//! `render` asks the host for natural image sizes at paint time, so
//! `object-fit` and `background-size` that depend on them are drawn.

use lazywebview::{
    FontId, FontMetrics, FontRequest, Host, Item, Rect, RenderOptions, Size, render,
};

/// Every image is 200 x 100; text is a fixed 8 px per character.
struct SizedHost;

impl Host for SizedHost {
    fn font(&mut self, _request: &FontRequest<'_>) -> FontId {
        FontId(0)
    }

    fn font_metrics(&mut self, _font: FontId, size: f32) -> FontMetrics {
        FontMetrics {
            ascent: size * 0.8,
            descent: size * 0.2,
            line_gap: 0.0,
            x_height: size * 0.5,
        }
    }

    fn text_width(&mut self, _font: FontId, _size: f32, text: &str) -> f32 {
        text.chars().count() as f32 * 8.0
    }

    fn image_size(&mut self, _url: &str) -> Option<Size> {
        Some(Size {
            width: 200.0,
            height: 100.0,
        })
    }
}

const PIXEL: &str = "data:image/gif;base64,R0lGODlhAQABAIAAAMzMzAAAACwAAAAAAQABAAACAkQBADs=";

fn items(html: &str) -> Vec<Item> {
    let page = render(html, &mut SizedHost, &RenderOptions::new(400.0, 300.0));
    page.list.items().to_vec()
}

#[test]
fn object_fit_contain_letterboxes_by_the_hosts_natural_size() {
    let html = format!(
        "<body style=margin:0><img src='{PIXEL}' style='width:100px;height:100px;object-fit:contain'>"
    );
    let dest = items(&html).into_iter().find_map(|item| match item {
        Item::Image { dest, .. } => Some(dest),
        _ => None,
    });
    // A 2:1 picture in a square is 100 x 50, centred vertically.
    assert_eq!(
        dest,
        Some(Rect {
            x: 0.0,
            y: 25.0,
            width: 100.0,
            height: 50.0
        })
    );
}

#[test]
fn background_size_cover_scales_the_hosts_natural_size() {
    let html = format!(
        "<body style=margin:0><div style=\"width:100px;height:100px;background:url('{PIXEL}') \
         no-repeat center/cover\"></div>"
    );
    let tile = items(&html).into_iter().find_map(|item| match item {
        Item::Tiles { tile, .. } => Some(tile),
        _ => None,
    });
    // Covering a square with 2:1 needs 200 x 100.
    assert_eq!(
        tile,
        Some(Size {
            width: 200.0,
            height: 100.0
        })
    );
}
