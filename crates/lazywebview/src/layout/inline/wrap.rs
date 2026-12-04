//! Line breaking: which pieces go on each line (CSS Text 3 §5, §6).
//!
//! Greedy, as browsers do: pieces are added while they fit; when one does
//! not, the line ends at the last break opportunity on it and what came
//! after it starts the next line. A piece is only ever re-examined once,
//! after such a rewind, so breaking is linear in the content. With no
//! opportunity on the line the overflowing word stays, unless
//! `overflow-wrap`/`word-break` let it be cut between characters.
//!
//! Inline boxes that span a break are closed at the end of one line and
//! opened again at the start of the next, without the edges (margin,
//! border, padding) of the side that was cut.

use std::ops::Range;

use super::Prepared;
use super::items::{Item, ItemKind};
use super::pieces::{Measure, Piece, PieceKind, Spacing, Word};
use crate::limits::clamp_px;
use crate::style::{OverflowWrap, Styles, WordBreak};

/// Slack when deciding whether a width fits, for sums of fractional
/// advances.
const EPSILON: f32 = 1.0 / 128.0;

/// A piece's part on one line.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub item: u32,
    pub kind: Kind,
    /// Its advance on the line, before justification.
    pub width: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// Text (of a word or a tab): what of it is on this line, trailing
    /// spaces that collapse at the line end already cut off.
    Text(Range<u32>),
    /// An inline box starts; `edge` unless it started on an earlier line.
    Open {
        edge: bool,
    },
    /// An inline box ends; `edge` unless it continues on the next line.
    Close {
        edge: bool,
    },
    Atomic,
    Break,
    Newline,
}

/// How a line ended, and how wide its content is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    /// The advance of its content from the line's start, indent included,
    /// without the spaces that collapse or hang at its end.
    pub width: f32,
    /// Preserved spaces hanging past `width` (`pre-wrap`).
    pub hang: f32,
    /// It ends at a `<br>` or preserved newline.
    pub forced: bool,
    /// Nothing comes after it.
    pub last: bool,
}

/// Where a float met on a line goes.
pub trait Floats {
    /// Places the float `item`, now beside this line if `now`, else after
    /// it. Returns the line's new left edge and width when it changed.
    fn float(&mut self, item: u32, now: bool) -> Option<(f32, f32)>;
}

/// A point the line could break at, to rewind to.
#[derive(Debug, Clone, Copy)]
struct Mark {
    placed: usize,
    position: usize,
    partial: Option<(u32, f32)>,
}

/// Lays pieces into lines, one line per call.
pub struct Breaker {
    /// The next piece.
    position: usize,
    /// Inside the word at `position`: where its rest starts, and the rest's
    /// body width.
    partial: Option<(u32, f32)>,
    /// Items of the inline boxes open at the start of the next line.
    open: Vec<u32>,
    /// Pieces before this are floats already placed: a rewind past one
    /// leaves it where it went.
    floated: usize,
    /// Past the fragment budget: boxes open at a line's start are not
    /// opened again on it, so a line costs its own pieces, not the depth.
    flat: bool,
}

/// What the breaker reads.
pub struct Context<'a> {
    pub prepared: &'a Prepared,
    pub styles: &'a Styles,
    /// Per item: an inline box's start (on `Open`) or end (on `Close`)
    /// edges, an atomic inline's or float's margin-box width.
    pub widths: &'a [f32],
}

impl Context<'_> {
    fn item(&self, index: u32) -> Option<&Item> {
        self.prepared.items.items.get(index as usize)
    }

    fn width(&self, index: u32) -> f32 {
        self.widths.get(index as usize).copied().unwrap_or(0.0)
    }

    /// Whether the item's words may be cut between any two characters.
    fn cuts_anywhere(&self, index: u32) -> bool {
        self.item(index).is_some_and(|item| {
            let style = self.styles.get(item.style);
            style.inherited.overflow_wrap != OverflowWrap::Normal
                || style.inherited.word_break == WordBreak::BreakWord
        })
    }
}

impl Breaker {
    pub fn new() -> Breaker {
        Breaker {
            position: 0,
            partial: None,
            open: Vec::new(),
            floated: 0,
            flat: false,
        }
    }

    /// Stops carrying inline boxes over from line to line.
    pub fn flatten(&mut self) {
        self.flat = true;
        self.open.clear();
    }

    pub fn is_flat(&self) -> bool {
        self.flat
    }

    /// Whether every piece is on a line.
    pub fn done(&self, cx: &Context<'_>) -> bool {
        self.position >= cx.prepared.pieces.len()
    }

    /// Fills `out` with the next line, `available` px wide with content
    /// starting `indent` px in. `None` when every piece is placed.
    pub fn next_line(
        &mut self,
        cx: &Context<'_>,
        measure: &mut Measure<'_>,
        floats: &mut dyn Floats,
        mut available: f32,
        indent: f32,
        out: &mut Vec<Placed>,
    ) -> Option<Line> {
        if self.done(cx) {
            return None;
        }
        out.clear();
        out.extend(self.open.iter().map(|&item| Placed {
            item,
            kind: Kind::Open { edge: false },
            width: 0.0,
        }));
        let mut x = indent;
        let mut mark: Option<Mark> = None;
        let mut content = false;
        let mut overflowing = false;
        let mut forced = false;
        while let Some(piece) = cx.prepared.pieces.get(self.position) {
            let Piece { item, kind } = piece;
            let item = *item;
            match kind {
                PieceKind::Word(word) => {
                    let (start, body) = self
                        .partial
                        .filter(|&(at, _)| at > word.text.start)
                        .unwrap_or((word.text.start, word.width));
                    if !overflowing && x + body > available + EPSILON {
                        if let Some(at) = mark {
                            self.rewind(cx, at, out);
                            break;
                        }
                        if cx.cuts_anywhere(item) {
                            let cut =
                                cut_word(cx, measure, item, word, start, available - x, content);
                            if let Some((end, used)) = cut {
                                out.push(Placed {
                                    item,
                                    kind: Kind::Text(start..end),
                                    width: used,
                                });
                                self.partial = Some((end, (body - used).max(0.0)));
                                break;
                            }
                            if content {
                                break;
                            }
                        }
                        overflowing = true;
                    }
                    self.partial = None;
                    self.position += 1;
                    let width = clamp_px(body + word.space);
                    out.push(Placed {
                        item,
                        kind: Kind::Text(start..word.text.end),
                        width,
                    });
                    x = clamp_px(x + width);
                    content |= start < word.text.end;
                    if word.break_after {
                        if overflowing {
                            self.take_closes(cx, out);
                            break;
                        }
                        mark = Some(self.mark(out));
                    }
                }
                PieceKind::Tab(tab) => {
                    let width = tab.advance(x);
                    if !overflowing && content && x + width > available + EPSILON {
                        if let Some(at) = mark {
                            self.rewind(cx, at, out);
                            break;
                        }
                        overflowing = true;
                    }
                    self.position += 1;
                    out.push(Placed {
                        item,
                        kind: Kind::Text(tab.text.clone()),
                        width,
                    });
                    x = clamp_px(x + width);
                    content = true;
                    if tab.break_after {
                        if overflowing {
                            self.take_closes(cx, out);
                            break;
                        }
                        mark = Some(self.mark(out));
                    }
                }
                PieceKind::Atomic { break_after } => {
                    let width = cx.width(item);
                    if !overflowing && content && x + width > available + EPSILON {
                        if let Some(at) = mark {
                            self.rewind(cx, at, out);
                            break;
                        }
                        if cx.cuts_anywhere(item) {
                            break;
                        }
                        overflowing = true;
                    }
                    self.position += 1;
                    out.push(Placed {
                        item,
                        kind: Kind::Atomic,
                        width,
                    });
                    x = clamp_px(x + width);
                    content = true;
                    if *break_after {
                        if overflowing {
                            self.take_closes(cx, out);
                            break;
                        }
                        mark = Some(self.mark(out));
                    }
                }
                PieceKind::Open | PieceKind::Close => {
                    self.position += 1;
                    let width = cx.width(item);
                    let kind = if matches!(kind, PieceKind::Open) {
                        Kind::Open { edge: true }
                    } else {
                        Kind::Close { edge: true }
                    };
                    out.push(Placed { item, kind, width });
                    x = clamp_px(x + width);
                }
                PieceKind::Break | PieceKind::Newline => {
                    self.position += 1;
                    let kind = if matches!(kind, PieceKind::Break) {
                        Kind::Break
                    } else {
                        Kind::Newline
                    };
                    out.push(Placed {
                        item,
                        kind,
                        width: 0.0,
                    });
                    self.take_closes(cx, out);
                    forced = true;
                    break;
                }
                PieceKind::Float => {
                    let placed = self.position < self.floated;
                    self.position += 1;
                    if placed {
                        continue;
                    }
                    self.floated = self.position;
                    let now = !content || x + cx.width(item) <= available + EPSILON;
                    if let Some((_, width)) = floats.float(item, now) {
                        available = width;
                    }
                }
            }
        }
        Some(self.finish(cx, out, forced, indent))
    }

    fn mark(&self, out: &[Placed]) -> Mark {
        Mark {
            placed: out.len(),
            position: self.position,
            partial: self.partial,
        }
    }

    /// Goes back to `mark`, keeping the box ends that follow it on this
    /// line.
    fn rewind(&mut self, cx: &Context<'_>, mark: Mark, out: &mut Vec<Placed>) {
        out.truncate(mark.placed);
        self.position = mark.position;
        self.partial = mark.partial;
        self.take_closes(cx, out);
    }

    /// Puts the box ends at the current position on this line.
    fn take_closes(&mut self, cx: &Context<'_>, out: &mut Vec<Placed>) {
        while let Some(Piece {
            item,
            kind: PieceKind::Close,
        }) = cx.prepared.pieces.get(self.position)
        {
            out.push(Placed {
                item: *item,
                kind: Kind::Close { edge: true },
                width: cx.width(*item),
            });
            self.position += 1;
        }
    }

    /// Ends the line in `out`: drops the spaces that collapse at its end,
    /// closes the boxes still open (they continue on the next line), and
    /// measures it.
    fn finish(
        &mut self,
        cx: &Context<'_>,
        out: &mut Vec<Placed>,
        forced: bool,
        indent: f32,
    ) -> Line {
        let hang = trim_end(cx, out);
        if !self.flat {
            self.carry_over(out);
        }
        let width = out
            .iter()
            .fold(indent, |sum, placed| clamp_px(sum + placed.width));
        Line {
            width: clamp_px(width - hang),
            hang,
            forced,
            last: self.done(cx),
        }
    }

    /// Closes the boxes still open at the end of `out` and keeps them to
    /// open again on the next line.
    fn carry_over(&mut self, out: &mut Vec<Placed>) {
        // `out` starts by opening again the boxes open before it, so
        // replaying it alone gives the boxes open after it.
        let mut open = std::mem::take(&mut self.open);
        open.clear();
        for placed in out.iter() {
            match placed.kind {
                Kind::Open { .. } => open.push(placed.item),
                Kind::Close { .. } => {
                    open.pop();
                }
                _ => {}
            }
        }
        for &item in open.iter().rev() {
            out.push(Placed {
                item,
                kind: Kind::Close { edge: false },
                width: 0.0,
            });
        }
        self.open = open;
    }
}

/// Removes the collapsible spaces at the end of the line in `out`
/// (CSS Text 3 §4.1.2), through box ends, empty boxes and the forced
/// break ending it, and returns the width of the spaces left hanging.
fn trim_end(cx: &Context<'_>, out: &mut [Placed]) -> f32 {
    for placed in out.iter_mut().rev() {
        let Kind::Text(text) = &mut placed.kind else {
            if matches!(
                placed.kind,
                Kind::Open { .. } | Kind::Close { .. } | Kind::Break | Kind::Newline
            ) {
                continue;
            }
            return 0.0;
        };
        let Some(word) = word_ending_at(cx, placed.item, text.end) else {
            return 0.0;
        };
        if text.end <= word.body_end || word.space <= 0.0 {
            return 0.0;
        }
        if !word.collapsible {
            return word.space;
        }
        let body_start = text.start.min(word.body_end);
        text.end = word.body_end.max(body_start);
        placed.width = clamp_px(placed.width - word.space).max(0.0);
        if text.end > text.start {
            return 0.0;
        }
    }
    0.0
}

/// The word of item `item` whose text ends at `end`.
fn word_ending_at<'a>(cx: &'a Context<'_>, item: u32, end: u32) -> Option<&'a Word> {
    let pieces = &cx.prepared.pieces;
    let index = pieces.partition_point(|piece| {
        piece.item < item || (piece.item == item && piece_end(piece) < end)
    });
    match pieces.get(index) {
        Some(Piece {
            item: found,
            kind: PieceKind::Word(word),
        }) if *found == item && word.text.end == end => Some(word),
        _ => None,
    }
}

fn piece_end(piece: &Piece) -> u32 {
    match &piece.kind {
        PieceKind::Word(word) => word.text.end,
        PieceKind::Tab(tab) => tab.text.end,
        _ => 0,
    }
}

/// Cuts `word` (from `start`) between characters so that it fits in
/// `room`: as many characters as fit, at least one if the line has no
/// content yet. Returns where the cut is and the advance before it, or
/// `None` if nothing goes on this line.
fn cut_word(
    cx: &Context<'_>,
    measure: &mut Measure<'_>,
    item: u32,
    word: &Word,
    start: u32,
    room: f32,
    content: bool,
) -> Option<(u32, f32)> {
    let item_ref: &Item = cx.item(item)?;
    if item_ref.kind != ItemKind::Text {
        return None;
    }
    let spacing = Spacing::of(cx.styles.get(item_ref.style));
    let body = cx.prepared.items.text(&(start..word.body_end));
    let mut used = 0.0;
    let mut end = start;
    for c in body.chars() {
        let advance = measure.char(&item_ref.face, spacing, c);
        let first = end == start;
        if used + advance > room + EPSILON && !(first && !content) {
            break;
        }
        used = clamp_px(used + advance);
        end = end.saturating_add(u32::try_from(c.len_utf8()).unwrap_or(1));
    }
    (end > start && end < word.body_end).then_some((end, used))
}
