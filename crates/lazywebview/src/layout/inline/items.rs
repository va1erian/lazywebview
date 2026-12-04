//! A container's inline content as a flat list of [`Item`]s, in document
//! order, with its text white-space-processed and transformed (CSS Text 3
//! §4.1.1 phase I, §2.1): what line breaking, intrinsic sizing and line
//! layout all work from, built once per container and render.
//!
//! - Collapsible white space (`normal`, `nowrap`, `pre-line`) collapses to
//!   one space across inline box boundaries; segment breaks become spaces,
//!   except under `pre-line`, where they stay forced breaks and the spaces
//!   around them go. A space at the start of the content or after a forced
//!   break goes too (phase II's "start of line", which no soft wrap can
//!   reach since a space never starts a line). An atomic inline stops
//!   collapsing, as Chrome's U+FFFC does.
//! - Preserved newlines become [`ItemKind::Newline`] items.
//! - Atomic inlines stand in the text as U+FFFC, so that UAX #14 sees them
//!   (it allows a break on both sides).
//! - An inside list marker is an atomic inline; an outside one is
//!   skipped: block layout places it.

use std::ops::Range;

use super::super::tree::{BoxId, BoxKind};
use crate::dom::NodeId;
use crate::host::{FontId, FontRequest, Host};
use crate::layout::block::sizing;
use crate::layout::context::LayoutContext;
use crate::layout::replaced;
use crate::limits::{MAX_FONT_SIZE, clamp_px};
use crate::style::computed::LineHeight;
use crate::style::{
    ComputedStyle, Float, FontStyle, ListStylePosition, StyleId, Styles, TextTransform, WhiteSpace,
};

/// Distinct faces remembered while building one container's items; past
/// it the host (which caches too) is asked again.
const FACE_MEMORY: usize = 32;

/// A face at a size, with the vertical metrics Chrome uses: ascent and
/// descent rounded to whole pixels, as Blink's `SimpleFontData` does
/// (`inline-font-sizes`: 13.33 px text is 11 + 3 high).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Face {
    pub font: FontId,
    pub size: f32,
    pub ascent: f32,
    pub descent: f32,
    pub line_gap: f32,
    pub x_height: f32,
}

impl Face {
    /// No face: what an atomic inline's item carries.
    pub const NONE: Face = Face {
        font: FontId(0),
        size: 0.0,
        ascent: 0.0,
        descent: 0.0,
        line_gap: 0.0,
        x_height: 0.0,
    };

    /// The glyphs' height: a text fragment's and an inline box's content.
    pub fn height(&self) -> f32 {
        clamp_px(self.ascent + self.descent)
    }
}

/// What an item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    /// Text of one text box, in [`Item::text`].
    Text,
    /// An inline box starts.
    Open,
    /// An inline box ends.
    Close,
    /// An inline-block, inline table, inline image or inside list marker,
    /// laid out on its own.
    Atomic,
    /// `<br>`.
    Break,
    /// A preserved newline in a text box.
    Newline,
    /// A float among the inline content.
    Float,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub kind: ItemKind,
    pub layout_box: BoxId,
    /// The element or text node, `None` for a marker, an anonymous box or
    /// an image's alt text.
    pub node: Option<NodeId>,
    pub style: StyleId,
    /// The style's face (text, inline boxes, breaks).
    pub face: Face,
    /// Text: its processed text; atomic: its U+FFFC.
    pub text: Range<u32>,
}

/// One container's items.
#[derive(Debug, Default)]
pub struct Items {
    /// Processed text of every item, back to back.
    pub text: String,
    pub items: Vec<Item>,
}

impl Items {
    pub fn text(&self, range: &Range<u32>) -> &str {
        self.text
            .get(range.start as usize..range.end as usize)
            .unwrap_or("")
    }

    /// Whether the items make a line box (CSS 2.1 §9.4.2): text other than
    /// white space that collapses, an atomic inline, a break, or an inline
    /// box with horizontal borders or paddings, or margins outside quirks
    /// mode (`inline-empty-margins-quirks`), percentages of `base`. Floats
    /// make none.
    pub fn make_a_line(&self, styles: &Styles, base: f32, quirks: bool) -> bool {
        self.items.iter().any(|item| {
            let style = styles.get(item.style);
            match item.kind {
                ItemKind::Text => {
                    let text = self.text(&item.text);
                    let collapse = Spaces::of(style.inherited.white_space).collapse;
                    !(collapse && text.chars().all(|c| c == ' '))
                }
                ItemKind::Atomic | ItemKind::Break | ItemKind::Newline => true,
                ItemKind::Open | ItemKind::Close => has_inline_edges(style, base, quirks),
                ItemKind::Float => false,
            }
        })
    }
}

fn has_inline_edges(style: &ComputedStyle, base: f32, quirks: bool) -> bool {
    let border = sizing::border(style);
    let padding = sizing::padding(style, base);
    let margin = |m| sizing::length_or_zero(m, base) != 0.0;
    [border.left, border.right, padding.left, padding.right]
        .into_iter()
        .any(|edge| edge != 0.0)
        || !quirks && (margin(style.margin.left) || margin(style.margin.right))
}

/// How a `white-space` value treats spaces and line ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spaces {
    /// Spaces and tabs collapse.
    pub collapse: bool,
    /// Lines may wrap softly.
    pub wrap: bool,
    /// Segment breaks are forced breaks.
    pub newlines: bool,
    /// Preserved spaces at a wrap hang (`pre-wrap`) instead of wrapping
    /// (`break-spaces`).
    pub hang: bool,
}

impl Spaces {
    pub fn of(white_space: WhiteSpace) -> Spaces {
        let (collapse, wrap, newlines, hang) = match white_space {
            WhiteSpace::Normal => (true, true, false, false),
            WhiteSpace::Nowrap => (true, false, false, false),
            WhiteSpace::Pre => (false, false, true, false),
            WhiteSpace::PreWrap => (false, true, true, true),
            WhiteSpace::PreLine => (true, true, true, false),
            WhiteSpace::BreakSpaces => (false, true, true, false),
        };
        Spaces {
            collapse,
            wrap,
            newlines,
            hang,
        }
    }
}

/// The face of `style`: its font and size, and their metrics.
pub fn face_of(cx: &mut LayoutContext<'_>, style: &ComputedStyle) -> Face {
    let font = font_of(cx, style);
    measure_face(cx.host, font, font_size(style))
}

fn font_of(cx: &mut LayoutContext<'_>, style: &ComputedStyle) -> FontId {
    let request = FontRequest {
        families: cx.styles.family(style.inherited.font_family),
        weight: style.inherited.font_weight,
        italic: style.inherited.font_style != FontStyle::Normal,
    };
    cx.host.font(&request)
}

fn measure_face(host: &mut dyn Host, font: FontId, size: f32) -> Face {
    let metrics = host.font_metrics(font, size);
    let whole = |value: f32| clamp_px(value).max(0.0).round();
    Face {
        font,
        size,
        ascent: whole(metrics.ascent),
        descent: whole(metrics.descent),
        line_gap: whole(metrics.line_gap),
        x_height: clamp_px(metrics.x_height).max(0.0),
    }
}

/// The computed font size made safe: finite, `0..=MAX_FONT_SIZE`.
pub fn font_size(style: &ComputedStyle) -> f32 {
    clamp_px(style.inherited.font_size).clamp(0.0, MAX_FONT_SIZE)
}

/// The used `line-height` of `style` in `face`, as Blink's `LayoutUnit`
/// holds it (truncated to 1/64 px: `line-height: 1.2` at 16 px is
/// 19.1875, `inline-line-height-valign`).
pub fn line_height(style: &ComputedStyle, face: &Face) -> f32 {
    let height = match style.inherited.line_height {
        LineHeight::Normal => clamp_px(face.height() + face.line_gap),
        LineHeight::Number(factor) => clamp_px(factor * face.size),
        LineHeight::Px(px) => clamp_px(px),
    };
    layout_unit(height.max(0.0))
}

/// `value` truncated to Blink's layout unit, 1/64 px.
pub fn layout_unit(value: f32) -> f32 {
    clamp_px((value * 64.0).trunc() / 64.0)
}

/// `value` rounded to the nearest layout unit (`LayoutUnit::FromFloatRound`).
pub fn layout_unit_round(value: f32) -> f32 {
    clamp_px((value * 64.0).round() / 64.0)
}

/// Collects the inline content of `container`.
pub fn collect(cx: &mut LayoutContext<'_>, container: BoxId) -> Items {
    let mut builder = Builder {
        items: Items::default(),
        collapsible_before: true,
        word_start: true,
        faces: Vec::new(),
    };
    let boxes = cx.boxes;
    if let Some(alt) = boxes
        .get(container)
        .filter(|b| b.kind == BoxKind::Replaced)
        .and_then(|_| replaced::alt_text(cx, container))
    {
        builder.alt_text(cx, container, alt);
        return builder.items;
    }
    // The inline boxes open around the walk, each with its next child.
    let mut stack: Vec<(Option<BoxId>, Option<BoxId>)> = vec![(None, boxes.first_child(container))];
    while let Some(top) = stack.last_mut() {
        let Some(child) = top.1 else {
            if let Some((Some(inline), _)) = stack.pop() {
                builder.push(cx, ItemKind::Close, inline, 0..0);
            }
            continue;
        };
        top.1 = boxes.next_sibling(child);
        let Some(layout_box) = boxes.get(child) else {
            continue;
        };
        let style = cx.styles.get(layout_box.style);
        match layout_box.kind {
            BoxKind::Inline => {
                builder.push(cx, ItemKind::Open, child, 0..0);
                stack.push((Some(child), boxes.first_child(child)));
            }
            BoxKind::Text => {
                let text = layout_box
                    .node
                    .and_then(|node| cx.document.text(node))
                    .unwrap_or("");
                builder.text(cx, child, text, style);
            }
            BoxKind::Marker(_) => {
                if style.inherited.list_style_position == ListStylePosition::Inside {
                    builder.marker(cx, child);
                }
            }
            BoxKind::LineBreak => {
                builder.collapsible_before = true;
                builder.word_start = true;
                builder.push(cx, ItemKind::Break, child, 0..0);
            }
            _ if style.float != Float::None => {
                builder.push(cx, ItemKind::Float, child, 0..0);
            }
            BoxKind::Block | BoxKind::Table | BoxKind::Replaced => builder.atomic(cx, child),
            // Table parts never reach inline content: table fix-up wraps
            // them in a table.
            _ => {}
        }
    }
    builder.items
}

struct Builder {
    items: Items,
    /// The last character kept was a collapsible space, or there is none
    /// yet on this line: a collapsible space now goes.
    collapsible_before: bool,
    /// The next letter starts a word, for `text-transform: capitalize`.
    word_start: bool,
    faces: Vec<((FontId, u32), Face)>,
}

impl Builder {
    fn push(&mut self, cx: &mut LayoutContext<'_>, kind: ItemKind, id: BoxId, text: Range<u32>) {
        let Some(layout_box) = cx.boxes.get(id) else {
            return;
        };
        if kind == ItemKind::Text && text.is_empty() {
            return;
        }
        let style = cx.styles.get(layout_box.style);
        let face = match kind {
            ItemKind::Atomic | ItemKind::Float => Face::NONE,
            _ => self.face(cx, style),
        };
        self.items.items.push(Item {
            kind,
            layout_box: id,
            node: layout_box.node,
            style: layout_box.style,
            face,
            text,
        });
    }

    fn face(&mut self, cx: &mut LayoutContext<'_>, style: &ComputedStyle) -> Face {
        let size = font_size(style);
        let font = font_of(cx, style);
        let key = (font, size.to_bits());
        if let Some((_, face)) = self.faces.iter().find(|(known, _)| *known == key) {
            return *face;
        }
        let face = measure_face(cx.host, font, size);
        if self.faces.len() < FACE_MEMORY {
            self.faces.push((key, face));
        }
        face
    }

    fn offset(&self) -> u32 {
        u32::try_from(self.items.text.len()).unwrap_or(u32::MAX)
    }

    fn atomic(&mut self, cx: &mut LayoutContext<'_>, id: BoxId) {
        let start = self.offset();
        self.items.text.push('\u{fffc}');
        self.collapsible_before = false;
        self.word_start = false;
        self.push(cx, ItemKind::Atomic, id, start..self.offset());
    }

    /// The alt text an unloaded image `id` shows: its text, drawn for no
    /// DOM node.
    fn alt_text(&mut self, cx: &mut LayoutContext<'_>, id: BoxId, alt: &str) {
        let Some(style) = cx.boxes.get(id).map(|b| cx.styles.get(b.style)) else {
            return;
        };
        let first = self.items.items.len();
        self.text(cx, id, alt, style);
        for item in self.items.items.get_mut(first..).unwrap_or(&mut []) {
            item.node = None;
        }
    }

    /// An inside marker: an atomic inline as wide as the room
    /// `list::marker` gives it. Its text ends with a space, which white
    /// space after it collapses into.
    fn marker(&mut self, cx: &mut LayoutContext<'_>, id: BoxId) {
        self.atomic(cx, id);
        self.collapsible_before = true;
        self.word_start = true;
    }

    /// Appends the text of a text box, processed, as text items split at
    /// preserved newlines.
    fn text(&mut self, cx: &mut LayoutContext<'_>, id: BoxId, data: &str, style: &ComputedStyle) {
        let spaces = Spaces::of(style.inherited.white_space);
        let transform = style.inherited.text_transform;
        let mut start = self.offset();
        for c in data.chars() {
            let space = matches!(c, ' ' | '\t' | '\n' | '\r');
            if c == '\n' && spaces.newlines {
                if spaces.collapse {
                    self.trim_spaces(start);
                }
                let end = self.offset();
                self.push(cx, ItemKind::Text, id, start..end);
                self.push(cx, ItemKind::Newline, id, end..end);
                start = end;
                self.collapsible_before = true;
                self.word_start = true;
            } else if space && spaces.collapse {
                if !self.collapsible_before {
                    self.items.text.push(' ');
                    self.collapsible_before = true;
                }
                self.word_start = true;
            } else if c == '\r' {
                // The parser normalises CRLF; a lone CR left over is not
                // drawn.
            } else {
                self.collapsible_before = false;
                self.push_transformed(c, transform);
            }
        }
        let end = self.offset();
        self.push(cx, ItemKind::Text, id, start..end);
    }

    /// Removes the collapsible spaces just before a preserved newline,
    /// back to `start` (the current item's).
    fn trim_spaces(&mut self, start: u32) {
        while self.offset() > start && self.items.text.ends_with(' ') {
            self.items.text.pop();
        }
    }

    /// Appends `c` transformed. `capitalize` upper-cases the first letter
    /// or digit after white space, so `(hello` becomes `(Hello` and
    /// `don't` stays `Don't`.
    fn push_transformed(&mut self, c: char, transform: TextTransform) {
        let text = &mut self.items.text;
        let letter = c.is_alphanumeric();
        let first_letter = letter && self.word_start;
        match transform {
            TextTransform::Uppercase => text.extend(c.to_uppercase()),
            TextTransform::Lowercase => text.extend(c.to_lowercase()),
            TextTransform::Capitalize if first_letter => text.extend(c.to_uppercase()),
            TextTransform::Capitalize | TextTransform::None => text.push(c),
        }
        if letter {
            self.word_start = false;
        } else if matches!(c, ' ' | '\t' | '\u{a0}') {
            self.word_start = true;
        }
    }
}
