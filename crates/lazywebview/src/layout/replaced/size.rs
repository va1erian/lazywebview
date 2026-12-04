//! The arithmetic of replaced sizing: CSS constraints and a natural size
//! in, a content-box size out. Pure functions, so the tables of §10.4 can
//! be tested without a document.

use crate::geom::{Rect, Size};
use crate::limits::{MAX_COORDINATE, MAX_IMAGE_DIMENSION, clamp_px};
use crate::style::computed::{LengthAuto, LengthPercentage, MaxSize};
use crate::style::{BoxSizing, ComputedStyle, ObjectFit};

/// What CSS 2.1 calls the default object size, for an image with no
/// natural width or height.
const DEFAULT_SIZE: Size = Size {
    width: 300.0,
    height: 150.0,
};

/// A natural size, either dimension possibly missing, and its ratio
/// (width / height).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Natural {
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub ratio: Option<f32>,
}

impl Natural {
    /// A size a host reported, each side clamped to
    /// `0..=MAX_IMAGE_DIMENSION`; it has a ratio when neither side is 0.
    pub fn of(size: Size) -> Natural {
        let side = |value: f32| clamp_px(value).clamp(0.0, MAX_IMAGE_DIMENSION);
        let (width, height) = (side(size.width), side(size.height));
        Natural {
            width: Some(width),
            height: Some(height),
            ratio: (width > 0.0 && height > 0.0).then(|| width / height),
        }
    }
}

/// The content-box constraints CSS puts on an image, in px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Constraints {
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub min_width: f32,
    pub max_width: f32,
    pub min_height: f32,
    pub max_height: f32,
}

impl Constraints {
    /// From `style` with `sizes` for its `width` and `height` (the computed
    /// ones, or an unloaded image's: `unloaded.rs`), percentages of `width`
    /// and of `height` (`None`: a percentage height is `auto`, §10.5), with
    /// the box's horizontal and vertical borders plus paddings `extras`
    /// taken off under `box-sizing: border-box`.
    pub fn of(
        style: &ComputedStyle,
        sizes: (LengthAuto, LengthAuto),
        width: f32,
        height: Option<f32>,
        extras: (f32, f32),
    ) -> Self {
        let content = |value: f32, extras: f32| match style.box_sizing {
            BoxSizing::ContentBox => clamp_px(value).max(0.0),
            BoxSizing::BorderBox => clamp_px(value - extras).max(0.0),
        };
        let horizontal = |length: LengthPercentage| Some(content(length.resolve(width), extras.0));
        let vertical = |length: LengthPercentage| {
            if length.is_absolute() {
                return Some(content(length.px, extras.1));
            }
            height.map(|base| content(length.resolve(base), extras.1))
        };
        let min_width = auto(style.min_width, horizontal).unwrap_or(0.0);
        let min_height = auto(style.min_height, vertical).unwrap_or(0.0);
        Constraints {
            width: auto(sizes.0, horizontal),
            height: auto(sizes.1, vertical),
            min_width,
            max_width: max(style.max_width, horizontal)
                .unwrap_or(MAX_COORDINATE)
                .max(min_width),
            min_height,
            max_height: max(style.max_height, vertical)
                .unwrap_or(MAX_COORDINATE)
                .max(min_height),
        }
    }

    // `min` then `max` rather than `clamp`, which panics when they cross.
    fn clamp_width(&self, width: f32) -> f32 {
        clamp_px(width).min(self.max_width).max(self.min_width)
    }

    fn clamp_height(&self, height: f32) -> f32 {
        clamp_px(height).min(self.max_height).max(self.min_height)
    }
}

fn auto(length: LengthAuto, side: impl Fn(LengthPercentage) -> Option<f32>) -> Option<f32> {
    match length {
        LengthAuto::Auto => None,
        LengthAuto::Length(length) => side(length),
    }
}

fn max(length: MaxSize, side: impl Fn(LengthPercentage) -> Option<f32>) -> Option<f32> {
    match length {
        MaxSize::None => None,
        MaxSize::Length(length) => side(length),
    }
}

/// The used content-box size (§10.3.2, §10.6.2, §10.4). A side `auto`
/// follows from the other through the ratio, else from the natural size,
/// else from the default object size; with both `auto` and a ratio, the
/// min/max constraints keep the proportion.
pub fn used_size(natural: Natural, c: &Constraints) -> Size {
    let (width, height) = match (c.width, c.height) {
        (Some(width), Some(height)) => (c.clamp_width(width), c.clamp_height(height)),
        (Some(width), None) => {
            let width = c.clamp_width(width);
            let height = match natural.ratio {
                Some(ratio) => width / ratio,
                None => natural.height.unwrap_or(DEFAULT_SIZE.height),
            };
            (width, c.clamp_height(height))
        }
        (None, Some(height)) => {
            let height = c.clamp_height(height);
            let width = match natural.ratio {
                Some(ratio) => height * ratio,
                None => natural.width.unwrap_or(DEFAULT_SIZE.width),
            };
            (c.clamp_width(width), height)
        }
        (None, None) => {
            let width = natural.width.unwrap_or(DEFAULT_SIZE.width);
            let height = natural.height.unwrap_or(DEFAULT_SIZE.height);
            match natural.ratio {
                Some(_) if width > 0.0 && height > 0.0 => keep_ratio(width, height, c),
                _ => (c.clamp_width(width), c.clamp_height(height)),
            }
        }
    };
    Size {
        width: clamp_px(width).max(0.0),
        height: clamp_px(height).max(0.0),
    }
}

/// §10.4's table: a positive `w` × `h` brought within the constraints,
/// keeping its proportion where they allow.
fn keep_ratio(w: f32, h: f32, c: &Constraints) -> (f32, f32) {
    let (min_w, max_w, min_h, max_h) = (c.min_width, c.max_width, c.min_height, c.max_height);
    match (w > max_w, w < min_w, h > max_h, h < min_h) {
        (true, _, true, _) if max_w / w <= max_h / h => (max_w, min_h.max(max_w * h / w)),
        (true, _, true, _) => (min_w.max(max_h * w / h), max_h),
        (_, true, _, true) if min_w / w <= min_h / h => (max_w.min(min_h * w / h), min_h),
        (_, true, _, true) => (min_w, max_h.min(min_w * h / w)),
        (_, true, true, _) => (min_w, max_h),
        (true, _, _, true) => (max_w, min_h),
        (true, ..) => (max_w, min_h.max(max_w * h / w)),
        (_, true, ..) => (min_w, max_h.min(min_w * h / w)),
        (.., true, _) => (min_w.max(max_h * w / h), max_h),
        (.., true) => (max_w.min(min_h * w / h), min_h),
        _ => (w, h),
    }
}

/// The rectangle an image of natural size `natural` is painted in, inside
/// the content box `content`, for `object-fit` (CSS Images 3 §5.5): `fill`
/// stretches it, `contain` and `cover` scale it in proportion to fit inside
/// or to cover, `none` keeps its size, `scale-down` is the smaller of
/// `none` and `contain`. Centred, `object-position`'s initial value. Paint
/// clips to the content box.
pub fn object_fit(fit: ObjectFit, content: Rect, natural: Size) -> Rect {
    let usable = natural.width > 0.0 && natural.height > 0.0;
    let size = match fit {
        _ if !usable => return content,
        ObjectFit::Fill => return content,
        ObjectFit::None => natural,
        ObjectFit::Contain | ObjectFit::Cover => scaled(fit, content, natural),
        ObjectFit::ScaleDown => {
            let contained = scaled(ObjectFit::Contain, content, natural);
            if contained.width < natural.width {
                contained
            } else {
                natural
            }
        }
    };
    Rect {
        x: clamp_px(content.x + (content.width - size.width) / 2.0),
        y: clamp_px(content.y + (content.height - size.height) / 2.0),
        width: clamp_px(size.width),
        height: clamp_px(size.height),
    }
}

fn scaled(fit: ObjectFit, content: Rect, natural: Size) -> Size {
    let x = content.width / natural.width;
    let y = content.height / natural.height;
    let scale = if fit == ObjectFit::Cover {
        x.max(y)
    } else {
        x.min(y)
    };
    Size {
        width: clamp_px(natural.width * scale),
        height: clamp_px(natural.height * scale),
    }
}
