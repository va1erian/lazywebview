//! An unloaded image shown as its alt text, the way Chrome's fallback
//! content is (`inline-images-alt-wrap`): a block container holding the
//! 16 px broken-image icon floated left and the alt text as inline
//! content, which wraps under the icon. An inline image is as wide as that
//! content fits (shrink to fit), a block-level one as a block.
//!
//! The text is laid out by inline layout, which takes the alt text as the
//! content of the image's box; the icon draws nothing.

use super::ICON;
use crate::geom::{Point, Size};
use crate::layout::context::{Baselines, IntrinsicWidths, LayoutContext};
use crate::layout::float::FloatContext;
use crate::layout::fragment::Child;
use crate::layout::inline::{self, Lines};
use crate::layout::tree::BoxId;
use crate::limits::clamp_px;
use crate::style::Float;

/// The alt text laid out in a content box `width` wide.
pub struct Laid {
    /// Its content height: the lines, and at least the icon.
    pub height: f32,
    pub baselines: Option<Baselines>,
    /// The text's line fragments, offsets from the content box.
    pub kids: Vec<Child>,
}

/// The min- and max-content widths of image `id`'s alt content: the
/// icon beside the text unwrapped, and the icon or the widest word.
pub fn widths(cx: &mut LayoutContext<'_>, id: BoxId) -> IntrinsicWidths {
    let text = inline::intrinsic_widths(cx, id);
    IntrinsicWidths {
        min: text.min.max(ICON),
        max: clamp_px(text.max + ICON),
    }
}

/// Lays the alt text of image `id` out in a content box `width` wide.
pub fn layout(cx: &mut LayoutContext<'_>, id: BoxId, width: f32) -> Laid {
    let mut floats = FloatContext::new(width);
    let icon = Size {
        width: ICON,
        height: ICON,
    };
    floats.place(Float::Left, icon, 0.0);
    let mut kids = Vec::new();
    let lines = Lines {
        container: id,
        width,
        origin: Point::default(),
        containing_height: None,
        hold: false,
        floats: &mut floats,
    };
    let laid = inline::layout(cx, lines, &mut kids);
    Laid {
        height: laid.height.max(floats.bottom()),
        baselines: laid.baselines,
        kids,
    }
}
