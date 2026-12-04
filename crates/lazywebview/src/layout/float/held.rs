//! Floats met while their container's top margin is still open: where
//! they go depends on margins that have not collapsed into it yet, so
//! Chrome positions them only once that top is resolved, which may be
//! inside a later sibling (`block-float-held`). Until then they are laid
//! out but unlinked; the box whose layout resolves the top links them
//! into its own fragment, so a float can end up a child of a box after it.

use super::{FloatContext, Room};
use crate::geom::{Point, Size};
use crate::layout::fragment::FragmentId;
use crate::limits::clamp_px;
use crate::style::{Clear, Float};

/// A float laid out but not placed yet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Held {
    pub fragment: FragmentId,
    pub side: Float,
    pub clear: Clear,
    /// Its margin box.
    pub size: Size,
    /// Its left and top margins: from the margin box to the border box.
    pub margin: Point,
    /// Its containing block's content box.
    pub within: Room,
}

impl FloatContext {
    /// Keeps `float` until [`release`](Self::release) places it.
    pub fn hold(&mut self, float: Held) {
        self.held.push(float);
    }

    /// Places the held floats, in document order, at `top` or below (and
    /// below the floats each one clears, §9.5.1 rule 10), and hands each
    /// one's fragment and border-box top-left to `link`.
    pub fn release(&mut self, top: f32, mut link: impl FnMut(FragmentId, Point)) {
        let held = std::mem::take(&mut self.held);
        for float in &held {
            let top = self.clear(float.clear, top);
            let at = self.place_within(float.side, float.size, top, float.within);
            let corner = Point {
                x: clamp_px(at.x + float.margin.x),
                y: clamp_px(at.y + float.margin.y),
            };
            link(float.fragment, corner);
        }
        // Keep the allocation for the next floats held.
        self.held = held;
        self.held.clear();
    }

    /// Whether a float waits for its container's top.
    pub fn holds(&self) -> bool {
        !self.held.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_floats_go_where_their_container_starts() {
        let mut floats = FloatContext::new(300.0);
        let float = |fragment, side| Held {
            fragment: FragmentId(fragment),
            side,
            clear: Clear::None,
            size: Size {
                width: 40.0,
                height: 10.0,
            },
            margin: Point { x: -5.0, y: -5.0 },
            within: Room {
                left: 8.0,
                width: 200.0,
            },
        };
        floats.hold(float(1, Float::Left));
        floats.hold(float(2, Float::Right));
        assert!(floats.holds());
        let mut linked = Vec::new();
        floats.release(20.0, |fragment, at| linked.push((fragment, at)));
        assert!(!floats.holds());
        assert_eq!(
            linked,
            [
                (FragmentId(1), Point { x: 3.0, y: 15.0 }),
                (FragmentId(2), Point { x: 163.0, y: 15.0 })
            ]
        );
        assert_eq!(floats.bottom(), 30.0);
    }
}
