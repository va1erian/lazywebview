//! Items cut into [`Piece`]s at their break opportunities and measured,
//! once per container and render: line breaking and intrinsic sizing only
//! add up these widths, so no text is measured twice.
//!
//! A word is the text from one opportunity to the next within one item,
//! with the spaces that end it measured apart: collapsible ones vanish at
//! the end of a line and preserved ones (`pre-wrap`) hang there; neither
//! counts when deciding whether the word fits.

use std::collections::HashMap;
use std::ops::Range;

use super::breaks;
use super::items::{Face, Item, ItemKind, Items, Spaces};
use crate::host::{FontId, Host};
use crate::layout::context::LayoutContext;
use crate::limits::clamp_px;
use crate::style::{ComputedStyle, StyleId, WhiteSpace, WordBreak};

/// Columns between tab stops (`tab-size: 8`, the initial value).
const TAB_SIZE: f32 = 8.0;

/// Text between two break opportunities, in one item.
#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    /// The whole word, its ending spaces included.
    pub text: Range<u32>,
    /// Where the ending spaces start.
    pub body_end: u32,
    /// The advance of the text before `body_end`, spacing included.
    pub width: f32,
    /// The advance of the ending spaces.
    pub space: f32,
    /// The ending spaces collapse at the end of a line (else they hang).
    pub collapsible: bool,
    /// A line may break after it.
    pub break_after: bool,
}

/// A preserved tab.
#[derive(Debug, Clone, PartialEq)]
pub struct Tab {
    pub text: Range<u32>,
    /// The distance between tab stops.
    pub stops: f32,
    /// Half a space: a tab narrower than this reaches the next stop.
    pub minimum: f32,
    pub break_after: bool,
}

impl Tab {
    /// The tab's advance when it starts `position` px into the line
    /// (Blink's `Font::TabWidth`).
    pub fn advance(&self, position: f32) -> f32 {
        if self.stops <= 0.0 {
            return 0.0;
        }
        let mut advance = self.stops - position.max(0.0) % self.stops;
        if advance < self.minimum {
            advance += self.stops;
        }
        clamp_px(advance)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum PieceKind {
    Word(Word),
    Tab(Tab),
    Open,
    Close,
    Atomic { break_after: bool },
    Break,
    Newline,
    Float,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    /// Its item's index.
    pub item: u32,
    pub kind: PieceKind,
}

/// Where the box ends and empty boxes starting at `pieces[from]` end: the
/// longest run of `Open` and `Close` pieces that opens no box it does not
/// close. Chrome breaks after them at a wrap opportunity just before, so
/// they stay with what came before it (`inline-empty-box-line-end`). On a
/// line already `full` there, the run goes on to its last `Close`: the
/// start edges of boxes holding content stay too when an empty box follows
/// them, and only their content wraps (`inline-box-edge-at-full-line`).
pub fn kept_boxes_end(pieces: &[Piece], from: usize, full: bool) -> usize {
    let mut depth = 0usize;
    let mut end = from;
    for (index, piece) in pieces.iter().enumerate().skip(from) {
        match piece.kind {
            PieceKind::Open => depth = depth.saturating_add(1),
            PieceKind::Close => depth = depth.saturating_sub(1),
            _ => break,
        }
        if depth == 0 || full && piece.kind == PieceKind::Close {
            end = index + 1;
        }
    }
    end
}

/// Cuts and measures every item of `items`, the content of a container
/// styled `container`.
pub fn cut(cx: &mut LayoutContext<'_>, items: &Items, container: StyleId) -> Vec<Piece> {
    let styles = cx.styles;
    let mut pieces = Vec::with_capacity(items.items.len());
    // The styles of the boxes around the current item: the break after an
    // atomic inline is its parent's to allow, not its own.
    let mut around = vec![container];
    let mut opportunities = breaks::opportunities(&items.text)
        .map(|(offset, _)| u32::try_from(offset).unwrap_or(u32::MAX))
        .peekable();
    let mut at = |offset: u32| {
        while opportunities.next_if(|&known| known < offset).is_some() {}
        opportunities.peek() == Some(&offset)
    };
    for (index, item) in items.items.iter().enumerate() {
        let index = u32::try_from(index).unwrap_or(u32::MAX);
        let style = styles.get(item.style);
        let kind = match item.kind {
            ItemKind::Text => {
                let mut cutter = Cutter {
                    host: &mut *cx.host,
                    items,
                    item,
                    index,
                    style,
                    pieces: &mut pieces,
                };
                cutter.cut(&mut at);
                continue;
            }
            ItemKind::Open => {
                around.push(item.style);
                PieceKind::Open
            }
            ItemKind::Close => {
                if around.len() > 1 {
                    around.pop();
                }
                PieceKind::Close
            }
            ItemKind::Atomic => {
                let parent = styles.get(around.last().copied().unwrap_or(container));
                PieceKind::Atomic {
                    break_after: at(item.text.end) && Spaces::of(parent.inherited.white_space).wrap,
                }
            }
            ItemKind::Break => PieceKind::Break,
            ItemKind::Newline => PieceKind::Newline,
            ItemKind::Float => PieceKind::Float,
        };
        pieces.push(Piece { item: index, kind });
    }
    pieces
}

/// Extra advance per character and per word separator.
#[derive(Debug, Clone, Copy)]
pub struct Spacing {
    pub letter: f32,
    pub word: f32,
}

impl Spacing {
    pub fn of(style: &ComputedStyle) -> Spacing {
        Spacing {
            letter: clamp_px(style.inherited.letter_spacing),
            word: clamp_px(style.inherited.word_spacing),
        }
    }
}

/// The advance of `text` in `face` with `spacing`: letter spacing after
/// every character (the last included, as Chrome draws it), word spacing
/// after every space and no-break space.
pub fn advance(host: &mut dyn Host, face: &Face, spacing: Spacing, text: &str) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let glyphs = clamp_px(host.text_width(face.font, face.size, text)).max(0.0);
    let (chars, separators) = text.chars().fold((0u32, 0u32), |(chars, separators), c| {
        let separator = matches!(c, ' ' | '\u{a0}');
        (
            chars.saturating_add(1),
            separators.saturating_add(u32::from(separator)),
        )
    });
    clamp_px(glyphs + spacing.letter * chars as f32 + spacing.word * separators as f32)
}

/// Single characters' advances, measured once per render: a word that may
/// be cut anywhere is cut and sized character by character, on every
/// layout of its container.
#[derive(Debug, Default)]
pub struct Glyphs {
    known: HashMap<(FontId, u32, char), f32>,
}

/// The host, with the memo of single characters' advances.
pub struct Measure<'a> {
    pub host: &'a mut dyn Host,
    pub glyphs: &'a mut Glyphs,
}

impl Measure<'_> {
    /// The advance of `c` in `face` with `spacing`, as [`advance`] gives it.
    pub fn char(&mut self, face: &Face, spacing: Spacing, c: char) -> f32 {
        let key = (face.font, face.size.to_bits(), c);
        let glyph = match self.glyphs.known.get(&key) {
            Some(&glyph) => glyph,
            None => {
                let mut buffer = [0; 4];
                let text = c.encode_utf8(&mut buffer);
                let glyph = clamp_px(self.host.text_width(face.font, face.size, text)).max(0.0);
                self.glyphs.known.insert(key, glyph);
                glyph
            }
        };
        let separator = if matches!(c, ' ' | '\u{a0}') {
            spacing.word
        } else {
            0.0
        };
        clamp_px(glyph + spacing.letter + separator)
    }
}

/// Cuts one text item.
struct Cutter<'a, 'h> {
    host: &'h mut dyn Host,
    items: &'a Items,
    item: &'a Item,
    index: u32,
    style: &'a ComputedStyle,
    pieces: &'a mut Vec<Piece>,
}

impl Cutter<'_, '_> {
    fn cut(&mut self, opportunity_at: &mut impl FnMut(u32) -> bool) {
        let spaces = Spaces::of(self.style.inherited.white_space);
        let break_all = self.style.inherited.word_break == WordBreak::BreakAll;
        let break_spaces = self.style.inherited.white_space == WhiteSpace::BreakSpaces;
        let keep_all = self.style.inherited.word_break == WordBreak::KeepAll;
        let text = self.items.text(&self.item.text);
        let base = self.item.text.start;
        let mut start = base;
        let mut previous: Option<char> = None;
        for (offset, c) in text.char_indices() {
            let at = base.saturating_add(u32::try_from(offset).unwrap_or(u32::MAX));
            let Some(before) = previous.replace(c) else {
                continue;
            };
            let soft = (opportunity_at(at) && !(keep_all && self.keeps_together_at(at)))
                || (break_all && breaks::breaks_between_letters(before, c))
                || (break_spaces && before == ' ');
            let tab = !spaces.collapse && (c == '\t' || before == '\t');
            if soft || tab {
                self.piece(start..at, soft && spaces.wrap);
                start = at;
            }
        }
        let end = self.item.text.end;
        let soft = opportunity_at(end) && !(keep_all && self.keeps_together_at(end));
        self.piece(start..end, soft && spaces.wrap);
    }

    /// Whether `word-break: keep-all` forbids the break at `at`. It reads
    /// the whole container's text, as the characters around a break at an
    /// item's edge are in other items (`漢<span>&#x301;字</span>`).
    fn keeps_together_at(&self, at: u32) -> bool {
        let text = &self.items.text;
        let mut back = text.get(..at as usize).unwrap_or("").chars().rev();
        let after = text.get(at as usize..).and_then(|rest| rest.chars().next());
        // Blink judges a mark by the one character before it.
        let before = back.next().and_then(|c| {
            if breaks::is_mark(c) {
                back.next()
            } else {
                Some(c)
            }
        });
        before
            .zip(after)
            .is_some_and(|(before, after)| breaks::keeps_together(before, after))
    }

    fn piece(&mut self, text: Range<u32>, break_after: bool) {
        if text.is_empty() {
            return;
        }
        let spaces = Spaces::of(self.style.inherited.white_space);
        let spacing = Spacing::of(self.style);
        let face = self.item.face;
        let string = self.items.text(&text);
        let kind = if string == "\t" && !spaces.collapse {
            let space = advance(self.host, &face, spacing, " ");
            PieceKind::Tab(Tab {
                text,
                stops: clamp_px(space * TAB_SIZE),
                minimum: space / 2.0,
                break_after,
            })
        } else {
            let body = if spaces.collapse || spaces.hang {
                string.trim_end_matches(' ')
            } else {
                string
            };
            let body_end = text
                .start
                .saturating_add(u32::try_from(body.len()).unwrap_or(u32::MAX));
            let ending = string.get(body.len()..).unwrap_or("");
            PieceKind::Word(Word {
                width: advance(self.host, &face, spacing, body),
                space: advance(self.host, &face, spacing, ending),
                text,
                body_end,
                collapsible: spaces.collapse,
                break_after,
            })
        };
        self.pieces.push(Piece {
            item: self.index,
            kind,
        });
    }
}
