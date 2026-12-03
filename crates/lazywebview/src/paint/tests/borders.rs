//! Borders and their radii.

use super::support::{TestPage, at, edges, lines};
use crate::geom::{Color, Edges};
use crate::layout::fragment::BoxEdges;
use crate::style::computed::LengthPercentage;
use crate::style::{ComputedStyle, LineStyle};

const RED: Color = Color {
    r: 255,
    g: 0,
    b: 0,
    a: 255,
};
const GREEN: Color = Color {
    r: 0,
    g: 128,
    b: 0,
    a: 255,
};
const BLUE: Color = Color {
    r: 0,
    g: 0,
    b: 255,
    a: 255,
};
const BLACK: Color = Color {
    r: 0,
    g: 0,
    b: 0,
    a: 255,
};

fn px(value: f32) -> LengthPercentage {
    LengthPercentage::px(value)
}

fn percent(value: f32) -> LengthPercentage {
    LengthPercentage {
        px: 0.0,
        percent: value,
    }
}

fn solid(style: &mut ComputedStyle, width: f32, color: Color) {
    style.border_width = edges(width);
    style.border_style = Edges {
        top: LineStyle::Solid,
        right: LineStyle::Solid,
        bottom: LineStyle::Solid,
        left: LineStyle::Solid,
    };
    style.border_color = Edges {
        top: color,
        right: color,
        bottom: color,
        left: color,
    };
}

fn border_edges(top: f32, right: f32, bottom: f32, left: f32) -> BoxEdges {
    BoxEdges {
        border: Edges {
            top,
            right,
            bottom,
            left,
        },
        ..BoxEdges::default()
    }
}

/// A box of `size` at (10, 20) in a plain root, painted.
fn render_box(
    page: &mut TestPage,
    style: crate::style::StyleId,
    size: (f32, f32),
    edges: BoxEdges,
) -> String {
    let plain = page.style(|_| {});
    let child = page.boxed_with(None, style, size, edges, &[]);
    let root = page.boxed(None, plain, (200.0, 200.0), &[at(10.0, 20.0, child)]);
    page.render(root)
}

#[test]
fn four_different_radii_and_widths_with_a_background() {
    let mut page = TestPage::new();
    let style = page.style(|s| {
        s.background_color = BLUE;
        s.border_style = Edges {
            top: LineStyle::Solid,
            right: LineStyle::Dashed,
            bottom: LineStyle::Dotted,
            left: LineStyle::Double,
        };
        s.border_color = Edges {
            top: RED,
            right: GREEN,
            bottom: BLUE,
            left: BLACK,
        };
        s.border_width = Edges {
            top: 1.0,
            right: 2.0,
            bottom: 3.0,
            left: 4.0,
        };
        // Top-left circular, top-right elliptical, bottom-right percentages
        // of the 100 x 60 border box, bottom-left a plain length.
        s.border_radius = [
            [px(10.0), px(10.0)],
            [px(20.0), px(5.0)],
            [percent(10.0), percent(50.0)],
            [px(8.0), px(8.0)],
        ];
    });
    let text = render_box(
        &mut page,
        style,
        (100.0, 60.0),
        border_edges(1.0, 2.0, 3.0, 4.0),
    );
    assert_eq!(
        text,
        lines(&[
            "size 800 600",
            "Rect { rect: [10 20 100 60], radii: [10x10, 20x5, 10x30, 8x8], color: #0000ffff }",
            "Border { rect: [10 20 100 60], radii: [10x10, 20x5, 10x30, 8x8], widths: <1 2 3 4>, \
             colors: <#ff0000ff #008000ff #0000ffff #000000ff>, styles: <Solid Dashed Dotted Double> }",
        ])
    );
}

#[test]
fn radii_that_do_not_fit_shrink_together() {
    let mut page = TestPage::new();
    // 40 + 40 along a 50 px side: every radius scales by 50 / 80.
    let style = page.style(|s| {
        s.background_color = RED;
        s.border_radius = [[px(40.0), px(40.0)]; 4];
    });
    let text = render_box(&mut page, style, (50.0, 50.0), BoxEdges::default());
    assert_eq!(
        text,
        lines(&[
            "size 800 600",
            "Rect { rect: [10 20 50 50], radii: [25x25, 25x25, 25x25, 25x25], color: #ff0000ff }",
        ])
    );
    // 100% of both axes asks for twice the box: halved, a circle.
    let mut page = TestPage::new();
    let style = page.style(|s| {
        s.background_color = RED;
        s.border_radius = [[percent(100.0), percent(100.0)]; 4];
    });
    let text = render_box(&mut page, style, (50.0, 30.0), BoxEdges::default());
    assert_eq!(
        text,
        lines(&[
            "size 800 600",
            "Rect { rect: [10 20 50 30], radii: [25x15, 25x15, 25x15, 25x15], color: #ff0000ff }",
        ])
    );
}

#[test]
fn the_widths_layout_used_decide_not_the_computed_ones() {
    // A collapsed-border cell whose side lost to its neighbour: the style
    // still says 5 px, the fragment says 0 there and half a pixel elsewhere.
    let mut page = TestPage::new();
    let style = page.style(|s| solid(s, 5.0, RED));
    let text = render_box(
        &mut page,
        style,
        (40.0, 40.0),
        border_edges(0.5, 0.5, 0.0, 0.0),
    );
    assert_eq!(
        text,
        lines(&[
            "size 800 600",
            "Border { rect: [10 20 40 40], radii: [0x0, 0x0, 0x0, 0x0], widths: <0.5 0.5 0 0>, \
             colors: <#ff0000ff #ff0000ff #ff0000ff #ff0000ff>, styles: <Solid Solid None None> }",
        ])
    );
    // No width anywhere: nothing to draw.
    let mut page = TestPage::new();
    let style = page.style(|s| solid(s, 5.0, RED));
    let text = render_box(&mut page, style, (40.0, 40.0), BoxEdges::default());
    assert_eq!(text, lines(&["size 800 600"]));
}

#[test]
fn hidden_none_and_transparent_sides_draw_nothing() {
    let mut page = TestPage::new();
    let style = page.style(|s| {
        solid(s, 2.0, RED);
        s.border_style.top = LineStyle::Hidden;
        s.border_style.right = LineStyle::None;
        s.border_color.bottom = Color { a: 0, ..BLUE };
    });
    let text = render_box(
        &mut page,
        style,
        (40.0, 40.0),
        border_edges(2.0, 2.0, 2.0, 2.0),
    );
    assert_eq!(
        text,
        lines(&[
            "size 800 600",
            "Border { rect: [10 20 40 40], radii: [0x0, 0x0, 0x0, 0x0], widths: <2 2 2 2>, \
             colors: <#ff0000ff #ff0000ff #0000ff00 #ff0000ff>, styles: <None None None Solid> }",
        ])
    );
}

#[test]
fn inset_and_outset_are_solid_in_the_two_tones_chrome_picks() {
    let mut page = TestPage::new();
    let grey = Color {
        r: 128,
        g: 128,
        b: 128,
        a: 255,
    };
    let style = page.style(|s| {
        solid(s, 2.0, grey);
        s.border_style.top = LineStyle::Inset;
        s.border_style.right = LineStyle::Inset;
        s.border_style.bottom = LineStyle::Outset;
        s.border_style.left = LineStyle::Outset;
    });
    let text = render_box(
        &mut page,
        style,
        (40.0, 40.0),
        border_edges(2.0, 2.0, 2.0, 2.0),
    );
    // Inset is dark on the top and left and light on the right and bottom;
    // outset the other way round.
    // Grey 128 darkens to 128 * (0.502 - 0.33) / 0.502 = 44 and lightens to
    // 128 * (0.502 + 0.33) / 0.502 = 212.
    assert_eq!(
        text,
        lines(&[
            "size 800 600",
            "Border { rect: [10 20 40 40], radii: [0x0, 0x0, 0x0, 0x0], widths: <2 2 2 2>, \
             colors: <#2c2c2cff #d4d4d4ff #2c2c2cff #d4d4d4ff>, styles: <Solid Solid Solid Solid> }",
        ])
    );
}

#[test]
fn the_cut_side_of_a_split_inline_box_has_square_corners() {
    let mut page = TestPage::new();
    let style = page.style(|s| {
        solid(s, 2.0, RED);
        s.background_color = BLUE;
        s.border_radius = [[px(6.0), px(6.0)]; 4];
    });
    // The first piece of a span that wraps: no right border.
    let text = render_box(
        &mut page,
        style,
        (40.0, 20.0),
        border_edges(2.0, 0.0, 2.0, 2.0),
    );
    assert_eq!(
        text,
        lines(&[
            "size 800 600",
            "Rect { rect: [10 20 40 20], radii: [6x6, 0x0, 0x0, 6x6], color: #0000ffff }",
            "Border { rect: [10 20 40 20], radii: [6x6, 0x0, 0x0, 6x6], widths: <2 0 2 2>, \
             colors: <#ff0000ff #ff0000ff #ff0000ff #ff0000ff>, styles: <Solid None Solid Solid> }",
        ])
    );
}

#[test]
fn a_box_with_zero_size_or_absurd_values_emits_nothing_unsafe() {
    let mut page = TestPage::new();
    let style = page.style(|s| {
        s.background_color = RED;
        s.border_radius = [[px(f32::NAN), px(f32::INFINITY)]; 4];
    });
    let text = render_box(&mut page, style, (0.0, 40.0), BoxEdges::default());
    assert_eq!(text, lines(&["size 800 600"]));
    let mut page = TestPage::new();
    let style = page.style(|s| {
        s.background_color = RED;
        s.border_radius = [[px(f32::NAN), px(f32::MAX)]; 4];
    });
    let text = render_box(&mut page, style, (40.0, 40.0), BoxEdges::default());
    assert!(text.contains("Rect { rect: [10 20 40 40]"), "{text}");
    assert!(!text.contains("NaN") && !text.contains("inf"), "{text}");
}

#[test]
fn black_white_and_orange_shades_are_the_ones_chrome_draws() {
    // Sampled from Chrome: inset black is 84 / 168 grey, outset white is
    // white / 171 grey, and a groove in rgb(200, 100, 50) is the inset pair
    // (116, 58, 29) / (255, 127, 63).
    let shades = |color: Color, line: LineStyle| {
        let mut page = TestPage::new();
        let style = page.style(|s| {
            solid(s, 2.0, color);
            s.border_style = Edges {
                top: line,
                right: line,
                bottom: line,
                left: line,
            };
        });
        render_box(
            &mut page,
            style,
            (40.0, 40.0),
            border_edges(2.0, 2.0, 2.0, 2.0),
        )
    };
    let colors = |text: &str| -> String {
        let start = text.find("colors: ").unwrap_or(0);
        text.get(start..start + "colors: <#000000ff #000000ff #000000ff #000000ff>".len())
            .unwrap_or("")
            .to_owned()
    };
    assert_eq!(
        colors(&shades(BLACK, LineStyle::Inset)),
        "colors: <#545454ff #a8a8a8ff #a8a8a8ff #545454ff>"
    );
    let white = Color {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };
    assert_eq!(
        colors(&shades(white, LineStyle::Outset)),
        "colors: <#ffffffff #abababff #abababff #ffffffff>"
    );
    let orange = Color {
        r: 200,
        g: 100,
        b: 50,
        a: 255,
    };
    assert_eq!(
        colors(&shades(orange, LineStyle::Groove)),
        "colors: <#743a1dff #ff7f3fff #ff7f3fff #743a1dff>"
    );
    assert_eq!(
        colors(&shades(orange, LineStyle::Ridge)),
        "colors: <#ff7f3fff #743a1dff #743a1dff #ff7f3fff>"
    );
}
