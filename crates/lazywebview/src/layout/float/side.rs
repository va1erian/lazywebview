//! The floats of one side, kept as bands: stretches of height over which
//! the side's floats reach a fixed distance into the formatting context.
//!
//! A float is never placed above an earlier one (§9.5.1 rule 5), so below
//! the top of the last float placed on a side every float of that side has
//! already started: there the bands only end, and how far they reach can
//! only shrink going down. Those bands are `open` and change as floats are
//! added; the ones above are `settled` and never change again. Adding a
//! float therefore touches the open bands it covers and removes them, and
//! the total work over a render is linear in the number of floats.

use std::collections::VecDeque;

/// A stretch `[top, bottom)` of the context over which the side's floats
/// reach `reach`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Band {
    top: f32,
    bottom: f32,
    reach: f32,
}

/// One side's floats. What `reach` measures is the caller's: the left
/// side records margin-box right edges, the right side margin-box left
/// edges negated, so that on both sides the larger reach is the one that
/// narrows the room.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Side {
    /// Above the top of the side's last float, top to bottom.
    settled: Vec<Band>,
    /// From the top of the side's last float down, bottom-most first:
    /// contiguous, and reaching no further than the band above.
    open: Vec<Band>,
    /// The lowest margin-box bottom of the side's floats.
    lowest: Option<f32>,
}

impl Side {
    /// The lowest margin-box bottom of the side's floats, if it has any.
    pub fn lowest(&self) -> Option<f32> {
        self.lowest
    }

    /// Records a float whose margin box spans `top..bottom` and reaches
    /// `reach`. `top` is at or below the top of every float added before.
    pub fn add(&mut self, top: f32, bottom: f32, reach: f32) {
        self.lowest = Some(self.lowest.map_or(bottom, |lowest| lowest.max(bottom)));
        self.settle(top);
        if bottom <= top {
            // An empty float narrows nothing, though it still clears.
            return;
        }
        // Every open band starts at or below `top` and reaches no further
        // than the new float, which was placed beside them; `max` only
        // guards against rounding.
        let mut reach = reach;
        while let Some(band) = self.open.last_mut() {
            if band.bottom > bottom {
                if band.top < bottom {
                    reach = reach.max(band.reach);
                    band.top = bottom;
                }
                break;
            }
            reach = reach.max(band.reach);
            self.open.pop();
        }
        self.open.push(Band { top, bottom, reach });
    }

    /// Moves what lies above `top` from the open bands to the settled ones,
    /// splitting the band that straddles it.
    fn settle(&mut self, top: f32) {
        while let Some(band) = self.open.last_mut() {
            if band.top >= top {
                break;
            }
            if band.bottom > top {
                self.settled.push(Band {
                    bottom: top,
                    ..*band
                });
                band.top = top;
                break;
            }
            self.settled.push(*band);
            self.open.pop();
        }
    }

    /// How far the side's floats reach over `top..end` (at `top` alone
    /// when `end <= top`): `None` where no float is.
    pub fn over(&self, top: f32, end: f32) -> Option<f32> {
        let starts_in = |band: &Band| band.top < end || band.top <= top;
        let from = self.settled.partition_point(|band| band.bottom <= top);
        let settled = self
            .settled
            .get(from..)
            .unwrap_or(&[])
            .iter()
            .take_while(|band| starts_in(band));
        // Bottom-most first, so both tops and bottoms fall with the index.
        let below = self.open.partition_point(|band| band.bottom > top);
        let open = self.open.get(..below).unwrap_or(&[]);
        let first = open.partition_point(|band| !starts_in(band));
        let open = open.get(first..).unwrap_or(&[]).iter();
        settled.chain(open).map(|band| band.reach).reduce(f32::max)
    }

    /// The `index`th band from the top.
    fn band(&self, index: usize) -> Option<Band> {
        match index.checked_sub(self.settled.len()) {
            None => self.settled.get(index).copied(),
            Some(from_top) => {
                let from_bottom = self.open.len().checked_sub(from_top.saturating_add(1))?;
                self.open.get(from_bottom).copied()
            }
        }
    }

    /// The index from the top of the first band that ends below `top`.
    fn first_ending_below(&self, top: f32) -> usize {
        let settled = self.settled.partition_point(|band| band.bottom <= top);
        if settled < self.settled.len() {
            return settled;
        }
        let ended = self.open.len() - self.open.partition_point(|band| band.bottom > top);
        settled + ended
    }
}

/// A stretch of height sliding down one side's bands, which knows how far
/// the bands in it reach: a monotonic queue, so sliding past `n` bands is
/// `O(n)` however tall the stretch.
#[derive(Debug)]
pub(super) struct Window<'a> {
    side: &'a Side,
    /// The next band to come into the stretch.
    next: usize,
    /// Bands in the stretch, top to bottom, each reaching less far than
    /// the one before: the first reaches furthest.
    furthest: VecDeque<Band>,
    /// How many bands have come in: the work done so far.
    pub entered: usize,
}

impl<'a> Window<'a> {
    pub fn new(side: &'a Side, top: f32) -> Self {
        Window {
            side,
            next: side.first_ending_below(top),
            furthest: VecDeque::new(),
            entered: 0,
        }
    }

    /// Moves the stretch to `top..end` (`top` alone when `end <= top`).
    /// Both only ever grow.
    pub fn slide(&mut self, top: f32, end: f32) {
        while self.furthest.front().is_some_and(|band| band.bottom <= top) {
            self.furthest.pop_front();
        }
        while let Some(band) = self.side.band(self.next) {
            if !(band.top < end || band.top <= top) {
                break;
            }
            self.next = self.next.saturating_add(1);
            self.entered = self.entered.saturating_add(1);
            if band.bottom <= top {
                continue;
            }
            while self
                .furthest
                .back()
                .is_some_and(|last| last.reach <= band.reach)
            {
                self.furthest.pop_back();
            }
            self.furthest.push_back(band);
        }
    }

    /// How far the bands in the stretch reach, and where the furthest of
    /// them ends: the side's room cannot grow above that.
    pub fn furthest(&self) -> Option<(f32, f32)> {
        self.furthest.front().map(|band| (band.reach, band.bottom))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reach(side: &Side, top: f32, end: f32) -> Option<f32> {
        side.over(top, end)
    }

    #[test]
    fn bands_split_and_merge_as_floats_stack() {
        let mut side = Side::default();
        side.add(0.0, 100.0, 50.0);
        side.add(10.0, 30.0, 80.0);
        side.add(20.0, 40.0, 90.0);
        assert_eq!(reach(&side, 5.0, 5.0), Some(50.0));
        assert_eq!(reach(&side, 15.0, 15.0), Some(80.0));
        assert_eq!(reach(&side, 25.0, 25.0), Some(90.0));
        assert_eq!(reach(&side, 40.0, 40.0), Some(50.0));
        assert_eq!(reach(&side, 0.0, 12.0), Some(80.0));
        assert_eq!(reach(&side, 100.0, 120.0), None);
        assert_eq!(side.lowest(), Some(100.0));
    }

    #[test]
    fn a_window_tracks_the_furthest_band_in_it() {
        let mut side = Side::default();
        side.add(0.0, 100.0, 50.0);
        side.add(10.0, 30.0, 80.0);
        side.add(20.0, 40.0, 90.0);
        let mut window = Window::new(&side, 0.0);
        window.slide(0.0, 15.0);
        assert_eq!(window.furthest(), Some((80.0, 20.0)));
        window.slide(20.0, 35.0);
        assert_eq!(window.furthest(), Some((90.0, 40.0)));
        window.slide(40.0, 40.0);
        assert_eq!(window.furthest(), Some((50.0, 100.0)));
        window.slide(100.0, 200.0);
        assert_eq!(window.furthest(), None);
        assert_eq!(window.entered, 4);
        assert_eq!(Window::new(&side, 45.0).next, 3);
    }

    #[test]
    fn a_band_is_half_open() {
        let mut side = Side::default();
        side.add(10.0, 20.0, 30.0);
        assert_eq!(reach(&side, 0.0, 10.0), None);
        assert_eq!(reach(&side, 20.0, 30.0), None);
        assert_eq!(reach(&side, 10.0, 10.0), Some(30.0));
        assert_eq!(reach(&side, 19.0, 19.0), Some(30.0));
    }

    #[test]
    fn an_empty_float_clears_but_does_not_narrow() {
        let mut side = Side::default();
        side.add(10.0, 10.0, 30.0);
        assert_eq!(reach(&side, 10.0, 10.0), None);
        assert_eq!(side.lowest(), Some(10.0));
    }
}
