//! `text-overflow: ellipsis` (CSS Overflow 3 §3.2) on a line wider than
//! its box, left to right only. Chrome keeps every text fragment of the
//! line at its full width (`getClientRects` reports them), hides the glyphs
//! past the ellipsis, reports the visible part of the text it cuts as a
//! second rectangle, and draws `…` in the container's font after it
//! (`inline-text-overflow-ellipsis`).
//!
//! So a cut or hidden run becomes a text fragment with no text at its full
//! width (paint draws nothing for it, the dump reports its rectangle), the
//! visible glyphs of the cut run a fragment of their own, and the `…` a
//! fragment without a node.

use super::emit::{Parts, child, is_separator, text_fragment};
use super::items::{Face, Item};
use super::pieces::{Measure, Spacing, advance};
use crate::geom::{Point, Size};
use crate::layout::context::LayoutContext;
use crate::layout::fragment::{Child, FragmentKind};
use crate::limits::clamp_px;
use crate::style::{ComputedStyle, Overflow, TextOverflow};

const ELLIPSIS: &str = "\u{2026}";

/// Slack for comparing positions summed from f32 advances.
const EPSILON: f32 = 0.01;

/// The ellipsis of a container whose style asks for one: its face and
/// advance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ellipsis {
    face: Face,
    width: f32,
}

impl Ellipsis {
    pub fn of(cx: &mut LayoutContext<'_>, style: &ComputedStyle, face: Face) -> Option<Ellipsis> {
        let clips = style.overflow_x != Overflow::Visible;
        (clips && style.text_overflow == TextOverflow::Ellipsis).then(|| Ellipsis {
            face,
            width: advance(cx.host, &face, Spacing::of(style), ELLIPSIS),
        })
    }

    /// The cut of a line whose content is `content` wide in a box `width`
    /// wide, if it overflows; `top` is where the `…` goes, from the line's.
    pub fn cut(self, content: f32, width: f32, top: f32) -> Option<Cut> {
        (content > width + EPSILON).then(|| Cut {
            ellipsis: self,
            edge: clamp_px(width - self.width),
            top,
            drawn: false,
        })
    }
}

/// One overflowing line's cut.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cut {
    ellipsis: Ellipsis,
    /// Glyphs that end past this, from the line's left, are hidden.
    edge: f32,
    top: f32,
    drawn: bool,
}

/// A run of text on a cut line, from the line's left.
pub struct Run<'a> {
    pub item: &'a Item,
    pub text: &'a str,
    pub at: Point,
    pub width: f32,
    pub justify: f32,
}

impl Cut {
    /// Pushes the fragments of `run` if the cut reaches it and returns
    /// true; false leaves `run` to be emitted as it is.
    pub fn run(
        &mut self,
        cx: &mut LayoutContext<'_>,
        parts: &Parts<'_>,
        run: &Run<'_>,
        parent: Point,
        kids: &mut Vec<Child>,
    ) -> bool {
        if run.at.x + run.width <= self.edge + EPSILON {
            return false;
        }
        let whole = text_fragment(cx, run.item, "", run.width, run.justify);
        kids.push(child(run.at, parent, whole));
        if self.drawn {
            return true;
        }
        let (shown, width) = self.visible(cx, parts, run);
        if let Some(text) = run.text.get(..shown).filter(|t| !t.is_empty()) {
            let fragment = text_fragment(cx, run.item, text, width, run.justify);
            kids.push(child(run.at, parent, fragment));
        }
        let at = Point {
            x: clamp_px(run.at.x + width),
            y: self.top,
        };
        let fragment = self.ellipsis_fragment(cx, parts);
        kids.push(child(at, parent, fragment));
        self.drawn = true;
        true
    }

    /// The bytes of `run` whose glyphs end before the edge, and their width.
    fn visible(
        &self,
        cx: &mut LayoutContext<'_>,
        parts: &Parts<'_>,
        run: &Run<'_>,
    ) -> (usize, f32) {
        let spacing = Spacing::of(parts.styles.get(run.item.style));
        let mut measure = Measure {
            host: &mut *cx.host,
            glyphs: &mut cx.inline_cache.glyphs,
        };
        let room = self.edge - run.at.x;
        let mut width = 0.0f32;
        for (offset, c) in run.text.char_indices() {
            let justify = if is_separator(c) { run.justify } else { 0.0 };
            let next = clamp_px(width + measure.char(&run.item.face, spacing, c) + justify);
            if next > room + EPSILON {
                return (offset, width);
            }
            width = next;
        }
        (run.text.len(), width)
    }

    fn ellipsis_fragment(
        &self,
        cx: &mut LayoutContext<'_>,
        parts: &Parts<'_>,
    ) -> crate::layout::fragment::FragmentId {
        let face = self.ellipsis.face;
        let kind = FragmentKind::Text {
            text: cx.fragments.push_text(ELLIPSIS),
            font: face.font,
            font_size: face.size,
            baseline: face.ascent,
            justify: 0.0,
        };
        let size = Size {
            width: self.ellipsis.width,
            height: face.height(),
        };
        cx.fragments.push(kind, None, parts.style, size, &[])
    }
}
