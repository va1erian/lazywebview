//! The engine's output: a flat list of drawing commands in paint order.
//!
//! It names nothing from any toolkit. A backend replays it onto whatever it
//! draws with (Direct2D through win32ui, an xui `Canvas`, a software
//! rasteriser), culling by [`DisplayList::visible`] while scrolling.
//!
//! There are no opacity groups: neither win32ui's nor xui's canvas has
//! layers, so `opacity` is folded into each colour and image alpha.

use std::ops::Range;

use crate::geom::{Color, Edges, Point, Radii, Rect, Size};
use crate::host::FontId;

/// How one side of a border is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BorderStyle {
    #[default]
    None,
    Solid,
    Dashed,
    Dotted,
    Double,
}

/// One drawing command.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// A filled (rounded) rectangle: backgrounds, rules, underlines.
    Rect {
        rect: Rect,
        radii: Radii,
        color: Color,
    },
    /// A border just inside `rect`.
    Border {
        rect: Rect,
        radii: Radii,
        widths: Edges<f32>,
        colors: Edges<Color>,
        styles: Edges<BorderStyle>,
    },
    /// One line's worth of text in one face and colour. `origin` is the left
    /// end of the baseline; `width` is what the host measured for it.
    Text {
        origin: Point,
        width: f32,
        font: FontId,
        size: f32,
        color: Color,
        text: Range<u32>,
    },
    /// An image stretched over `dest`, clipped to `radii`.
    Image {
        image: u32,
        dest: Rect,
        radii: Radii,
        alpha: u8,
    },
    /// A background image: tiles of size `tile`, the first at `origin`,
    /// repeated along the axes `repeat` names, clipped to `area`.
    Tiles {
        image: u32,
        area: Rect,
        radii: Radii,
        origin: Point,
        tile: Size,
        repeat: (bool, bool),
        alpha: u8,
    },
    /// A linear gradient over `rect` along `angle` (CSS degrees: 0 is up,
    /// 90 is right); stops are (offset 0..=1, colour).
    Gradient {
        rect: Rect,
        radii: Radii,
        angle: f32,
        stops: Vec<(f32, Color)>,
    },
    /// Clips everything up to the matching [`Item::PopClip`].
    PushClip {
        rect: Rect,
        radii: Radii,
    },
    PopClip,
}

/// A clickable region.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub rect: Rect,
    /// The `href`, as a range of [`DisplayList::text`].
    pub href: Range<u32>,
}

/// A laid-out page, ready to paint.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DisplayList {
    /// The page's size; the height is what a host scrolls over.
    pub size: Size,
    pub items: Vec<Item>,
    /// Every string the items and links refer to, back to back.
    pub text: String,
    /// The URL of each image, indexed by `Item::Image::image`.
    pub images: Vec<String>,
    pub links: Vec<Link>,
}

impl DisplayList {
    /// The items a viewport showing `top..bottom` has to replay. Never fewer
    /// than needed; clip pushes and pops inside it are always balanced.
    pub fn visible(&self, _top: f32, _bottom: f32) -> &[Item] {
        &self.items
    }
}
