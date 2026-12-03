//! Backgrounds: colour, the canvas, tiles, gradients.

use super::support::{TestPage, at, edges, lines};
use crate::css::value::{Gradient, SpecifiedLength};
use crate::display_list::Item;
use crate::geom::Color;
use crate::layout::fragment::BoxEdges;
use crate::style::BackgroundImage;
use crate::style::computed::{BackgroundSize, LengthAuto, LengthPercentage};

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

fn length(px: f32) -> LengthAuto {
    LengthAuto::Length(LengthPercentage::px(px))
}

fn percent(value: f32) -> LengthPercentage {
    LengthPercentage {
        px: 0.0,
        percent: value,
    }
}

/// A box of `size` in a plain root, so that it is not the canvas's source.
fn boxed_in_root(
    page: &mut TestPage,
    style: crate::style::StyleId,
    size: (f32, f32),
) -> crate::layout::fragment::FragmentId {
    let plain = page.style(|_| {});
    let child = page.boxed(None, style, size, &[]);
    page.boxed(None, plain, size, &[at(0.0, 0.0, child)])
}

fn url(page: &mut TestPage, url: &str) -> crate::style::BackgroundId {
    page.background(BackgroundImage::Url(url.into()))
}

#[test]
fn a_tiled_background_with_position_size_and_rounded_clip() {
    let mut page = TestPage::new();
    let image = url(&mut page, "tile.png");
    let style = page.style(|s| {
        s.background_image = Some(image);
        s.background_size = BackgroundSize::Explicit(length(20.0), length(20.0));
        s.background_repeat = [true, false];
        s.background_position = [LengthPercentage::ZERO, LengthPercentage::px(10.0)];
        s.border_radius = [[LengthPercentage::px(12.0); 2]; 4];
    });
    let border = BoxEdges {
        border: edges(4.0),
        ..BoxEdges::default()
    };
    let tiled = page.boxed_with(None, style, (200.0, 60.0), border, &[]);
    let plain = page.style(|_| {});
    let root = page.boxed(None, plain, (200.0, 60.0), &[at(0.0, 0.0, tiled)]);
    // Positioned in the padding box (4, 4): the first tile starts at x = 4
    // and y = 4 + 10. Repeating along x, the first tile the host draws is
    // the one starting at -16, the last one at or before the area's edge.
    // Painted over the whole border box, clipped to its radii. The size is
    // given in both axes, so the image's own size cannot change the list.
    assert_eq!(
        page.render(root),
        lines(&[
            "size 800 600",
            "Tiles { image: 0, area: [0 0 200 60], radii: [12x12, 12x12, 12x12, 12x12], \
             origin: (-16,14), tile: 20x20, repeat: (true, false), alpha: 255 }",
            "image tile.png",
        ])
    );
}

#[test]
fn contain_and_cover_follow_the_natural_size_and_want_a_repaint_when_it_arrives() {
    let mut page = TestPage::new();
    page.natural_size("photo.png", 100.0, 50.0);
    let image = url(&mut page, "photo.png");
    let style = |page: &mut TestPage, size| {
        page.style(|s| {
            s.background_image = Some(image);
            s.background_size = size;
            s.background_repeat = [false, false];
            s.background_position = [percent(50.0), percent(50.0)];
        })
    };
    let contain = style(&mut page, BackgroundSize::Contain);
    let cover = style(&mut page, BackgroundSize::Cover);
    let a = page.boxed(None, contain, (200.0, 200.0), &[]);
    let b = page.boxed(None, cover, (200.0, 200.0), &[]);
    let plain = page.style(|_| {});
    let root = page.boxed(
        None,
        plain,
        (200.0, 400.0),
        &[at(0.0, 0.0, a), at(0.0, 200.0, b)],
    );
    // 100 x 50 in a 200 x 200 box: contain scales by 2 (200 x 100, centred
    // at y = 50), cover by 4 (400 x 200, centred at x = -100).
    assert_eq!(
        page.render(root),
        lines(&[
            "size 800 600",
            "Tiles { image: 0, area: [0 0 200 200], radii: [0x0, 0x0, 0x0, 0x0], origin: (0,50), \
             tile: 200x100, repeat: (false, false), alpha: 255 }",
            "Tiles { image: 0, area: [0 200 200 200], radii: [0x0, 0x0, 0x0, 0x0], origin: (-100,200), \
             tile: 400x200, repeat: (false, false), alpha: 255 }",
            "image photo.png relayout",
        ])
    );
}

#[test]
fn an_image_of_unknown_size_draws_no_tiles_but_is_still_listed() {
    let mut page = TestPage::new();
    let image = url(&mut page, "late.png");
    let style = page.style(|s| s.background_image = Some(image));
    let root = boxed_in_root(&mut page, style, (50.0, 50.0));
    assert_eq!(
        page.render(root),
        lines(&["size 800 600", "image late.png relayout"])
    );
}

#[test]
fn a_tile_cannot_be_so_small_that_a_host_loops_for_ever() {
    let mut page = TestPage::new();
    let image = url(&mut page, "dot.png");
    let style = page.style(|s| {
        s.background_image = Some(image);
        s.background_size = BackgroundSize::Explicit(length(0.001), length(0.001));
    });
    let root = boxed_in_root(&mut page, style, (200.0, 100.0));
    let list = page.list(root);
    let Some(Item::Tiles { tile, .. }) = list.items().first() else {
        panic!("no tiles in {:?}", list.items());
    };
    assert!(tile.width >= 1.0 && tile.height >= 1.0, "{tile:?}");
}

#[test]
fn the_background_image_alpha_follows_opacity() {
    let mut page = TestPage::new();
    let image = url(&mut page, "x.png");
    let style = page.style(|s| {
        s.opacity = 0.5;
        s.background_image = Some(image);
        s.background_size = BackgroundSize::Explicit(length(10.0), length(10.0));
        s.background_repeat = [false, false];
    });
    let root = boxed_in_root(&mut page, style, (50.0, 50.0));
    assert_eq!(
        page.render(root),
        lines(&[
            "size 800 600",
            "Tiles { image: 0, area: [0 0 50 50], radii: [0x0, 0x0, 0x0, 0x0], origin: (0,0), \
             tile: 10x10, repeat: (false, false), alpha: 128 }",
            "image x.png",
        ])
    );
}

fn gradient(angle: f32, stops: &[(Color, Option<SpecifiedLength>)]) -> BackgroundImage {
    BackgroundImage::LinearGradient(Gradient {
        angle,
        stops: stops.to_vec(),
    })
}

#[test]
fn a_gradient_with_rounded_corners() {
    let mut page = TestPage::new();
    let id = page.background(gradient(90.0, &[(RED, None), (BLUE, None)]));
    let style = page.style(|s| {
        s.background_image = Some(id);
        s.border_radius = [
            [LengthPercentage::px(20.0); 2],
            [LengthPercentage::ZERO; 2],
            [LengthPercentage::px(20.0); 2],
            [LengthPercentage::ZERO; 2],
        ];
    });
    let plain = page.style(|_| {});
    let child = page.boxed(None, style, (200.0, 40.0), &[]);
    let root = page.boxed(None, plain, (200.0, 40.0), &[at(0.0, 0.0, child)]);
    assert_eq!(
        page.render(root),
        lines(&[
            "size 800 600",
            "Gradient { rect: [0 0 200 40], radii: [20x20, 0x0, 20x20, 0x0], angle: 90, \
             stops: [(0, #ff0000ff), (1, #0000ffff)] }",
        ])
    );
}

fn offsets(
    page: &mut TestPage,
    angle: f32,
    size: (f32, f32),
    stops: &[(Color, Option<SpecifiedLength>)],
) -> Vec<(f32, Color)> {
    let id = page.background(gradient(angle, stops));
    let style = page.style(|s| s.background_image = Some(id));
    let root = boxed_in_root(page, style, size);
    match page.list(root).items() {
        [Item::Gradient { stops, .. }] => stops.clone(),
        other => panic!("not one gradient: {other:?}"),
    }
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

#[test]
fn gradient_stops_take_lengths_fill_in_missing_ones_and_never_go_back() {
    let mut page = TestPage::new();
    let at_px = |px: f32| {
        Some(SpecifiedLength {
            px,
            ..SpecifiedLength::default()
        })
    };
    let at_percent = |percent: f32| {
        Some(SpecifiedLength {
            percent,
            ..SpecifiedLength::default()
        })
    };
    // 90 degrees over 200 px: the line is 200 long. 10 px is 5%; the middle
    // stop has no position and sits halfway between 5% and 50%.
    let stops = offsets(
        &mut page,
        90.0,
        (200.0, 40.0),
        &[(RED, at_px(10.0)), (GREEN, None), (BLUE, at_percent(50.0))],
    );
    assert_eq!(stops.len(), 3);
    assert!(
        close(stops[0].0, 0.05) && close(stops[1].0, 0.275) && close(stops[2].0, 0.5),
        "{stops:?}"
    );
    // A stop before an earlier one is raised to it.
    let mut page = TestPage::new();
    let stops = offsets(
        &mut page,
        90.0,
        (200.0, 40.0),
        &[
            (RED, at_percent(60.0)),
            (GREEN, at_percent(20.0)),
            (BLUE, None),
        ],
    );
    assert!(
        close(stops[0].0, 0.6) && close(stops[1].0, 0.6) && close(stops[2].0, 1.0),
        "{stops:?}"
    );
}

#[test]
fn gradient_stops_outside_the_box_are_cut_with_the_colour_at_the_cut() {
    let mut page = TestPage::new();
    let at_percent = |percent: f32| {
        Some(SpecifiedLength {
            percent,
            ..SpecifiedLength::default()
        })
    };
    // Red at -50% to blue at 50% shows only the second half: purple to blue.
    let stops = offsets(
        &mut page,
        90.0,
        (200.0, 40.0),
        &[(RED, at_percent(-50.0)), (BLUE, at_percent(50.0))],
    );
    assert_eq!(stops.len(), 2);
    assert!(
        close(stops[0].0, 0.0) && close(stops[1].0, 0.5),
        "{stops:?}"
    );
    assert_eq!(
        stops[0].1,
        Color {
            r: 128,
            g: 0,
            b: 128,
            a: 255
        }
    );
    assert_eq!(stops[1].1, BLUE);
}

#[test]
fn a_gradient_stripe_is_drawn_over_its_own_tile() {
    let mut page = TestPage::new();
    let id = page.background(gradient(180.0, &[(RED, None), (BLUE, None)]));
    let style = page.style(|s| {
        s.background_image = Some(id);
        s.background_repeat = [false, false];
        s.background_size =
            BackgroundSize::Explicit(LengthAuto::Length(percent(100.0)), length(4.0));
    });
    let root = boxed_in_root(&mut page, style, (200.0, 40.0));
    let list = page.list(root);
    let Some(Item::Gradient { rect, .. }) = list.items().first() else {
        panic!("no gradient in {:?}", list.items());
    };
    assert_eq!(
        (rect.x, rect.y, rect.width, rect.height),
        (0.0, 0.0, 200.0, 4.0)
    );
}

#[test]
fn the_body_background_fills_the_canvas_and_the_body_does_not_paint_it_twice() {
    let mut page = TestPage::new();
    let plain = page.style(|_| {});
    let green = page.style(|s| s.background_color = GREEN);
    let body = page.boxed(Some(page.body), green, (300.0, 100.0), &[]);
    let html = page.boxed(
        Some(page.html),
        plain,
        (300.0, 100.0),
        &[at(0.0, 0.0, body)],
    );
    assert_eq!(
        page.render(html),
        lines(&[
            "size 800 600",
            "Rect { rect: [0 0 800 600], radii: [0x0, 0x0, 0x0, 0x0], color: #008000ff }",
        ])
    );
}

#[test]
fn the_root_background_wins_and_the_body_then_paints_its_own() {
    let mut page = TestPage::new();
    let red = page.style(|s| s.background_color = RED);
    let green = page.style(|s| s.background_color = GREEN);
    let body = page.boxed(Some(page.body), green, (300.0, 100.0), &[]);
    let html = page.boxed(Some(page.html), red, (300.0, 100.0), &[at(0.0, 0.0, body)]);
    assert_eq!(
        page.render(html),
        lines(&[
            "size 800 600",
            "Rect { rect: [0 0 800 600], radii: [0x0, 0x0, 0x0, 0x0], color: #ff0000ff }",
            "Rect { rect: [0 0 300 100], radii: [0x0, 0x0, 0x0, 0x0], color: #008000ff }",
        ])
    );
}

#[test]
fn a_zero_sized_tile_is_not_drawn() {
    let mut page = TestPage::new();
    let image = url(&mut page, "z.png");
    let style = page.style(|s| {
        s.background_image = Some(image);
        s.background_size = BackgroundSize::Explicit(length(0.0), length(10.0));
    });
    let root = boxed_in_root(&mut page, style, (50.0, 50.0));
    assert!(page.list(root).items().is_empty());
}
