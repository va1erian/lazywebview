//! Display lists built by hand: a page that draws every kind of item, and a
//! long one for measuring scrolling. This is how the painter is checked while
//! the engine is still being written.

mod sections;

use lazywebview::{
    BorderStyle, Color, DisplayList, DisplayListBuilder, Edges, FontRequest, Host, Item, Radii,
    Rect, Separator, Size,
};
use win32ui_webview::DirectWriteHost;

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color { r, g, b, a: 255 }
}

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color { r, g, b, a }
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

fn corners(radius: f32) -> Radii {
    [Size {
        width: radius,
        height: radius,
    }; 4]
}

fn sides<T: Copy>(value: T) -> Edges<T> {
    Edges {
        top: value,
        right: value,
        bottom: value,
        left: value,
    }
}

/// A list under construction with the host that measures its text.
struct Page<'a> {
    host: &'a mut DirectWriteHost,
    builder: DisplayListBuilder,
}

/// How a run of text looks.
#[derive(Clone, Copy)]
struct Style {
    families: &'static str,
    size: f32,
    weight: u16,
    italic: bool,
    color: Color,
    letter_spacing: f32,
    word_spacing: f32,
}

const BODY: Style = Style {
    families: "Segoe UI, sans-serif",
    size: 15.0,
    weight: 400,
    italic: false,
    color: rgb(30, 30, 30),
    letter_spacing: 0.0,
    word_spacing: 0.0,
};

impl Page<'_> {
    fn fill(&mut self, rect: Rect, radii: Radii, color: Color) {
        self.builder.push(Item::Rect { rect, radii, color });
    }

    /// One line of text whose baseline is `baseline`; returns its width.
    fn text(&mut self, x: f32, baseline: f32, string: &str, style: Style) -> f32 {
        let font = self.host.font(&FontRequest {
            families: style.families,
            weight: style.weight,
            italic: style.italic,
        });
        let metrics = self.host.font_metrics(font, style.size);
        let spaces = string.matches(' ').count() as f32;
        let width = self.host.text_width(font, style.size, string)
            + style.letter_spacing * string.chars().count() as f32
            + style.word_spacing * spaces;
        let range = self.builder.push_str(string);
        let item = self.builder.push(Item::Text {
            rect: rect(
                x,
                baseline - metrics.ascent,
                width,
                metrics.ascent + metrics.descent,
            ),
            baseline,
            font,
            size: style.size,
            color: style.color,
            letter_spacing: style.letter_spacing,
            word_spacing: style.word_spacing,
            text: range,
        });
        self.builder.text_run(item, Separator::Newline);
        width
    }

    fn label(&mut self, x: f32, y: f32, string: &str) {
        let style = Style {
            size: 12.0,
            color: rgb(110, 110, 110),
            ..BODY
        };
        self.text(x, y + 10.0, string, style);
    }

    fn heading(&mut self, y: f32, string: &str) {
        let style = Style {
            size: 17.0,
            weight: 700,
            color: rgb(20, 60, 120),
            ..BODY
        };
        self.text(24.0, y + 14.0, string, style);
        self.fill(
            rect(24.0, y + 22.0, 752.0, 1.0),
            Radii::default(),
            rgb(200, 210, 230),
        );
    }

    fn border(&mut self, rect: Rect, radii: Radii, width: f32, color: Color, style: BorderStyle) {
        self.builder.push(Item::Border {
            rect,
            radii,
            widths: sides(width),
            colors: sides(color),
            styles: sides(style),
        });
    }
}

/// A page with one of everything, laid out by hand on an 800 px column.
pub fn everything(host: &mut DirectWriteHost) -> DisplayList {
    let mut page = Page {
        host,
        builder: DisplayListBuilder::new(Size {
            width: 800.0,
            height: 1180.0,
        }),
    };
    page.fill(
        rect(0.0, 0.0, 800.0, 1180.0),
        Radii::default(),
        rgb(250, 250, 252),
    );
    sections::rects(&mut page);
    sections::borders(&mut page);
    sections::texts(&mut page);
    sections::images(&mut page);
    sections::gradients_and_clips(&mut page);
    page.builder.build()
}

/// A list of about `items` items for timing scrolls: rows of table-like
/// cells with a background, a rule and several short text runs each.
pub fn long(host: &mut DirectWriteHost, items: usize) -> DisplayList {
    const ROW: f32 = 24.0;
    let rows = items * 2 / 19;
    let height = rows as f32 * ROW + 40.0;
    let mut page = Page {
        host,
        builder: DisplayListBuilder::new(Size {
            width: 800.0,
            height,
        }),
    };
    let mut next = 1u32;
    for row in 0..rows {
        let y = 20.0 + row as f32 * ROW;
        if row % 2 == 0 {
            page.fill(
                rect(0.0, y, 800.0, ROW),
                Radii::default(),
                rgb(244, 246, 250),
            );
        }
        page.fill(
            rect(0.0, y + ROW - 1.0, 800.0, 1.0),
            Radii::default(),
            rgb(220, 224, 232),
        );
        for cell in 0..4 {
            let x = 16.0 + cell as f32 * 190.0;
            next = next.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let string = format!("row {row} cell {cell} #{:05x}", next >> 12);
            let color = if cell == 0 {
                rgb(20, 60, 140)
            } else {
                BODY.color
            };
            page.text(
                x,
                y + 17.0,
                &string,
                Style {
                    size: 14.0,
                    color,
                    ..BODY
                },
            );
            page.builder.push(Item::Rect {
                rect: rect(x - 6.0, y + 4.0, 2.0, 16.0),
                radii: Radii::default(),
                color: rgb(120 + cell as u8 * 30, 140, 200),
            });
        }
    }
    page.builder.build()
}
