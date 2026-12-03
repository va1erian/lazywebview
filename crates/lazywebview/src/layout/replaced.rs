//! Replaced elements (track C1): `<img>` sized from its `width`/`height`
//! attributes, CSS sizes and the natural size the host reports through
//! [`Host::image_size`](crate::Host::image_size) (clamped to
//! [`MAX_IMAGE_DIMENSION`](crate::limits::MAX_IMAGE_DIMENSION)), aspect
//! ratio, `max-width: 100%`, `object-fit`; and the box an image gets while
//! its size is unknown (`inline-images-unloaded`).
//!
//! Until C1 lands, every replaced box is zero-size.

use super::context::{IntrinsicWidths, Laid, LayoutContext, Space};
use super::placeholder;
use super::tree::BoxId;

pub fn intrinsic_widths(cx: &mut LayoutContext<'_>, id: BoxId) -> IntrinsicWidths {
    let _ = (cx, id);
    IntrinsicWidths::default()
}

pub fn layout(cx: &mut LayoutContext<'_>, id: BoxId, space: Space) -> Laid {
    let _ = space;
    placeholder::empty(cx, id)
}
