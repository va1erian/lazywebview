//! The rectangles of a text node as Chrome's `Range.getClientRects` gives
//! them: one per text fragment, which for `pre-wrap` is finer than the run
//! layout emits per line. Chrome's line breaker makes the spaces at the
//! start of a line, and the spaces that hang off the end of a wrapped line,
//! fragments of their own (fixtures `inline-white-space-modes`,
//! `inline-text-rects`); layout keeps them in the run, so the dump cuts
//! them out, measuring the spaces with the host.
//!
//! Chrome also reports the visible part of a `text-overflow: ellipsis` line
//! as an extra rectangle; layout emits a fragment for it.

use crate::dom::NodeId;
use crate::geom::Rect;
use crate::host::Host;
use crate::layout::FragmentTree;
use crate::layout::fragment::{FragmentId, FragmentKind};
use crate::limits::clamp_px;
use crate::style::{Styles, WhiteSpace};

/// Slack for comparing positions summed from f32 advances.
const EPSILON: f32 = 0.01;

/// A line box while the walk is inside it: the text fragments seen so far.
pub struct OpenLine {
    id: FragmentId,
    rect: Rect,
    forced_break: bool,
    /// Another line of the same block follows, so this one ended at a soft
    /// wrap rather than at the end of the paragraph.
    soft_wrapped: bool,
    texts: Vec<(FragmentId, NodeId, Rect)>,
    /// How many texts came before the line's last atomic inline.
    atomic_after: usize,
}

impl OpenLine {
    pub fn new(id: FragmentId, rect: Rect, forced_break: bool, soft_wrapped: bool) -> Self {
        OpenLine {
            id,
            rect,
            forced_break,
            soft_wrapped,
            texts: Vec::new(),
            atomic_after: 0,
        }
    }

    pub fn id(&self) -> FragmentId {
        self.id
    }

    /// An atomic inline: spaces before it do not hang.
    pub fn add_atomic(&mut self) {
        self.atomic_after = self.texts.len();
    }

    pub fn add_text(&mut self, fragment: FragmentId, node: NodeId, rect: Rect) {
        self.texts.push((fragment, node, rect));
    }

    /// Calls `emit` with every rectangle of the line's text, in order.
    pub fn split(
        &self,
        styles: &Styles,
        fragments: &FragmentTree,
        host: &mut dyn Host,
        emit: &mut dyn FnMut(NodeId, Rect),
    ) {
        let last = self
            .texts
            .iter()
            .rposition(|&(id, _, _)| {
                fragments
                    .get(id)
                    .is_some_and(|fragment| match &fragment.kind {
                        FragmentKind::Text { text, .. } => {
                            !fragments.text(text).trim_matches(' ').is_empty()
                        }
                        _ => false,
                    })
            })
            .filter(|&last| last >= self.atomic_after)
            .unwrap_or(self.texts.len().saturating_sub(1));
        for (index, &(id, node, rect)) in self.texts.iter().enumerate() {
            let Some(fragment) = fragments.get(id) else {
                continue;
            };
            let FragmentKind::Text {
                text,
                font,
                font_size,
                ..
            } = &fragment.kind
            else {
                continue;
            };
            let inherited = &styles.get(fragment.style).inherited;
            let string = fragments.text(text);
            let core = string.trim_matches(' ');
            if inherited.white_space != WhiteSpace::PreWrap || core.is_empty() {
                emit(node, rect);
                continue;
            }
            let space = clamp_px(host.text_width(*font, *font_size, " ")).max(0.0)
                + clamp_px(inherited.letter_spacing)
                + clamp_px(inherited.word_spacing);
            let spaces_width = |bytes: usize| (space * bytes as f32).min(rect.width).max(0.0);

            let leading = string.len() - string.trim_start_matches(' ').len();
            let trailing = string.len() - string.trim_end_matches(' ').len();
            let lead_width = if index == 0 {
                spaces_width(leading)
            } else {
                0.0
            };
            let trail_width = if index == last && trailing > 0 {
                let width = spaces_width(trailing);
                let followed = index + 1 < self.texts.len();
                if self.hangs(rect, width, followed) {
                    width
                } else {
                    0.0
                }
            } else {
                0.0
            };

            let right = rect.x + rect.width;
            let pieces = [
                (rect.x, lead_width),
                (rect.x + lead_width, rect.width - lead_width - trail_width),
                (right - trail_width, trail_width),
            ];
            let mut any = false;
            for (x, width) in pieces {
                if width > 0.0 {
                    emit(node, Rect { x, width, ..rect });
                    any = true;
                }
            }
            if !any {
                emit(node, rect);
            }
        }
    }

    /// Whether the trailing spaces of the line's last fragment with text
    /// other than spaces, `width` wide at the end of `rect`, are a fragment
    /// of their own. When fragments of spaces alone follow, only if the
    /// line's text overflows it: Chrome hangs them all then
    /// (`inline-pre-wrap-hanging-spaces`), else keeps the spaces with
    /// their word (`inline-text-rects`). Otherwise after a soft wrap
    /// always, and at the end of a paragraph when they overhang the line
    /// that the text before them fits in. Spaces before a forced break stay
    /// with their word.
    fn hangs(&self, rect: Rect, width: f32, followed: bool) -> bool {
        if self.forced_break {
            return false;
        }
        let edge = self.rect.x + self.rect.width + EPSILON;
        if followed {
            return self
                .texts
                .last()
                .is_some_and(|&(_, _, text)| text.x + text.width > edge);
        }
        if self.soft_wrapped {
            return true;
        }
        let right = rect.x + rect.width;
        right > edge && right - width <= edge
    }
}

/// Marks every line of `parent` but its last as soft-wrapped in `wrapped`
/// (indexed by fragment).
pub fn mark_wrapped_lines(fragments: &FragmentTree, parent: FragmentId, wrapped: &mut [bool]) {
    let mut previous = None;
    for kid in fragments.kids(parent) {
        let is_line = matches!(
            fragments.get(kid.fragment).map(|f| &f.kind),
            Some(FragmentKind::Line { .. })
        );
        if !is_line {
            continue;
        }
        if let Some(slot) = previous.and_then(|p: FragmentId| wrapped.get_mut(p.0 as usize)) {
            *slot = true;
        }
        previous = Some(kid.fragment);
    }
}
