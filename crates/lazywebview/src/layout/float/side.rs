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
    /// when `end <= top`), and where the first of the bands there ends:
    /// `None` where no float is.
    pub fn over(&self, top: f32, end: f32) -> Option<Reach> {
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
        settled
            .chain(open)
            .fold(None, |known: Option<Reach>, band| {
                Some(match known {
                    Some(known) => Reach {
                        reach: known.reach.max(band.reach),
                        first_end: known.first_end.min(band.bottom),
                    },
                    None => Reach {
                        reach: band.reach,
                        first_end: band.bottom,
                    },
                })
            })
    }
}

/// What [`Side::over`] found over a stretch of height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Reach {
    /// The furthest the side's floats reach there.
    pub reach: f32,
    /// The highest bottom among them: the first place the room may grow.
    pub first_end: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reach(side: &Side, top: f32, end: f32) -> Option<f32> {
        side.over(top, end).map(|found| found.reach)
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
        assert_eq!(side.over(0.0, 5.0).map(|f| f.first_end), Some(10.0));
        assert_eq!(side.lowest(), Some(100.0));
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
