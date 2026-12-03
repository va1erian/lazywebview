//! Backgrounds (CSS Backgrounds 3 §3): colour, then the image or gradient.
//!
//! A background is painted into the border box (`background-clip:
//! border-box`, the initial value) and positioned against the padding box
//! (`background-origin: padding-box`).

use super::gradient::{self, LengthBases};
use super::painter::{Painter, alpha_of, faded};
use crate::display_list::Item;
use crate::geom::{Point, Radii, Rect, Size};
use crate::style::computed::{LengthAuto, LengthPercentage};
use crate::style::computed::BackgroundSize;
use crate::style::{BackgroundImage, ComputedStyle};

/// The most tiles a host is asked to draw along one axis, whatever size the
/// page gave the tile: a 1 px tile over a 16 million px box would otherwise
/// be sixteen million draw calls.
const MAX_TILES_PER_AXIS: f32 = 4096.0;

/// Where a background goes: `positioned` is the box it is laid out in and
/// `painted` the area it fills, which is the border box except for the
/// background propagated to the canvas.
#[derive(Debug, Clone, Copy)]
pub(super) struct Area {
    pub positioned: Rect,
    pub painted: Rect,
    pub radii: Radii,
}

/// Paints `style`'s background colour and image in `area`.
pub(super) fn paint(painter: &mut Painter<'_>, style: &ComputedStyle, area: Area, opacity: f32) {
    let color = faded(style.background_color, opacity);
    if color.a > 0 {
        painter.push(Item::Rect {
            rect: area.painted,
            radii: area.radii,
            color,
        });
    }
    let Some(layer) = style
        .background_image
        .and_then(|id| painter.resources.background(id))
        .cloned()
    else {
        return;
    };
    match layer {
        BackgroundImage::Url(url) => paint_image(painter, style, area, opacity, &url),
        BackgroundImage::LinearGradient(gradient) => {
            paint_gradient(painter, style, area, opacity, &gradient);
        }
    }
}

/// Whether the tile's size depends on the image's own: the page must then be
/// painted again when the host learns it, which is what `affects_layout`
/// tells a host to do.
fn needs_natural_size(size: BackgroundSize) -> bool {
    match size {
        BackgroundSize::Auto | BackgroundSize::Cover | BackgroundSize::Contain => true,
        BackgroundSize::Explicit(width, height) => {
            width == LengthAuto::Auto || height == LengthAuto::Auto
        }
    }
}

fn paint_image(
    painter: &mut Painter<'_>,
    style: &ComputedStyle,
    area: Area,
    opacity: f32,
    url: &str,
) {
    let depends = needs_natural_size(style.background_size);
    let image = painter.list.image(url, depends);
    let natural = painter.resources.natural_size(url);
    let Some(tile) = tile_size(style.background_size, area.positioned, natural) else {
        return;
    };
    let repeat = (style.background_repeat[0], style.background_repeat[1]);
    let tile = Size {
        width: floor_tile(tile.width, area.painted.width, repeat.0),
        height: floor_tile(tile.height, area.painted.height, repeat.1),
    };
    let origin = tile_origin(style, area, tile, repeat);
    painter.push(Item::Tiles {
        image,
        area: area.painted,
        radii: area.radii,
        origin,
        tile,
        repeat,
        alpha: alpha_of(opacity),
    });
}

/// The size one tile is drawn at, or `None` if the image has no size yet
/// and the style wants it (`auto`, `cover`, `contain`).
fn tile_size(size: BackgroundSize, positioned: Rect, natural: Option<Size>) -> Option<Size> {
    let positioned_size = Size {
        width: positioned.width,
        height: positioned.height,
    };
    match size {
        BackgroundSize::Auto => natural,
        BackgroundSize::Cover => fitted(natural?, positioned_size, f32::max),
        BackgroundSize::Contain => fitted(natural?, positioned_size, f32::min),
        BackgroundSize::Explicit(width, height) => {
            let width = length(width, positioned.width);
            let height = length(height, positioned.height);
            match (width, height, natural) {
                (Some(width), Some(height), _) => Some(Size { width, height }),
                (Some(width), None, Some(natural)) => Some(Size {
                    width,
                    height: scale_to(width, natural.width, natural.height),
                }),
                (None, Some(height), Some(natural)) => Some(Size {
                    width: scale_to(height, natural.height, natural.width),
                    height,
                }),
                (None, None, natural) => natural,
                _ => None,
            }
        }
    }
}

fn length(value: LengthAuto, base: f32) -> Option<f32> {
    match value {
        LengthAuto::Auto => None,
        LengthAuto::Length(length) => Some(length.resolve(base).max(0.0)),
    }
}

/// `other` scaled as `along` is to `reference`.
fn scale_to(along: f32, reference: f32, other: f32) -> f32 {
    if reference > 0.0 {
        along * other / reference
    } else {
        0.0
    }
}

/// `natural` scaled, keeping its proportions, by the larger (`cover`) or
/// smaller (`contain`) of the factors that make each side match `bounds`.
fn fitted(natural: Size, bounds: Size, pick: fn(f32, f32) -> f32) -> Option<Size> {
    if natural.width <= 0.0 || natural.height <= 0.0 {
        return None;
    }
    let scale = pick(bounds.width / natural.width, bounds.height / natural.height);
    Some(Size {
        width: natural.width * scale,
        height: natural.height * scale,
    })
}

/// A tile no smaller than keeps a host's loop bounded; a side that is not
/// positive stays so and the image is not drawn (the item is dropped).
fn floor_tile(tile: f32, painted: f32, repeats: bool) -> f32 {
    if !repeats || tile <= 0.0 {
        return tile;
    }
    tile.max(1.0).max(painted / MAX_TILES_PER_AXIS)
}

/// Where the first tile's top-left is. On an axis that repeats it is moved
/// back by whole tiles to the last one that starts at or before the painted
/// area, so the host's loop begins at the area's edge.
fn tile_origin(style: &ComputedStyle, area: Area, tile: Size, repeat: (bool, bool)) -> Point {
    let position = |at: LengthPercentage, free: f32| at.px + at.percent * free / 100.0;
    let mut origin = Point {
        x: area.positioned.x + position(style.background_position[0], area.positioned.width - tile.width),
        y: area.positioned.y + position(style.background_position[1], area.positioned.height - tile.height),
    };
    if repeat.0 {
        origin.x = back_to(origin.x, tile.width, area.painted.x);
    }
    if repeat.1 {
        origin.y = back_to(origin.y, tile.height, area.painted.y);
    }
    origin
}

fn back_to(origin: f32, tile: f32, start: f32) -> f32 {
    if tile <= 0.0 {
        return origin;
    }
    origin - ((origin - start) / tile).floor() * tile
}

fn paint_gradient(
    painter: &mut Painter<'_>,
    style: &ComputedStyle,
    area: Area,
    opacity: f32,
    gradient: &crate::css::value::Gradient,
) {
    let scene = painter.scene;
    let bases = LengthBases {
        font_size: style.inherited.font_size,
        root_font_size: scene.root_font_size(),
        viewport: scene.viewport,
    };
    let positioned_size = Size {
        width: area.positioned.width,
        height: area.positioned.height,
    };
    let rect = gradient_rect(style, area, positioned_size);
    let size = Size {
        width: rect.width,
        height: rect.height,
    };
    let Some(stops) = gradient::resolve_stops(gradient, size, bases, opacity) else {
        return;
    };
    painter.push(Item::Gradient {
        rect,
        radii: area.radii,
        angle: gradient.angle,
        stops,
    });
}

/// The rectangle the gradient is stretched over. A gradient has no natural
/// size, so `auto` is the whole area. One that is sized and not repeated
/// (a stripe: `linear-gradient(...) no-repeat 0 0 / 100% 4px`) is drawn
/// over its tile, cut to the painted area; a repeated one is drawn once over
/// the area, because [`Item::Gradient`] cannot tile.
fn gradient_rect(style: &ComputedStyle, area: Area, positioned: Size) -> Rect {
    let repeat = (style.background_repeat[0], style.background_repeat[1]);
    let tile = match style.background_size {
        BackgroundSize::Explicit(width, height) if !repeat.0 && !repeat.1 => Size {
            width: length(width, positioned.width).unwrap_or(positioned.width),
            height: length(height, positioned.height).unwrap_or(positioned.height),
        },
        _ => return area.painted,
    };
    let origin = tile_origin(style, area, tile, repeat);
    intersection(
        Rect {
            x: origin.x,
            y: origin.y,
            width: tile.width,
            height: tile.height,
        },
        area.painted,
    )
}

fn intersection(a: Rect, b: Rect) -> Rect {
    let left = a.x.max(b.x);
    let top = a.y.max(b.y);
    let right = (a.x + a.width).min(b.x + b.width);
    let bottom = (a.y + a.height).min(b.y + b.height);
    Rect {
        x: left,
        y: top,
        width: (right - left).max(0.0),
        height: (bottom - top).max(0.0),
    }
}
