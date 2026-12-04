//! Floats (track C4): CSS 2.1 §9.5, §9.5.1 (placement), §9.5.2
//! (clearance), matched to Chrome where they differ.
//!
//! A [`FloatContext`] holds the floats placed so far in one block
//! formatting context, in coordinates relative to that context root's
//! content-box top-left. Block layout (C1) creates one per formatting
//! context root, places floats among blocks and asks for clearance; inline
//! layout (C2) asks it how much room a line has and places floats met
//! inside a line. A float's own box is laid out through
//! [`LayoutContext::layout`](super::LayoutContext::layout) with
//! [`Sizing::FitContent`](super::context::Sizing); the context only
//! decides where its margin box goes, so it never lays anything out.
//!
//! Each side's floats are bands of height ([`side`]): a query is a binary
//! search plus the bands it covers, recording a float is amortised
//! constant work, and placing one walks down past each band at most once
//! over a render, so a page of many floats stays near linear.

mod held;
mod side;
#[cfg(test)]
mod tests;

pub use self::held::Held;
use self::side::{Side, Window};
use crate::geom::{Point, Size};
use crate::limits::{MAX_COORDINATE, clamp_px};
use crate::style::{Clear, Float};

/// A horizontal stretch of the formatting context: the room left by floats
/// over a stretch of height, or a containing block's content box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    /// From the context's left edge to where content may start.
    pub left: f32,
    /// How wide the content may be.
    pub width: f32,
}

impl Room {
    fn sanitised(self) -> Self {
        Room {
            left: clamp_px(self.left),
            width: clamp_px(self.width).max(0.0),
        }
    }

    fn right(self) -> f32 {
        clamp_px(self.left + self.width)
    }
}

/// The floats of one block formatting context.
#[derive(Debug, Clone, PartialEq)]
pub struct FloatContext {
    width: f32,
    left: Side,
    right: Side,
    /// The top of the last float placed: no later float goes higher
    /// (§9.5.1 rule 5).
    floor: f32,
    /// Floats waiting for their container's top ([`held`]), in document
    /// order.
    held: Vec<Held>,
}

impl FloatContext {
    /// A context whose content box is `width` wide.
    pub fn new(width: f32) -> Self {
        FloatContext {
            width: clamp_px(width).max(0.0),
            left: Side::default(),
            right: Side::default(),
            floor: -MAX_COORDINATE,
            held: Vec::new(),
        }
    }

    /// The room for content from `top` to `top + height` (at `top` alone
    /// when `height` is 0): what a line box or a block that establishes a
    /// formatting context may use. Where no float is in the way it is the
    /// whole content box, exactly.
    pub fn room(&self, top: f32, height: f32) -> Room {
        let top = clamp_px(top);
        let end = clamp_px(top + clamp_px(height));
        let within = self.content_box();
        let left = self.left.over(top, end).map(|reach| (reach, end));
        let right = self.right.over(top, end).map(|reach| (reach, end));
        Limits::of(left, right, within).room()
    }

    /// Places a float whose margin box is `size` on `side`, no higher than
    /// `top`, within the context root's content box; records it and returns
    /// its margin box's top-left. See [`place_within`](Self::place_within).
    pub fn place(&mut self, side: Float, size: Size, top: f32) -> Point {
        self.place_within(side, size, top, self.content_box())
    }

    /// Places a float whose margin box is `size` on `side`, no higher than
    /// `top` nor than any float placed before, inside its containing
    /// block's content box `within` (in this context's coordinates); records
    /// it and returns its margin box's top-left.
    ///
    /// It goes as high as it fits beside the floats already there, then as
    /// far to its side as it can. One wider than every room it meets goes
    /// where no float narrows `within`, against its side, and overflows the
    /// other edge: a right float off the left one, as Chrome does
    /// (`block-float-edges`). `Float::None` is placed as a left float.
    pub fn place_within(&mut self, side: Float, size: Size, top: f32, within: Room) -> Point {
        let width = clamp_px(size.width).max(0.0);
        let height = clamp_px(size.height).max(0.0);
        let top = clamp_px(top).max(self.floor);
        // At or below every float's top, floats only end going down, so the
        // room over the float's whole height is the room at its top.
        let (y, room, _) = self.first_fit(top, 0.0, width, within.sanitised());
        let bottom = clamp_px(y + height);
        self.floor = y;
        match side {
            Float::Right => {
                let x = clamp_px(room.left + room.width - width);
                self.right.add(y, bottom, -x);
                Point { x, y }
            }
            Float::Left | Float::None => {
                let x = room.left;
                self.left.add(y, bottom, clamp_px(x + width));
                Point { x, y }
            }
        }
    }

    /// Where a box that may not overlap floats (one that establishes a
    /// formatting context, a table, a replaced element, §9.5) goes inside
    /// `within` when its margin box is `size`: the highest top from `top`
    /// down at which it fits beside the floats over its whole height, and
    /// the room there. One that fits nowhere goes where no float narrows
    /// `within`. Its width must come from its own `width` or its intrinsic
    /// sizes, never from a trial layout.
    pub fn fit(&self, top: f32, size: Size, within: Room) -> (f32, Room) {
        let width = clamp_px(size.width).max(0.0);
        let height = clamp_px(size.height).max(0.0);
        let (y, room, _) = self.first_fit(clamp_px(top), height, width, within.sanitised());
        (y, room)
    }

    /// The lowest a box with `clear` may start at, given it would start at
    /// `top`: `top` itself when no float of that side is lower.
    pub fn clear(&self, clear: Clear, top: f32) -> f32 {
        let top = clamp_px(top);
        let lowest = match clear {
            Clear::None => None,
            Clear::Left => self.left.lowest(),
            Clear::Right => self.right.lowest(),
            Clear::Both => pick(self.left.lowest(), self.right.lowest(), f32::max),
        };
        match lowest {
            Some(lowest) if lowest > top => lowest,
            _ => top,
        }
    }

    /// The bottom of the lowest float's margin box, 0 without floats: a
    /// formatting context root's auto height includes its floats
    /// (§10.6.7).
    pub fn bottom(&self) -> f32 {
        pick(self.left.lowest(), self.right.lowest(), f32::max)
            .unwrap_or(0.0)
            .max(0.0)
    }

    fn content_box(&self) -> Room {
        Room {
            left: 0.0,
            width: self.width,
        }
    }

    /// The first top from `top` down where `width` fits inside `within`
    /// over `height`, and the room there; failing that, the first top where
    /// no float narrows `within`. Each step moves below the float reaching
    /// furthest on a side that narrows the room, and a window per side
    /// keeps that float at hand, so a walk past `n` bands is `O(n)` however
    /// tall the box. Also returns that work: bands looked at plus steps.
    fn first_fit(&self, top: f32, height: f32, width: f32, within: Room) -> (f32, Room, usize) {
        let mut left = Window::new(&self.left, top);
        let mut right = Window::new(&self.right, top);
        let mut y = top;
        let mut steps = 0usize;
        loop {
            steps = steps.saturating_add(1);
            let end = clamp_px(y + height);
            left.slide(y, end);
            right.slide(y, end);
            let limits = Limits::of(left.furthest(), right.furthest(), within);
            let work = steps
                .saturating_add(left.entered)
                .saturating_add(right.entered);
            if limits.right - limits.left >= width || limits.next.is_none() {
                return (y, limits.room(), work);
            }
            match limits.next {
                Some(next) if next > y => y = next,
                _ => return (y, limits.room(), work),
            }
        }
    }
}

/// The edges floats leave inside a containing block over a stretch of
/// height.
struct Limits {
    left: f32,
    /// May be left of `left` where floats overlap.
    right: f32,
    /// Where the floats narrowing the room there end: the first place it
    /// may grow. `None` when no float narrows it.
    next: Option<f32>,
}

impl Limits {
    /// From the furthest reach and its bottom on each side.
    fn of(left: Option<(f32, f32)>, right: Option<(f32, f32)>, within: Room) -> Self {
        let (inner_left, inner_right) = (within.left, within.right());
        let left = left.filter(|&(reach, _)| reach > inner_left);
        let right = right.filter(|&(reach, _)| -reach < inner_right);
        Limits {
            left: left.map_or(inner_left, |(reach, _)| reach),
            right: right.map_or(inner_right, |(reach, _)| -reach),
            next: pick(
                left.map(|(_, end)| end),
                right.map(|(_, end)| end),
                f32::min,
            ),
        }
    }

    fn room(&self) -> Room {
        Room {
            left: self.left,
            width: (self.right - self.left).max(0.0),
        }
    }
}

/// `both` of the two when there are two, else the one there is.
fn pick(a: Option<f32>, b: Option<f32>, both: fn(f32, f32) -> f32) -> Option<f32> {
    match (a, b) {
        (Some(a), Some(b)) => Some(both(a, b)),
        (a, b) => a.or(b),
    }
}
