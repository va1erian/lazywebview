//! The sections of the page that draws one of everything.

use std::path::PathBuf;

use lazywebview::{BorderStyle, Color, Edges, Item, Point, Radii, Rect, Size};

use super::{BODY, Page, Style, corners, rect, rgb, rgba, sides};

/// A `size` square RGBA picture, as a PNG `data:` URL: a diagonal colour
/// ramp that fades to transparent on the right, with a dark frame so the
/// scaling and the clipping are easy to see.
fn picture(size: u32) -> String {
    let mut pixels = Vec::new();
    for y in 0..size {
        for x in 0..size {
            let edge = x == 0 || y == 0 || x == size - 1 || y == size - 1;
            let (r, g, b) = if edge {
                (20, 20, 60)
            } else {
                (255 * x / size, 120, 255 * y / size)
            };
            let a = if edge { 255 } else { 255 - 200 * x / size };
            pixels.extend_from_slice(&[r as u8, g as u8, b as u8, a as u8]);
        }
    }
    let image = win32ui::RgbaImage {
        width: size,
        height: size,
        pixels,
    };
    let path: PathBuf = std::env::temp_dir().join(format!("lw-demo-{}.png", std::process::id()));
    let mut url = String::from("data:image/png;base64,");
    if win32ui_webview::write_png(&image, &path).is_ok()
        && let Ok(bytes) = std::fs::read(&path)
    {
        url.push_str(&base64(&bytes));
    }
    let _ = std::fs::remove_file(&path);
    url
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().fold(0u32, |n, &b| (n << 8) | u32::from(b)) << (8 * (3 - chunk.len()));
        for i in 0..=chunk.len() {
            out.push(char::from(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize]));
        }
        out.push_str(&"=".repeat(3 - chunk.len()));
    }
    out
}

pub(super) fn rects(page: &mut Page<'_>) {
    page.heading(
        16.0,
        "Rects: opaque, translucent, rounded, per-corner radii",
    );
    page.fill(
        rect(24.0, 56.0, 120.0, 56.0),
        Radii::default(),
        rgb(220, 70, 70),
    );
    page.fill(
        rect(164.0, 56.0, 120.0, 56.0),
        corners(14.0),
        rgb(60, 140, 220),
    );
    let uneven = [
        Size {
            width: 28.0,
            height: 28.0,
        },
        Size {
            width: 0.0,
            height: 0.0,
        },
        Size {
            width: 28.0,
            height: 14.0,
        },
        Size {
            width: 8.0,
            height: 8.0,
        },
    ];
    page.fill(rect(304.0, 56.0, 120.0, 56.0), uneven, rgb(70, 170, 100));
    page.fill(
        rect(444.0, 56.0, 120.0, 56.0),
        corners(28.0),
        rgb(230, 170, 40),
    );
    page.fill(
        rect(584.0, 56.0, 56.0, 56.0),
        corners(28.0),
        rgb(130, 80, 200),
    );
    page.fill(
        rect(24.0, 124.0, 400.0, 20.0),
        Radii::default(),
        rgb(40, 40, 40),
    );
    page.fill(
        rect(60.0, 118.0, 160.0, 32.0),
        Radii::default(),
        rgba(255, 60, 60, 128),
    );
    page.fill(
        rect(160.0, 118.0, 160.0, 32.0),
        corners(8.0),
        rgba(60, 120, 255, 128),
    );
    page.label(444.0, 124.0, "translucent rects over a dark bar");
}

pub(super) fn borders(page: &mut Page<'_>) {
    page.heading(160.0, "Borders: styles, per-side widths and colours, radii");
    let ink = rgb(40, 60, 90);
    for (n, style) in [
        BorderStyle::Solid,
        BorderStyle::Dashed,
        BorderStyle::Dotted,
        BorderStyle::Double,
    ]
    .into_iter()
    .enumerate()
    {
        let x = 24.0 + n as f32 * 130.0;
        page.border(
            rect(x, 200.0, 110.0, 60.0),
            Radii::default(),
            4.0,
            ink,
            style,
        );
    }
    page.builder.push(Item::Border {
        rect: rect(554.0, 200.0, 110.0, 60.0),
        radii: Radii::default(),
        widths: Edges {
            top: 6.0,
            right: 2.0,
            bottom: 10.0,
            left: 4.0,
        },
        colors: Edges {
            top: rgb(220, 60, 60),
            right: rgb(60, 160, 80),
            bottom: rgb(60, 90, 220),
            left: rgb(230, 170, 30),
        },
        styles: sides(BorderStyle::Solid),
    });
    page.border(
        rect(24.0, 276.0, 140.0, 56.0),
        corners(14.0),
        2.0,
        ink,
        BorderStyle::Solid,
    );
    page.border(
        rect(184.0, 276.0, 140.0, 56.0),
        corners(28.0),
        3.0,
        rgb(200, 90, 40),
        BorderStyle::Dashed,
    );
    page.builder.push(Item::Border {
        rect: rect(344.0, 276.0, 140.0, 56.0),
        radii: Radii::default(),
        widths: Edges {
            top: 0.0,
            right: 0.0,
            bottom: 3.0,
            left: 0.0,
        },
        colors: sides(rgb(40, 60, 90)),
        styles: sides(BorderStyle::Solid),
    });
    page.border(
        rect(504.0, 276.0, 1.0, 56.0),
        Radii::default(),
        0.5,
        ink,
        BorderStyle::Solid,
    );
    page.label(24.0, 340.0, "solid, dashed, dotted, double, mitred colours; rounded solid, rounded dashed, bottom only, hairline");
}

pub(super) fn texts(page: &mut Page<'_>) {
    page.heading(366.0, "Text: baseline, faces, colour, alpha, spacing");
    let baseline = 414.0;
    page.fill(
        rect(24.0, baseline, 752.0, 1.0),
        Radii::default(),
        rgba(255, 0, 0, 160),
    );
    let mut x = 24.0;
    for (string, size, weight, italic, families) in [
        ("Bold 28", 28.0, 700, false, "Segoe UI"),
        (" Italic 16", 16.0, 400, true, "Segoe UI"),
        (" serif 20", 20.0, 400, false, "serif"),
        (" mono 14", 14.0, 400, false, "monospace"),
        (" Tiny 9", 9.0, 400, false, "Arial"),
        (" Gxyp", 22.0, 400, false, "Georgia"),
    ] {
        let style = Style {
            families,
            size,
            weight,
            italic,
            ..BODY
        };
        x += page.text(x, baseline, string, style);
    }
    let blue = Style {
        color: rgb(20, 90, 200),
        ..BODY
    };
    page.text(24.0, 450.0, "Coloured text, opaque", blue);
    for (n, alpha) in [255u8, 160, 80, 30].into_iter().enumerate() {
        let style = Style {
            size: 26.0,
            weight: 700,
            color: rgba(200, 30, 30, alpha),
            ..BODY
        };
        page.text(
            24.0 + n as f32 * 170.0,
            490.0,
            &format!("alpha {alpha}"),
            style,
        );
    }
    let letters = Style {
        letter_spacing: 3.0,
        ..BODY
    };
    let words = Style {
        word_spacing: 14.0,
        ..BODY
    };
    page.text(24.0, 524.0, "letter-spacing 3px on this line", letters);
    page.text(24.0, 548.0, "word spacing of fourteen pixels here", words);
    page.text(
        24.0,
        572.0,
        "Unicode: café – naïve – 日本語 – Ελληνικά – ✓ ★ 😀",
        BODY,
    );
    let mut link_x = 24.0;
    link_x += page.text(link_x, 604.0, "A link: ", BODY);
    let style = Style {
        color: rgb(0, 80, 200),
        ..BODY
    };
    let width = page.text(link_x, 604.0, "https://example.com/hello", style);
    page.fill(
        rect(link_x, 606.0, width, 1.0),
        Radii::default(),
        rgb(0, 80, 200),
    );
    page.builder.link(
        rect(link_x, 590.0, width, 18.0),
        "https://example.com/hello",
    );
    page.text(
        24.0 + 330.0,
        604.0,
        "(hover: hand cursor; click: LinkClicked; drag across text to select)",
        Style {
            size: 12.0,
            color: rgb(110, 110, 110),
            ..BODY
        },
    );
}

pub(super) fn images(page: &mut Page<'_>) {
    page.heading(630.0, "Images: scaled, alpha, rounded, tiled");
    let url = picture(64);
    let image = page.builder.image(&url, false);
    let draw = |page: &mut Page<'_>, dest: Rect, radii: Radii, alpha: u8| {
        page.builder.push(Item::Image {
            image,
            dest,
            radii,
            alpha,
        });
    };
    page.fill(
        rect(24.0, 672.0, 560.0, 136.0),
        Radii::default(),
        rgb(235, 235, 120),
    );
    draw(page, rect(32.0, 680.0, 64.0, 64.0), Radii::default(), 255);
    draw(
        page,
        rect(108.0, 680.0, 120.0, 120.0),
        Radii::default(),
        255,
    );
    draw(page, rect(240.0, 680.0, 64.0, 64.0), Radii::default(), 110);
    draw(page, rect(320.0, 680.0, 64.0, 64.0), corners(32.0), 255);
    draw(page, rect(400.0, 680.0, 96.0, 40.0), corners(12.0), 255);
    page.label(240.0, 750.0, "1x, 1.9x, alpha 110, circle, stretched");
    let tiled = |page: &mut Page<'_>, area: Rect, radii: Radii, repeat: (bool, bool)| {
        page.builder.push(Item::Tiles {
            image,
            area,
            radii,
            origin: Point {
                x: area.x + 5.0,
                y: area.y + 5.0,
            },
            tile: Size {
                width: 32.0,
                height: 32.0,
            },
            repeat,
            alpha: 255,
        });
    };
    tiled(
        page,
        rect(24.0, 824.0, 220.0, 110.0),
        Radii::default(),
        (true, true),
    );
    tiled(
        page,
        rect(264.0, 824.0, 220.0, 110.0),
        corners(20.0),
        (true, false),
    );
    tiled(
        page,
        rect(504.0, 824.0, 220.0, 110.0),
        Radii::default(),
        (false, true),
    );
    page.label(
        24.0,
        940.0,
        "repeat both (origin 5,5), repeat-x rounded, repeat-y",
    );
}

pub(super) fn gradients_and_clips(page: &mut Page<'_>) {
    page.heading(962.0, "Gradients and clips");
    let stops = |colors: &[Color]| -> Vec<(f32, Color)> {
        let last = (colors.len() - 1).max(1) as f32;
        colors
            .iter()
            .enumerate()
            .map(|(n, &c)| (n as f32 / last, c))
            .collect()
    };
    let red_blue = stops(&[rgb(230, 60, 60), rgb(60, 60, 230)]);
    for (n, angle) in [0.0, 90.0, 180.0, 135.0].into_iter().enumerate() {
        let rect = rect(24.0 + n as f32 * 100.0, 1004.0, 88.0, 72.0);
        page.builder.push(Item::Gradient {
            rect,
            radii: Radii::default(),
            angle,
            stops: red_blue.clone(),
        });
    }
    let rainbow = stops(&[
        rgb(230, 60, 60),
        rgb(240, 200, 40),
        rgb(60, 190, 90),
        rgb(60, 120, 230),
    ]);
    page.builder.push(Item::Gradient {
        rect: rect(430.0, 1004.0, 150.0, 72.0),
        radii: corners(16.0),
        angle: 90.0,
        stops: rainbow,
    });
    page.label(
        24.0,
        1082.0,
        "angles 0 (to top), 90 (to right), 180 (to bottom), 135; four stops, rounded",
    );
    // Clips: everything inside overflows its box and must be cut off.
    let boxed = rect(24.0, 1108.0, 150.0, 56.0);
    page.fill(boxed, Radii::default(), rgb(225, 235, 245));
    page.builder.push(Item::PushClip {
        rect: boxed,
        radii: Radii::default(),
    });
    page.text(
        14.0,
        1148.0,
        "Clipped text overflows the box on both sides",
        BODY,
    );
    page.fill(
        rect(120.0, 1100.0, 90.0, 30.0),
        corners(12.0),
        rgba(220, 60, 60, 190),
    );
    page.builder.push(Item::PopClip);
    let round = rect(204.0, 1108.0, 150.0, 56.0);
    page.builder.push(Item::PushClip {
        rect: round,
        radii: corners(28.0),
    });
    page.builder.push(Item::Gradient {
        rect: rect(184.0, 1098.0, 200.0, 80.0),
        radii: Radii::default(),
        angle: 90.0,
        stops: vec![(0.0, rgb(250, 190, 60)), (1.0, rgb(200, 60, 160))],
    });
    page.builder.push(Item::PopClip);
    let outer = rect(374.0, 1108.0, 150.0, 56.0);
    page.builder.push(Item::PushClip {
        rect: outer,
        radii: Radii::default(),
    });
    page.fill(
        rect(364.0, 1098.0, 90.0, 40.0),
        Radii::default(),
        rgb(70, 160, 110),
    );
    page.builder.push(Item::PushClip {
        rect: rect(414.0, 1118.0, 110.0, 36.0),
        radii: corners(10.0),
    });
    page.fill(
        rect(404.0, 1098.0, 140.0, 80.0),
        Radii::default(),
        rgba(30, 30, 120, 200),
    );
    page.builder.push(Item::PopClip);
    page.builder.push(Item::PopClip);
    page.label(540.0, 1108.0, "rect clip, rounded clip, nested clips");
}
