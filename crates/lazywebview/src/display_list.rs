//! The engine's output: a flat list of drawing commands in paint order.
//!
//! It names nothing from any toolkit. A backend replays it onto whatever it
//! draws with (Direct2D through win32ui, an xui `Canvas`, a software
//! rasteriser), replaying only what [`DisplayList::visible`] returns while
//! scrolling. Alongside the items it carries what a mail view needs besides
//! drawing: link rectangles, the images to fetch, and the text in reading
//! order for selection and copy.
//!
//! There are no opacity groups: neither win32ui's nor xui's canvas has
//! layers, so `opacity` is folded into each colour and image alpha.
//!
//! A list is made by a [`DisplayListBuilder`] (paint uses one; a host's
//! tests can too), which balances clips and builds the culling index, so a
//! `DisplayList` is always consistent.

mod builder;
mod visible;

#[cfg(test)]
mod tests;

use std::ops::Range;

pub use builder::DisplayListBuilder;
use visible::CullIndex;
pub use visible::Visible;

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

/// One drawing command. Every item but [`Item::PopClip`] has a bounding
/// rectangle ([`Item::bounds`]) that contains everything it draws.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// A filled (rounded) rectangle: backgrounds, rules, text decorations.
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
    /// One line's worth of text in one face and colour.
    Text {
        /// The glyphs' extent: `x` is where the pen starts, `width` the
        /// advance the host measured (spacing included), and the height
        /// runs from the font's ascent above the baseline to its descent
        /// below it. Hit-testing and selection highlight use it.
        rect: Rect,
        /// The baseline's y: the host draws with its origin at
        /// `(rect.x, baseline)`.
        baseline: f32,
        font: FontId,
        size: f32,
        color: Color,
        /// Extra advance after every character, px (`letter-spacing`).
        letter_spacing: f32,
        /// Extra advance after every U+0020, px (`word-spacing`, plus what
        /// `text-align: justify` adds on this line).
        word_spacing: f32,
        /// The string, a range of [`DisplayList::text`].
        text: Range<u32>,
    },
    /// An image stretched over `dest`, clipped to `radii`. `image` indexes
    /// [`DisplayList::images`].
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

impl Item {
    /// The rectangle everything the item draws lies in; for a clip, the
    /// clip rectangle. `None` for [`Item::PopClip`].
    pub fn bounds(&self) -> Option<Rect> {
        match self {
            Item::Rect { rect, .. }
            | Item::Border { rect, .. }
            | Item::Text { rect, .. }
            | Item::Gradient { rect, .. }
            | Item::PushClip { rect, .. } => Some(*rect),
            Item::Image { dest, .. } => Some(*dest),
            Item::Tiles { area, .. } => Some(*area),
            Item::PopClip => None,
        }
    }
}

/// A clickable region. A link that wraps over lines has one per line; where
/// links overlap, the later one is on top.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub rect: Rect,
    /// The `href` as written in the page, a range of
    /// [`DisplayList::text`]. The host decides what it may open: it must
    /// refuse `javascript:`, `file:` and UNC targets.
    pub href: Range<u32>,
}

/// An image the page shows, by URL as written.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageRef {
    pub url: String,
    /// Layout used the image's natural size, so when the host learns it
    /// (or it changes) the page must be rendered again; otherwise the
    /// image's box is already final and fetching it only needs a repaint.
    pub affects_layout: bool,
}

/// What separates a text run from the one before it in reading order,
/// when selected text is copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Separator {
    /// Nothing: the same line continues (in another style).
    None,
    /// A soft wrap: the space the line break swallowed.
    Space,
    /// The next cell of a table row.
    Tab,
    /// A forced break, a new block, a new table row.
    Newline,
    /// A new paragraph-like block with margins (`<p>`, headings).
    Paragraph,
}

impl Separator {
    pub fn as_str(self) -> &'static str {
        match self {
            Separator::None => "",
            Separator::Space => " ",
            Separator::Tab => "\t",
            Separator::Newline => "\n",
            Separator::Paragraph => "\n\n",
        }
    }
}

/// One [`Item::Text`] in reading (document) order, which is not paint
/// order: floats paint before the text around them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextRun {
    /// The index of the [`Item::Text`] in [`DisplayList::items`].
    pub item: u32,
    pub before: Separator,
}

/// A place in the text: a byte offset into the string of one text run
/// (an index into [`DisplayList::reading_order`]). The host turns a pointer
/// position into one by hit-testing the runs' rectangles and measuring
/// prefixes of the run's string with the same font.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TextPosition {
    pub run: u32,
    pub offset: u32,
}

/// A laid-out page, ready to paint.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DisplayList {
    size: Size,
    items: Vec<Item>,
    text: String,
    images: Vec<ImageRef>,
    links: Vec<Link>,
    reading_order: Vec<TextRun>,
    index: CullIndex,
}

impl DisplayList {
    /// The page's size; the height is what a host scrolls over. At least
    /// the viewport's.
    pub fn size(&self) -> Size {
        self.size
    }

    /// Every item, in paint order. Pushes and pops are balanced.
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// The string an item or link refers to; empty for a range that is not
    /// one.
    pub fn text(&self, range: &Range<u32>) -> &str {
        self.text
            .get(range.start as usize..range.end as usize)
            .unwrap_or("")
    }

    /// The images the page shows, indexed by `image` in items: what the host
    /// fetches (through its fetcher, never from a local path).
    pub fn images(&self) -> &[ImageRef] {
        &self.images
    }

    pub fn links(&self) -> &[Link] {
        &self.links
    }

    /// The text runs in reading order.
    pub fn reading_order(&self) -> &[TextRun] {
        &self.reading_order
    }

    /// The items a viewport showing `top..bottom` (page px) has to replay,
    /// in paint order: never fewer than needed, and clip pushes and pops
    /// always balanced. An item is left out only when no part of it that
    /// its clips let through lies in the band. Glyphs can overhang their
    /// text rectangle slightly, so widen the band by a few px.
    pub fn visible(&self, top: f32, bottom: f32) -> Visible<'_> {
        Visible::new(&self.items, &self.index, top, bottom)
    }

    /// The `href` of the topmost link at `point`, if any.
    pub fn link_at(&self, point: Point) -> Option<&str> {
        self.links
            .iter()
            .rev()
            .find(|link| contains(link.rect, point))
            .map(|link| self.text(&link.href))
    }

    /// The string of text run `run` (an index into the reading order).
    pub fn run_text(&self, run: u32) -> &str {
        let item = self.reading_order.get(run as usize).map(|r| r.item);
        match item.and_then(|item| self.items.get(item as usize)) {
            Some(Item::Text { text, .. }) => self.text(text),
            _ => "",
        }
    }

    /// The text between two positions, in reading order, with the runs'
    /// separators between them: what Ctrl+C copies. The positions may come
    /// in either order; offsets are snapped back to character boundaries.
    pub fn selected_text(&self, from: TextPosition, to: TextPosition) -> String {
        let (start, end) = if from <= to { (from, to) } else { (to, from) };
        let mut out = String::new();
        for (run, text_run) in self
            .reading_order
            .iter()
            .enumerate()
            .skip(start.run as usize)
            .take_while(|(run, _)| *run <= end.run as usize)
        {
            let text = self.run_text(u32::try_from(run).unwrap_or(u32::MAX));
            let first = run == start.run as usize;
            let begin = if first { start.offset as usize } else { 0 };
            let stop = if run == end.run as usize {
                end.offset as usize
            } else {
                text.len()
            };
            if !first {
                out.push_str(text_run.before.as_str());
            }
            let (begin, stop) = (boundary(text, begin), boundary(text, stop));
            out.push_str(text.get(begin..stop.max(begin)).unwrap_or(""));
        }
        out
    }
}

fn contains(rect: Rect, point: Point) -> bool {
    point.x >= rect.x
        && point.y >= rect.y
        && point.x < rect.x + rect.width
        && point.y < rect.y + rect.height
}

/// The nearest character boundary at or before `offset`.
fn boundary(text: &str, offset: usize) -> usize {
    let mut offset = offset.min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}
