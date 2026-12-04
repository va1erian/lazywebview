//! A line box's height and every box's baseline on it (CSS 2.1 §10.8),
//! computed the way Blink's `NGInlineLayoutStateStack` does.
//!
//! Each inline box on the line has text metrics: its face's rounded ascent
//! and descent plus half the leading `line-height` adds, the half above the
//! baseline floored to a whole pixel (Blink's `CalculateLeadingSpace`, so
//! `line-height: 1.2` at 16 px puts the text 1 px down, not 1.59). A box's
//! extent is its metrics united with its children's, each shifted by its
//! `vertical-align`; the root inline box's extent, with the `top`/`bottom`
//! aligned boxes fitted in, is the line box.
//!
//! The line-height quirk (quirks and limited-quirks mode): an inline box,
//! the root included, has metrics only once text is placed in it, or a
//! `<br>` that is the line's only content, or if it has borders, padding or
//! margins. So an image alone on a line (in a table cell, say), with or
//! without a `<br>` after it, makes the line exactly as tall as itself.

use super::items::{Face, layout_unit_round, line_height};
use super::wrap::{Kind, Placed};
use crate::layout::block::sizing;
use crate::layout::context::Laid;
use crate::limits::clamp_px;
use crate::style::computed::VerticalAlign;
use crate::style::{ComputedStyle, Display, Overflow, StyleId, Styles};

/// Above and below a baseline.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Extent {
    pub ascent: f32,
    pub descent: f32,
}

impl Extent {
    fn unite(a: Option<Extent>, b: Extent) -> Extent {
        match a {
            Some(a) => Extent {
                ascent: a.ascent.max(b.ascent),
                descent: a.descent.max(b.descent),
            },
            None => b,
        }
    }

    fn raised(self, raise: f32) -> Extent {
        Extent {
            ascent: clamp_px(self.ascent + raise),
            descent: clamp_px(self.descent - raise),
        }
    }
}

/// One inline box (or the root, slot 0, or an atomic inline) on the line.
#[derive(Debug, Clone, Copy)]
struct Slot {
    parent: usize,
    style: StyleId,
    face: Face,
    align: VerticalAlign,
    /// Its own text metrics are in `extent` (or not, under the quirk).
    has_metrics: bool,
    extent: Option<Extent>,
    /// How far its baseline is above its parent's.
    raise: f32,
    /// From the line box's top, once known.
    baseline: f32,
}

/// What a line's vertical layout gave: per placed piece, the baseline it
/// sits on, and the line's height and own baseline.
#[derive(Debug, Default)]
pub struct Vertical {
    pub height: f32,
    /// The line makes no line box: Chrome reports the empty inline boxes
    /// on it as 0×0 (`table-empty-cells`, `css-attribute-selectors-hacks`).
    pub empty: bool,
    pub baseline: f32,
    /// Per placed piece: the baseline of the box it is in, from the line
    /// top; for an atomic inline, its own baseline; for an inline box's
    /// open and close, its own.
    pub baselines: Vec<f32>,
    slots: Vec<Slot>,
    stack: Vec<usize>,
    of_piece: Vec<usize>,
}

/// What the line's pieces are made of.
pub struct Parts<'a> {
    pub styles: &'a Styles,
    pub items: &'a [super::items::Item],
    /// Per item, an atomic inline's layout.
    pub atoms: &'a [Option<Laid>],
    pub root_style: StyleId,
    pub root_face: Face,
    pub quirks: bool,
}

impl Vertical {
    /// Lays out the line `placed` vertically. `empty` lines (no text, no
    /// atomic inline, no break, no box with edges) are 0 high.
    pub fn compute(&mut self, parts: &Parts<'_>, placed: &[Placed], empty: bool) {
        self.slots.clear();
        self.stack.clear();
        self.of_piece.clear();
        let root = self.open_slot(parts, 0, parts.root_style, parts.root_face, false);
        self.stack.push(root);
        let content = parts.quirks
            && placed.iter().any(|piece| match &piece.kind {
                Kind::Text(text) => !text.is_empty(),
                Kind::Atomic => true,
                _ => false,
            });
        for piece in placed {
            let current = self.stack.last().copied().unwrap_or(0);
            let item = parts.items.get(piece.item as usize);
            let slot = match (&piece.kind, item) {
                (Kind::Open { .. }, Some(item)) => {
                    let style = parts.styles.get(item.style);
                    let slot =
                        self.open_slot(parts, current, item.style, item.face, has_edges(style));
                    self.stack.push(slot);
                    slot
                }
                (Kind::Close { .. }, _) => {
                    if self.stack.len() > 1 {
                        self.stack.pop();
                    }
                    self.close_slot(parts, current);
                    current
                }
                (Kind::Atomic, Some(item)) => {
                    let laid = parts.atoms.get(piece.item as usize).copied().flatten();
                    let style = parts.styles.get(item.style);
                    let extent = laid.map_or(Extent::default(), |laid| atomic_extent(style, &laid));
                    let slot = self.slots.len();
                    self.slots.push(Slot {
                        parent: current,
                        style: item.style,
                        face: Face::NONE,
                        align: style.vertical_align,
                        has_metrics: true,
                        extent: Some(extent),
                        raise: 0.0,
                        baseline: 0.0,
                    });
                    self.close_slot(parts, slot);
                    slot
                }
                (Kind::Text(text), Some(item)) if parts.quirks && !text.is_empty() => {
                    self.ensure_metrics(parts, current, item.style, &item.face);
                    current
                }
                // A `<br>` ending a line with content (in child inline
                // boxes, or atomic) leaves its own box without metrics:
                // Chrome gives it a 0×0 rect on the baseline and the line no
                // strut (`inline-br-line-height-quirks`, `-limited-quirks`,
                // `inline-br-after-atomic-quirks`).
                (Kind::Break, Some(item)) if parts.quirks && !content => {
                    self.ensure_metrics(parts, current, item.style, &item.face);
                    current
                }
                (Kind::Newline, Some(item)) if parts.quirks => {
                    self.ensure_metrics(parts, current, item.style, &item.face);
                    current
                }
                _ => current,
            };
            self.of_piece.push(slot);
        }
        self.empty = empty;
        self.place(empty);
        self.baselines.clear();
        let slots = &self.slots;
        self.baselines.extend(
            self.of_piece
                .iter()
                .map(|&slot| slots.get(slot).map_or(0.0, |s| s.baseline)),
        );
    }

    /// Whether placed piece `index` sits in a box left without metrics: a
    /// `<br>` there is a 0×0 box on the baseline.
    pub fn without_metrics(&self, index: usize) -> bool {
        self.of_piece
            .get(index)
            .and_then(|&slot| self.slots.get(slot))
            .is_some_and(|slot| !slot.has_metrics)
    }

    fn open_slot(
        &mut self,
        parts: &Parts<'_>,
        parent: usize,
        style_id: StyleId,
        face: Face,
        edges: bool,
    ) -> usize {
        let style = parts.styles.get(style_id);
        let mut slot = Slot {
            parent,
            style: style_id,
            face,
            align: style.vertical_align,
            has_metrics: false,
            extent: None,
            raise: 0.0,
            baseline: 0.0,
        };
        if !parts.quirks || edges {
            slot.has_metrics = true;
            slot.extent = Some(text_metrics(style, &face));
        }
        // The root's alignment is meaningless: it is the line.
        if self.slots.is_empty() {
            slot.align = VerticalAlign::Baseline;
        }
        self.slots.push(slot);
        self.slots.len() - 1
    }

    /// Gives box `index` the metrics of `style` and `face`: the text's or
    /// the `<br>`'s placed in it, as Blink's `EnsureTextMetrics` does.
    fn ensure_metrics(&mut self, parts: &Parts<'_>, index: usize, style: StyleId, face: &Face) {
        let Some(slot) = self.slots.get_mut(index) else {
            return;
        };
        if slot.has_metrics {
            return;
        }
        slot.has_metrics = true;
        let metrics = text_metrics(parts.styles.get(style), face);
        slot.extent = Some(Extent::unite(slot.extent, metrics));
    }

    /// Ends box `index`: works out its raise and adds its extent to its
    /// parent's (unless it is aligned to the line's top or bottom).
    fn close_slot(&mut self, parts: &Parts<'_>, index: usize) {
        if index == 0 {
            return;
        }
        let Some(slot) = self.slots.get(index).copied() else {
            return;
        };
        let Some(parent) = self.slots.get(slot.parent).copied() else {
            return;
        };
        let parent_style = parts.styles.get(parent.style);
        let extent = slot.extent.unwrap_or_default();
        let raise = raise(slot.align, extent, &parent.face, parent_style);
        if let Some(slot) = self.slots.get_mut(index) {
            slot.raise = raise;
        }
        if matches!(slot.align, VerticalAlign::Top | VerticalAlign::Bottom) {
            return;
        }
        if let Some(own) = slot.extent
            && let Some(parent) = self.slots.get_mut(slot.parent)
        {
            parent.extent = Some(Extent::unite(parent.extent, own.raised(raise)));
        }
    }

    /// Sizes the line and gives every slot its baseline.
    fn place(&mut self, empty: bool) {
        let root = self
            .slots
            .first()
            .and_then(|s| s.extent)
            .unwrap_or_default();
        let (mut ascent, mut descent) = (root.ascent, root.descent);
        for slot in self.slots.iter().skip(1) {
            let Some(extent) = slot.extent else {
                continue;
            };
            let height = clamp_px(extent.ascent + extent.descent);
            match slot.align {
                VerticalAlign::Top if ascent + descent < height => descent = height - ascent,
                VerticalAlign::Bottom if ascent + descent < height => ascent = height - descent,
                _ => {}
            }
        }
        self.height = if empty {
            0.0
        } else {
            clamp_px(ascent + descent).max(0.0)
        };
        self.baseline = ascent;
        let height = clamp_px(ascent + descent);
        for index in 0..self.slots.len() {
            let Some(slot) = self.slots.get(index).copied() else {
                continue;
            };
            let extent = slot.extent.unwrap_or_default();
            let baseline = match slot.align {
                _ if index == 0 => ascent,
                VerticalAlign::Top => extent.ascent,
                VerticalAlign::Bottom => clamp_px(height - extent.descent),
                _ => {
                    let parent = self.slots.get(slot.parent).map_or(ascent, |p| p.baseline);
                    clamp_px(parent - slot.raise)
                }
            };
            if let Some(slot) = self.slots.get_mut(index) {
                slot.baseline = baseline;
            }
        }
    }
}

/// A box's text metrics: its face plus half-leading on each side.
fn text_metrics(style: &ComputedStyle, face: &Face) -> Extent {
    let leading = line_height(style, face) - face.height();
    let above = (leading / 2.0).floor();
    Extent {
        ascent: clamp_px(face.ascent + above),
        descent: clamp_px(face.descent + leading - above),
    }
}

/// How far `vertical-align` raises a box whose extent is `extent` above
/// its parent's baseline (Blink's `ComputeAlignmentBaselineShift`).
fn raise(align: VerticalAlign, extent: Extent, parent: &Face, parent_style: &ComputedStyle) -> f32 {
    let size = super::items::font_size(parent_style);
    clamp_px(match align {
        VerticalAlign::Baseline | VerticalAlign::Top | VerticalAlign::Bottom => 0.0,
        VerticalAlign::Sub => -layout_unit_round(size / 5.0 + 1.0),
        VerticalAlign::Super => layout_unit_round(size / 3.0 + 1.0),
        VerticalAlign::TextTop => parent.ascent - extent.ascent,
        VerticalAlign::TextBottom => extent.descent - parent.descent,
        VerticalAlign::Middle => {
            layout_unit_round(parent.x_height / 2.0) - (extent.ascent - extent.descent) / 2.0
        }
        VerticalAlign::WebkitBaselineMiddle => -(extent.ascent - extent.descent) / 2.0,
        VerticalAlign::Px(px) => px,
    })
}

/// An atomic inline's margin box around its baseline: its last line's for
/// an inline-block (its first row's for an inline table, its alt text's
/// for an image), else its bottom margin edge, which an inline-block that
/// scrolls always uses (CSS 2.1 §10.8.1). `overflow: clip` does not scroll,
/// so it keeps the last line, as in Chrome: an `<img>` is `clip`, and its
/// alt text is its content (`inline-images-alt-inline-block-baseline`).
pub fn atomic_extent(style: &ComputedStyle, laid: &Laid) -> Extent {
    let height = clamp_px(laid.margin.top + laid.size.height + laid.margin.bottom);
    let scrolls = |overflow| !matches!(overflow, Overflow::Visible | Overflow::Clip);
    let scroller = scrolls(style.overflow_x) || scrolls(style.overflow_y);
    let baseline = match (style.display, laid.baselines) {
        (Display::InlineTable, Some(baselines)) => Some(baselines.first),
        (Display::InlineBlock, _) if scroller => None,
        (Display::InlineBlock, Some(baselines)) => Some(baselines.last),
        (_, Some(baselines)) => Some(baselines.first),
        (_, None) => None,
    };
    let ascent = baseline.map_or(height, |b| clamp_px(laid.margin.top + b));
    Extent {
        ascent,
        descent: clamp_px(height - ascent),
    }
}

/// Whether an inline box has borders, padding or inline margins, which
/// give it metrics under the line-height quirk.
fn has_edges(style: &ComputedStyle) -> bool {
    let border = sizing::border(style);
    let padding = sizing::padding(style, 0.0);
    let margin = |m| sizing::length_or_zero(m, 0.0) != 0.0;
    [border.top, border.right, border.bottom, border.left]
        .into_iter()
        .chain([padding.top, padding.right, padding.bottom, padding.left])
        .any(|edge| edge != 0.0)
        || margin(style.margin.left)
        || margin(style.margin.right)
}
