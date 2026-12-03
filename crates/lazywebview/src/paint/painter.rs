//! What the painting passes write through: the display list, with every item
//! made safe on the way in.
//!
//! Every coordinate here came from a page, so the one place items enter the
//! list ([`Painter::push`]) makes each finite, bounded and non-negative in
//! size, and drops an item that would draw nothing. The passes can then
//! compute freely and never emit a NaN, an infinity or a negative size.

use super::scene::Scene;
use crate::display_list::{DisplayListBuilder, Item};
use crate::geom::{Color, Edges, Radii, Rect, Size};
use crate::limits::clamp_px;
use crate::style::BackgroundImage;
use crate::style::BackgroundId;

/// What painting needs that is not in the fragment tree or the styles.
pub(crate) trait Resources {
    /// The `background-image` layer `id` names.
    fn background(&self, id: BackgroundId) -> Option<&BackgroundImage>;

    /// The natural size of the image at `url`, if the host knows it yet.
    fn natural_size(&mut self, url: &str) -> Option<Size>;
}

pub(super) struct Painter<'a> {
    pub scene: &'a Scene<'a>,
    pub resources: &'a mut dyn Resources,
    pub list: DisplayListBuilder,
    /// Per node: the index of its [`Item::Text`], for the reading order.
    pub text_items: Vec<Option<u32>>,
}

impl<'a> Painter<'a> {
    pub fn new(
        scene: &'a Scene<'a>,
        resources: &'a mut dyn Resources,
        list: DisplayListBuilder,
    ) -> Self {
        Painter {
            scene,
            resources,
            list,
            text_items: vec![None; scene.nodes.len()],
        }
    }

    /// Appends an item, made safe; `None` if it would draw nothing.
    pub fn push(&mut self, item: Item) -> Option<u32> {
        let item = sanitize(item)?;
        Some(self.list.push(item))
    }
}

/// `color` with its alpha scaled by `opacity` (0 to 1).
pub(super) fn faded(color: Color, opacity: f32) -> Color {
    Color {
        a: (f32::from(color.a) * opacity).round().clamp(0.0, 255.0) as u8,
        ..color
    }
}

/// `opacity` as an image alpha.
pub(super) fn alpha_of(opacity: f32) -> u8 {
    (opacity * 255.0).round().clamp(0.0, 255.0) as u8
}

fn clean(rect: Rect) -> Option<Rect> {
    let rect = Rect {
        x: clamp_px(rect.x),
        y: clamp_px(rect.y),
        width: clamp_px(rect.width),
        height: clamp_px(rect.height),
    };
    (rect.width > 0.0 && rect.height > 0.0).then_some(rect)
}

fn clean_length(length: f32) -> f32 {
    clamp_px(length).max(0.0)
}

fn clean_radii(radii: Radii) -> Radii {
    radii.map(|corner| Size {
        width: clean_length(corner.width),
        height: clean_length(corner.height),
    })
}

fn clean_edges(edges: Edges<f32>) -> Edges<f32> {
    Edges {
        top: clean_length(edges.top),
        right: clean_length(edges.right),
        bottom: clean_length(edges.bottom),
        left: clean_length(edges.left),
    }
}

fn finite(value: f32) -> f32 {
    if value.is_finite() { value } else { 0.0 }
}

fn sanitize(item: Item) -> Option<Item> {
    Some(match item {
        Item::Rect {
            rect,
            radii,
            color,
        } => Item::Rect {
            rect: clean(rect)?,
            radii: clean_radii(radii),
            color,
        },
        Item::Border {
            rect,
            radii,
            widths,
            colors,
            styles,
        } => Item::Border {
            rect: clean(rect)?,
            radii: clean_radii(radii),
            widths: clean_edges(widths),
            colors,
            styles,
        },
        Item::Text {
            rect,
            baseline,
            font,
            size,
            color,
            letter_spacing,
            word_spacing,
            text,
        } => Item::Text {
            rect: clean(rect)?,
            baseline: clamp_px(baseline),
            font,
            size: clean_length(size),
            color,
            letter_spacing: clamp_px(letter_spacing),
            word_spacing: clamp_px(word_spacing),
            text,
        },
        Item::Image {
            image,
            dest,
            radii,
            alpha,
        } => Item::Image {
            image,
            dest: clean(dest)?,
            radii: clean_radii(radii),
            alpha,
        },
        Item::Tiles {
            image,
            area,
            radii,
            origin,
            tile,
            repeat,
            alpha,
        } => Item::Tiles {
            image,
            area: clean(area)?,
            radii: clean_radii(radii),
            origin: crate::geom::Point {
                x: clamp_px(origin.x),
                y: clamp_px(origin.y),
            },
            tile: Size {
                width: clean_length(tile.width),
                height: clean_length(tile.height),
            },
            repeat,
            alpha,
        },
        Item::Gradient {
            rect,
            radii,
            angle,
            stops,
        } => Item::Gradient {
            rect: clean(rect)?,
            radii: clean_radii(radii),
            angle: finite(angle),
            stops,
        },
        Item::PushClip { rect, radii } => Item::PushClip {
            rect: clean(rect)?,
            radii: clean_radii(radii),
        },
        Item::PopClip => Item::PopClip,
    })
}
