//! The visual order of a line in a right-to-left container: the Unicode
//! bidirectional algorithm (UAX #9) cut down to whole pieces, as the
//! corpus needs it (rows of inline-blocks swapped with `dir=rtl`, Latin
//! text in an `rtl` block).
//!
//! Each piece is left-to-right (L: its first strong character is), right-
//! to-left (R), a number (its first digit comes before any strong
//! character) or neutral (spaces, punctuation, atomic inlines, breaks). A
//! number after L is L (W7). A neutral between two L is L, else it takes
//! the line's direction, R, a number counting as R on either side (N1, N2).
//! L and numbers are at level 2, the rest at 1, so the line is reversed but
//! for its runs of L and numbers (L2).
//!
//! An inline box is one unit, of its first strong piece's class, whose
//! contents are ordered in the same way inside it with the box's resolved
//! direction at their edges (Chrome reverses two images in a link,
//! `inline-rtl-text`). An `ltr` inline box in `rtl` text is an isolate, as
//! `dir` makes it in Chrome: neutral outside, in logical order inside.
//!
//! Not handled: the order of characters inside a piece (the host draws a
//! piece's text as given), right-to-left text in an `ltr` container,
//! `unicode-bidi` and embeddings, a run of spaces inside a piece taking the
//! direction around it, Arabic numbers, and mirrored brackets. An inline
//! box split by a reversal stays in one piece; Chrome reports one text
//! rect per bidi run where this gives one per reversed piece.

use super::items::Items;
use super::wrap::{Kind, Placed};
use crate::style::{Direction, Styles};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    Left,
    Right,
    Number,
    Neutral,
}

/// A piece, or an inline box with everything in it, in one sequence.
#[derive(Debug, Clone, Copy)]
struct Unit {
    start: usize,
    end: usize,
    class: Class,
    /// For a neutral: the class of the last unit before it that is not,
    /// a number counting as `Right`.
    before: Class,
}

/// A run of placed pieces to order: the line, or an inline box's inside.
#[derive(Debug, Clone, Copy)]
struct Sequence {
    start: usize,
    end: usize,
    /// Where its pieces go in the visual order.
    out: usize,
    /// The direction at its edges.
    edge: Class,
}

/// Buffers kept from line to line.
#[derive(Debug, Default)]
pub struct Reorder {
    /// Per placed piece: past the end of the unit it starts.
    ends: Vec<usize>,
    /// Per placed piece: the class of the first strong piece from it on.
    first: Vec<(usize, Class)>,
    open: Vec<usize>,
    units: Vec<Unit>,
    work: Vec<Sequence>,
    visual: Vec<usize>,
    pieces: Vec<Placed>,
}

/// What classifying a piece reads.
pub struct Parts<'a> {
    pub items: &'a Items,
    pub styles: &'a Styles,
}

impl Reorder {
    /// Puts the pieces of a line of an `rtl` container in visual order,
    /// left to right.
    pub fn line(&mut self, parts: &Parts<'_>, placed: &mut Vec<Placed>) {
        let count = placed.len();
        self.match_boxes(placed);
        self.first.clear();
        self.first.resize(count + 1, (count, Class::Neutral));
        for index in (0..count).rev() {
            let class = placed.get(index).map_or(Class::Neutral, |p| leaf(parts, p));
            let next = self.first.get(index + 1).copied();
            if let Some(slot) = self.first.get_mut(index) {
                *slot = match (class, next) {
                    (Class::Neutral, Some(next)) => next,
                    _ => (index, class),
                };
            }
        }
        self.visual.clear();
        self.visual.resize(count, 0);
        self.work.clear();
        self.work.push(Sequence {
            start: 0,
            end: count,
            out: 0,
            edge: Class::Right,
        });
        while let Some(sequence) = self.work.pop() {
            self.order(parts, placed, sequence);
        }
        self.pieces.clear();
        self.pieces
            .extend(self.visual.iter().filter_map(|&i| placed.get(i).cloned()));
        std::mem::swap(placed, &mut self.pieces);
    }

    /// Finds where each inline box's unit ends. A close with no open (or
    /// an open with no close) on the line is a unit of its own.
    fn match_boxes(&mut self, placed: &[Placed]) {
        self.ends.clear();
        self.ends.extend(1..=placed.len());
        self.open.clear();
        for (index, piece) in placed.iter().enumerate() {
            match piece.kind {
                Kind::Open { .. } => self.open.push(index),
                Kind::Close { .. } => {
                    if let Some(open) = self.open.pop()
                        && let Some(end) = self.ends.get_mut(open)
                    {
                        *end = index + 1;
                    }
                }
                _ => {}
            }
        }
    }

    /// Orders one sequence into `visual`, queueing the inline boxes in it.
    fn order(&mut self, parts: &Parts<'_>, placed: &[Placed], sequence: Sequence) {
        self.units.clear();
        let mut start = sequence.start;
        while start < sequence.end {
            let end = self
                .ends
                .get(start)
                .copied()
                .unwrap_or(start + 1)
                .clamp(start + 1, sequence.end);
            let class = self.unit_class(parts, placed, start, end);
            self.units.push(Unit {
                start,
                end,
                class,
                before: Class::Neutral,
            });
            start = end;
        }
        resolve(&mut self.units, sequence.edge);
        let mut out = sequence.out;
        let mut index = self.units.len();
        while index > 0 {
            let mut run = index - 1;
            if self.units.get(run).is_some_and(|u| u.class == Class::Left) {
                while run > 0
                    && self
                        .units
                        .get(run - 1)
                        .is_some_and(|u| u.class == Class::Left)
                {
                    run -= 1;
                }
            }
            for unit in run..index {
                let Some(unit) = self.units.get(unit).copied() else {
                    continue;
                };
                self.place(parts, placed, unit, out);
                out += unit.end - unit.start;
            }
            index = run;
        }
    }

    fn unit_class(&self, parts: &Parts<'_>, placed: &[Placed], start: usize, end: usize) -> Class {
        if end - start < 2 {
            return placed.get(start).map_or(Class::Neutral, |p| leaf(parts, p));
        }
        if is_isolate(parts, placed, start) {
            return Class::Neutral;
        }
        match self.first.get(start + 1) {
            Some(&(at, class)) if at < end => class,
            _ => Class::Neutral,
        }
    }

    /// Writes `unit` at `out`: a piece, or an inline box's open and close
    /// around its inside, which is ordered later.
    fn place(&mut self, parts: &Parts<'_>, placed: &[Placed], unit: Unit, out: usize) {
        let last = out + (unit.end - unit.start) - 1;
        if let Some(slot) = self.visual.get_mut(out) {
            *slot = unit.start;
        }
        if unit.end - unit.start < 2 {
            return;
        }
        if let Some(slot) = self.visual.get_mut(last) {
            *slot = unit.end - 1;
        }
        let inside = (unit.start + 1, unit.end - 1);
        if is_isolate(parts, placed, unit.start) {
            for (offset, index) in (inside.0..inside.1).enumerate() {
                if let Some(slot) = self.visual.get_mut(out + 1 + offset) {
                    *slot = index;
                }
            }
            return;
        }
        self.work.push(Sequence {
            start: inside.0,
            end: inside.1,
            out: out + 1,
            edge: unit.class,
        });
    }
}

/// Resolves the numbers and neutrals of a sequence: each unit ends up
/// `Left` (level 2: L and numbers) or `Right` (level 1).
fn resolve(units: &mut [Unit], edge: Class) {
    let mut strong = edge;
    let mut previous = edge;
    for unit in units.iter_mut() {
        match unit.class {
            Class::Number if strong == Class::Left => unit.class = Class::Left,
            Class::Left | Class::Right => strong = unit.class,
            _ => {}
        }
        match unit.class {
            Class::Neutral => unit.before = previous,
            Class::Number => previous = Class::Right,
            class => previous = class,
        }
    }
    let mut next = edge;
    for unit in units.iter_mut().rev() {
        match unit.class {
            Class::Neutral if unit.before == Class::Left && next == Class::Left => {
                unit.class = Class::Left;
            }
            Class::Neutral => unit.class = Class::Right,
            Class::Number => {
                next = Class::Right;
                unit.class = Class::Left;
            }
            class => next = class,
        }
    }
}

/// An `ltr` inline box in `rtl` text.
fn is_isolate(parts: &Parts<'_>, placed: &[Placed], start: usize) -> bool {
    placed
        .get(start)
        .filter(|piece| matches!(piece.kind, Kind::Open { .. }))
        .and_then(|piece| parts.items.items.get(piece.item as usize))
        .is_some_and(|item| parts.styles.get(item.style).inherited.direction == Direction::Ltr)
}

/// A single piece's class: text by its first strong character or digit.
fn leaf(parts: &Parts<'_>, piece: &Placed) -> Class {
    let Kind::Text(range) = &piece.kind else {
        return Class::Neutral;
    };
    parts
        .items
        .text(range)
        .chars()
        .find_map(|c| match Direction::of_char(c) {
            Some(Direction::Ltr) => Some(Class::Left),
            Some(Direction::Rtl) => Some(Class::Right),
            None if c.is_numeric() => Some(Class::Number),
            None => None,
        })
        .unwrap_or(Class::Neutral)
}
