//! Headless rendering read back as pixels. Each test skips, saying so, on a
//! machine whose desktop cannot be captured (no session, locked, or a screen
//! saver running).
#![cfg(windows)]

use std::sync::Mutex;

use win32ui::RgbaImage;
use win32ui_webview::headless::render_html;

/// The renders share one desktop, and windows that overlap capture each
/// other's pixels.
static DESKTOP: Mutex<()> = Mutex::new(());

fn render(html: &str, viewport: (f32, f32)) -> Option<RgbaImage> {
    let _desktop = DESKTOP.lock().unwrap_or_else(|e| e.into_inner());
    match render_html(html, viewport) {
        Ok(image) => Some(image),
        Err(message) => {
            eprintln!("headless test skipped: {message}");
            None
        }
    }
}

fn rgb(image: &RgbaImage, x: u32, y: u32) -> [u8; 3] {
    let [r, g, b, _] = image.pixel(x, y).unwrap_or_default();
    [r, g, b]
}

const WHITE: [u8; 3] = [255, 255, 255];
const BLACK: [u8; 3] = [0, 0, 0];

#[test]
fn a_page_taller_than_the_screen_is_read_back_whole() {
    let html = "<body style=margin:0><div style='height:3000px;background:#fff'></div>\
                <div style='height:50px;background:#f00'></div>";
    let Some(image) = render(html, (200.0, 200.0)) else {
        return;
    };
    assert_eq!(image.height, 3050);
    assert_eq!(rgb(&image, 10, 10), WHITE);
    assert_eq!(rgb(&image, 10, 3040), [255, 0, 0]);
    // The seams between bands are where a stitching fault would show.
    assert!((0..image.height).all(|y| rgb(&image, 100, y) != BLACK));
}

#[test]
fn corners_that_differ_are_cut_where_the_page_asked() {
    let html = "<body style=margin:0><div style='width:100px;height:100px;\
                background:#000;border-radius:40px 0'></div>\
                <div style='width:100px;height:100px;overflow:hidden;border-radius:40px 0'>\
                <div style='height:100px;background:#000'></div></div>";
    let Some(image) = render(html, (100.0, 200.0)) else {
        return;
    };
    for top in [0, 100] {
        assert_eq!(rgb(&image, 3, top + 3), WHITE, "rounded top-left");
        assert_eq!(rgb(&image, 96, top + 96), WHITE, "rounded bottom-right");
        assert_eq!(rgb(&image, 96, top + 3), BLACK, "square top-right");
        assert_eq!(rgb(&image, 3, top + 96), BLACK, "square bottom-left");
        assert_eq!(rgb(&image, 50, top + 50), BLACK);
    }
}

#[test]
fn a_border_of_one_colour_follows_rounded_corners() {
    let html = "<body style=margin:0><div style='width:100px;height:60px;\
                border-bottom:8px solid #000;border-radius:20px'></div>";
    let Some(image) = render(html, (100.0, 80.0)) else {
        return;
    };
    assert_eq!(rgb(&image, 50, 64), BLACK, "the bottom side");
    assert_eq!(rgb(&image, 50, 20), WHITE, "nothing inside");
    assert_eq!(rgb(&image, 1, 67), WHITE, "outside the rounded corner");
}
