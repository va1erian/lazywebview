//! `text-overflow: ellipsis` (CSS Overflow 3 §3.2) on a line wider than
//! its box, left to right only. Chrome keeps every text fragment of the
//! line at its full width (`getClientRects` reports them), hides the glyphs
//! past the ellipsis, reports the visible part of the text it cuts as a
//! second rectangle, and draws `…` in the container's font where the
//! visible content ends (`inline-text-overflow-ellipsis`).
//!
//! So a cut or hidden run becomes a text fragment with no text at its full
//! width (paint draws nothing for it, the dump reports its rectangle), the
//! visible glyphs of the cut run a fragment of their own, and the `…` a
//! fragment of the line box without a node, so that no inline box's
//! decoration or link reaches it.

use super::emit::{Parts, child, text_fragment};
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
    /// `style` is the container's, or for an anonymous block its parent's
    /// (Chrome cuts the lines of a block that also holds blocks).
    pub fn of(cx: &mut LayoutContext<'_>, style: &ComputedStyle, face: Face) -> Option<Ellipsis> {
        let clips = style.overflow_x != Overflow::Visible;
        (clips && style.text_overflow == TextOverflow::Ellipsis).then(|| Ellipsis {
            face,
            width: advance(cx.host, &face, Spacing::of(style), ELLIPSIS),
        })
    }

    /// The cut of a line whose content is `content` wide in a box `width`
    /// wide, if it overflows; `start` is where its content starts and `top`
    /// where the `…` goes, both from the line's top-left.
    pub fn cut(self, content: f32, width: f32, start: f32, top: f32) -> Option<Cut> {
        (content > width + EPSILON).then(|| Cut {
            ellipsis: self,
            edge: clamp_px(width - self.width),
            end: start,
            top,
            cut: false,
        })
    }
}

/// One overflowing line's cut.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cut {
    ellipsis: Ellipsis,
    /// Glyphs that end past this, from the line's left, are hidden.
    edge: f32,
    /// Where the visible content ends so far: where the `…` goes.
    end: f32,
    top: f32,
    /// The edge has been reached: everything after it is hidden.
    cut: bool,
}

impl Cut {
    /// Pushes the fragments of a run of `item`'s `text` at `at`, `width`
    /// wide, if the edge reaches it and returns true; false leaves the run
    /// to be emitted as it is.
    #[allow(clippy::too_many_arguments)]
    pub fn run(
        &mut self,
        cx: &mut LayoutContext<'_>,
        parts: &Parts<'_>,
        item: &Item,
        text: &str,
        at: Point,
        width: f32,
        parent: Point,
        kids: &mut Vec<Child>,
    ) -> bool {
        let right = clamp_px(at.x + width);
        if !self.cut && right <= self.edge + EPSILON {
            self.end = right;
            return false;
        }
        let whole = text_fragment(cx, item, "", width, 0.0);
        kids.push(child(at, parent, whole));
        if self.cut {
            return true;
        }
        self.cut = true;
        let (shown, visible) = self.visible(cx, parts, item, text, at.x);
        if let Some(text) = text.get(..shown).filter(|t| !t.is_empty()) {
            let fragment = text_fragment(cx, item, text, visible, 0.0);
            kids.push(child(at, parent, fragment));
            self.end = clamp_px(at.x + visible);
        }
        true
    }

    /// An atomic inline whose margin box ends at `right`. Chrome hides one
    /// past the edge, which paint cannot; it is drawn (clipped) and the `…`
    /// goes after it rather than over it.
    pub fn atomic(&mut self, right: f32) {
        if !self.cut {
            self.end = right;
        }
    }

    /// The bytes of `text`, starting at `x`, whose glyphs end before the
    /// edge, and their width.
    fn visible(
        &self,
        cx: &mut LayoutContext<'_>,
        parts: &Parts<'_>,
        item: &Item,
        text: &str,
        x: f32,
    ) -> (usize, f32) {
        let spacing = Spacing::of(parts.styles.get(item.style));
        let mut measure = Measure {
            host: &mut *cx.host,
            glyphs: &mut cx.inline_cache.glyphs,
        };
        let room = self.edge - x;
        let mut width = 0.0f32;
        for (offset, c) in text.char_indices() {
            let next = clamp_px(width + measure.char(&item.face, spacing, c));
            if next > room + EPSILON {
                return (offset, width);
            }
            width = next;
        }
        (text.len(), width)
    }

    /// The `…` as a child of the line, where the visible content ends, if
    /// the edge cut a run.
    pub fn ellipsis(&self, cx: &mut LayoutContext<'_>, parts: &Parts<'_>) -> Option<Child> {
        if !self.cut {
            return None;
        }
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
        let fragment = cx.fragments.push(kind, None, parts.style, size, &[]);
        Some(Child {
            offset: Point {
                x: self.end,
                y: self.top,
            },
            fragment,
        })
    }
}
