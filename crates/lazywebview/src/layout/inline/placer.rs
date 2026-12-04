//! Floats met among a container's lines, placed through the
//! [`FloatContext`] beside the line they are met on or below it, and the
//! room the floats leave each line.

use super::Prepared;
use super::wrap::{Floats, Kind, Placed};
use crate::geom::{Point, Size};
use crate::layout::context::Laid;
use crate::layout::float::{FloatContext, Held, Room};
use crate::layout::fragment::Child;
use crate::limits::clamp_px;

/// Places the floats met among the lines.
pub struct Placer<'a, 'o> {
    pub floats: &'a mut FloatContext,
    pub atoms: &'a [Option<Laid>],
    pub prepared: &'a Prepared,
    pub styles: &'a crate::style::Styles,
    pub origin: Point,
    pub width: f32,
    /// The container has no line box and its top margin is still open:
    /// its floats wait for block layout to know where it starts.
    pub hold: bool,
    /// The current line's top, from the content box.
    pub top: f32,
    /// The current line's left edge and width.
    pub room: (f32, f32),
    /// Floats that did not fit beside their line: placed below it.
    pub deferred: Vec<u32>,
    pub out: &'o mut Vec<Child>,
}

impl Placer<'_, '_> {
    /// Starts a line at `top`: places the floats left from the line before
    /// and finds the room beside them over `height`.
    pub fn start_line(&mut self, top: f32, height: f32) {
        self.top = top;
        for item in std::mem::take(&mut self.deferred) {
            self.place(item);
        }
        self.room = self.room_at(height);
    }

    /// The container's content box, as the floats see it.
    fn within(&self) -> Room {
        Room {
            left: self.origin.x,
            width: self.width,
        }
    }

    /// Whether floats narrow the current line.
    pub fn narrowed(&self) -> bool {
        self.room.1 < self.width
    }

    /// The first top from the current line's down where `width` fits
    /// beside the floats over `height`, from the content box: where a line
    /// whose content is that wide goes (CSS 2.1 §9.5).
    pub fn fit(&self, width: f32, height: f32) -> f32 {
        let size = Size { width, height };
        let top = clamp_px(self.origin.y + self.top);
        let (y, _) = self.floats.fit(top, size, self.within());
        clamp_px(y - self.origin.y).max(self.top)
    }

    fn room_at(&self, height: f32) -> (f32, f32) {
        let room: Room = self.floats.room(clamp_px(self.origin.y + self.top), height);
        let left = clamp_px(room.left - self.origin.x).clamp(0.0, self.width);
        let right = clamp_px(room.left + room.width - self.origin.x).min(self.width);
        (left, (right - left).max(0.0))
    }

    fn place(&mut self, item: u32) {
        let Some(item_ref) = self.prepared.items.items.get(item as usize) else {
            return;
        };
        let Some(laid) = self.atoms.get(item as usize).copied().flatten() else {
            return;
        };
        let style = self.styles.get(item_ref.style);
        let size = Size {
            width: clamp_px(laid.size.width + laid.margin.left + laid.margin.right).max(0.0),
            height: clamp_px(laid.size.height + laid.margin.top + laid.margin.bottom).max(0.0),
        };
        if self.hold {
            self.floats.hold(Held {
                fragment: laid.fragment,
                side: style.float,
                clear: style.clear,
                size,
                margin: Point {
                    x: laid.margin.left,
                    y: laid.margin.top,
                },
                within: self.within(),
            });
            return;
        }
        let top = self
            .floats
            .clear(style.clear, clamp_px(self.origin.y + self.top));
        let at = self
            .floats
            .place_within(style.float, size, top, self.within());
        self.out.push(Child {
            offset: Point {
                x: clamp_px(at.x - self.origin.x + laid.margin.left),
                y: clamp_px(at.y - self.origin.y + laid.margin.top),
            },
            fragment: laid.fragment,
        });
    }

    /// The top of the line after `placed`, which a `<br clear>` ending it
    /// moves below the floats it clears.
    pub fn clear_after(&self, placed: &[Placed], y: f32) -> f32 {
        let clear = placed
            .iter()
            .rev()
            .find(|piece| piece.kind == Kind::Break)
            .and_then(|piece| self.prepared.items.items.get(piece.item as usize))
            .map(|item| self.styles.get(item.style).clear);
        match clear {
            Some(clear) => {
                let cleared = self.floats.clear(clear, clamp_px(self.origin.y + y));
                clamp_px(cleared - self.origin.y).max(y)
            }
            None => y,
        }
    }
}

impl Floats for Placer<'_, '_> {
    fn float(&mut self, item: u32, now: bool) -> Option<(f32, f32)> {
        if !now {
            self.deferred.push(item);
            return None;
        }
        self.place(item);
        self.room = self.room_at(0.0);
        Some(self.room)
    }
}
