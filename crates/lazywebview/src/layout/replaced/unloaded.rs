//! What an image the host has no size for is laid out as. Chrome decides it
//! by adjusting the image's style (Blink's
//! `HTMLImageFallbackHelper::AdjustHostStyle`), in this order:
//!
//! 1. In quirks mode a side the page left `auto` takes the other side's
//!    length, so `width="120"` alone is a 120 px square.
//! 2. The image is *sized* when both sides are lengths, or one is and its
//!    `width` and `height` attributes give a ratio (they map to
//!    `aspect-ratio`, which a stylesheet's `height: auto` does not undo).
//! 3. A sized image without alt text (`alt=""` or none), or any sized
//!    image in quirks mode, stays a replaced box of that size.
//! 4. Otherwise an inline one (`display: inline`, never a float) loses its
//!    `width` and `height`, and shows its alt text, or nothing for
//!    `alt=""`, or the 16 px icon without `alt`. Any other (block-level,
//!    inline-block, floated) keeps them.
//!
//! A sized image whose size comes from the ratio (one side `auto`) is laid
//! out as its fallback content: a block holding the icon in a 1 px border
//! and 1 px padding, 20 px high whatever the font, which also makes it the
//! box's minimum height and its baseline. Chrome leaves the icon out when a
//! side the page sets is under 18 px (Blink's `ImageSmallerThanAltImage`),
//! and the empty box then has its baseline at its content top
//! (`inline-images-unloaded-baseline`).
//!
//! `inline-images-unloaded`, `inline-images-unloaded-ratio` and
//! `inline-images-unloaded-quirks` pin each step.

use super::ICON;
use super::size::Natural;
use crate::dom::{Document, NodeId, QuirksMode, known};
use crate::geom::Size;
use crate::style::computed::LengthAuto;
use crate::style::{ComputedStyle, Display, attribute_ratio};

/// What shows in place of the image.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shown<'a> {
    /// The alt text, in a box the attributes' ratio may give a height.
    Alt { text: &'a str, ratio: Option<f32> },
    /// An empty box, sized as a replaced element with this natural size,
    /// and laid out as fallback content when that is what Chrome does.
    Box {
        natural: Natural,
        fallback: Option<Fallback>,
    },
}

/// The fallback content of a ratio-sized image (see the module comment).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fallback {
    pub icon: bool,
}

impl Fallback {
    /// The height of the content, and of the baseline under its top.
    pub fn height(self) -> f32 {
        if self.icon { FALLBACK_BOX } else { 0.0 }
    }
}

/// The icon in its 1 px border and 1 px padding.
const FALLBACK_BOX: f32 = ICON + 4.0;

/// Below this many px on a side the page sets, the fallback has no icon:
/// the icon and its top-left border and padding.
const ICON_ROOM: f32 = ICON + 2.0;

/// An unloaded image: what it shows, and the `width` and `height` it is
/// laid out with instead of its computed ones.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Unloaded<'a> {
    pub shown: Shown<'a>,
    pub width: LengthAuto,
    pub height: LengthAuto,
}

pub fn unloaded<'d>(document: &'d Document, node: NodeId, style: &ComputedStyle) -> Unloaded<'d> {
    let quirks = document.quirks_mode == QuirksMode::Quirks;
    let (mut width, mut height) = (style.width, style.height);
    if quirks {
        match (width, height) {
            (LengthAuto::Length(_), LengthAuto::Auto) => height = width,
            (LengthAuto::Auto, LengthAuto::Length(_)) => width = height,
            _ => {}
        }
    }
    let ratio = document
        .attribute(node, known::WIDTH)
        .zip(document.attribute(node, known::HEIGHT))
        .and_then(|(w, h)| attribute_ratio(w, h));
    let sized = match (width, height) {
        (LengthAuto::Length(_), LengthAuto::Length(_)) => true,
        (LengthAuto::Auto, LengthAuto::Auto) => false,
        _ => ratio.is_some(),
    };
    let alt = document
        .attribute(node, known::ALT)
        .filter(|alt| !alt.is_empty());
    if sized && (quirks || alt.is_none()) {
        // A side CSS leaves to the content takes the fallback box's: the
        // icon in its 1 px border and 1 px padding, proportioned by the
        // ratio if there is one (`inline-images-unloaded-ratio`).
        let side = FALLBACK_BOX;
        let by_ratio = !matches!(
            (width, height),
            (LengthAuto::Length(_), LengthAuto::Length(_))
        );
        let shown = Shown::Box {
            natural: Natural {
                width: Some(side),
                height: Some(ratio.map_or(side, |ratio| side / ratio)),
                ratio,
            },
            fallback: by_ratio.then(|| Fallback {
                icon: !is_under(width, ICON_ROOM) && !is_under(height, ICON_ROOM),
            }),
        };
        return Unloaded {
            shown,
            width,
            height,
        };
    }
    if style.display == Display::Inline {
        (width, height) = (LengthAuto::Auto, LengthAuto::Auto);
    }
    let shown = match alt {
        Some(text) => Shown::Alt { text, ratio },
        None if document.attribute(node, known::ALT).is_some() => stand_in(0.0),
        None => stand_in(ICON),
    };
    Unloaded {
        shown,
        width,
        height,
    }
}

/// Whether `length` is an absolute length under `px`: a percentage or
/// `auto` is not.
fn is_under(length: LengthAuto, px: f32) -> bool {
    matches!(length, LengthAuto::Length(l) if l.is_absolute() && l.px < px)
}

/// The square that stands for the image: the broken-image icon, or nothing
/// for `alt=""`. It keeps no proportions: a `width` alone does not scale
/// its height.
fn stand_in(side: f32) -> Shown<'static> {
    Shown::Box {
        natural: Natural {
            ratio: None,
            ..Natural::of(Size {
                width: side,
                height: side,
            })
        },
        fallback: None,
    }
}
