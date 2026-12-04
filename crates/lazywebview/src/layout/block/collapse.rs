//! Margin collapsing (CSS 2.1 §8.3.1) as one pass in document order.
//!
//! Adjoining margins become one distance: the largest positive margin plus
//! the most negative one. They are carried as a [`Strut`] until something
//! forces them to become a distance: a box with a border or padding on that
//! side, a line box, a box that establishes a formatting context, or
//! clearance. So a block whose top has no border or padding passes the
//! margins above it, and its own, down to its first child, and the strut
//! that finally resolves sits above *all* the boxes it collapsed through;
//! symmetrically at the bottom. A block with nothing in it that resolves a
//! margin and no height collapses *through*: its top and bottom margins
//! join the margins on either side.
//!
//! [`Cursor`] is a block container's side of this: where the next child
//! goes, in the container's content coordinates and in its formatting
//! context's (the coordinates floats and line boxes are placed in).

use crate::limits::clamp_px;
use crate::style::ComputedStyle;

/// Adjoining margins not yet turned into a distance.
///
/// In quirks mode the UA's margins on `p`, headings and lists are quirky
/// ([`ComputedStyle::margin_quirk`]): at the start of the body or of a
/// table cell, through any boxes that collapse into it, they are dropped,
/// and at a cell's end they do not count (Blink's `NGMarginStrut`,
/// `block-quirks-margins`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Strut {
    positive: f32,
    negative: f32,
    /// The largest quirky positive margin.
    quirky: f32,
    /// These margins are at the start of a quirky container: quirky ones
    /// joining them are dropped.
    quirky_start: bool,
}

impl Strut {
    /// One margin.
    pub fn of(margin: f32) -> Strut {
        let margin = clamp_px(margin);
        Strut {
            positive: margin.max(0.0),
            negative: margin.min(0.0),
            ..Strut::default()
        }
    }

    /// The top margin of a box styled `style`, `margin` px.
    pub fn top(style: &ComputedStyle, margin: f32) -> Strut {
        Strut::flagged(margin, style.margin_quirk[0])
    }

    /// The bottom margin of a box styled `style`, `margin` px.
    pub fn bottom(style: &ComputedStyle, margin: f32) -> Strut {
        Strut::flagged(margin, style.margin_quirk[1])
    }

    fn flagged(margin: f32, quirky: bool) -> Strut {
        let strut = Strut::of(margin);
        if !quirky {
            return strut;
        }
        Strut {
            positive: 0.0,
            quirky: strut.positive,
            ..strut
        }
    }

    /// These margins and `other`'s, collapsed together.
    pub fn join(self, other: Strut) -> Strut {
        let quirky_start = self.quirky_start || other.quirky_start;
        Strut {
            positive: self.positive.max(other.positive),
            negative: self.negative.min(other.negative),
            quirky: if quirky_start {
                0.0
            } else {
                self.quirky.max(other.quirky)
            },
            quirky_start,
        }
    }

    /// The same margins at the start of a quirky container.
    pub fn at_quirky_start(self) -> Strut {
        Strut {
            quirky: 0.0,
            quirky_start: true,
            ..self
        }
    }

    /// The same margins without the quirky ones: how they end a quirky
    /// container.
    pub fn without_quirky(self) -> Strut {
        Strut {
            quirky: 0.0,
            ..self
        }
    }

    /// The distance the margins make.
    pub fn resolve(self) -> f32 {
        clamp_px(self.positive.max(self.quirky) + self.negative)
    }
}

/// The margins above a child about to be laid out, and where they hang
/// from in formatting-context coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Above {
    pub strut: Strut,
    /// The y of the edge the strut hangs from: the bottom of the previous
    /// box or line, or the top of a parent's content box.
    pub edge: f32,
    /// For a box with clearance, where its border box goes whatever
    /// margins collapse into its top: clearance absorbs them (§9.5.2).
    pub pin: Option<f32>,
}

impl Above {
    /// Where a box's border-box top lands if `strut` resolves here.
    pub fn resolved(self, strut: Strut) -> f32 {
        self.pin
            .unwrap_or_else(|| clamp_px(self.edge + strut.resolve()))
    }
}

/// Where a block container is in laying out its children.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cursor {
    /// Whether the container's top margin may still collapse with what comes
    /// first inside it: it has no top border or padding, does not establish
    /// a formatting context, and nothing has resolved a margin yet.
    open: bool,
    /// While `open`, the edge the pending margins hang from (outside the
    /// container); after, the content-box top. Formatting-context y.
    edge: f32,
    /// Margins below the last box placed (while `open`, the container's own
    /// top margin and the margins that came in with it).
    pending: Strut,
    /// The bottom of the last box placed, from the content-box top.
    bottom: f32,
    /// Once the top is resolved: the margins above the container's border
    /// box, for its parent to resolve.
    top: Strut,
    /// While `open`, the [`Above::pin`] it came with.
    pin: Option<f32>,
}

/// A child as its parent's [`Cursor`] places it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    /// The margins above its border box, what was pending when it was laid
    /// out included (see [`Cursor::above`]).
    pub top: Strut,
    pub height: f32,
    pub bottom: Strut,
    /// It collapsed through: no height, top and bottom margins adjoin.
    pub through: bool,
}

impl Cursor {
    /// A container whose top margin collapses with its children's: `above`
    /// is what was pending outside it, `margin` its own top margin.
    pub fn open(above: Above, margin: Strut) -> Cursor {
        Cursor {
            open: true,
            edge: above.edge,
            pending: above.strut.join(margin),
            bottom: 0.0,
            top: Strut::default(),
            pin: above.pin,
        }
    }

    /// A container whose top border, padding or formatting context keeps
    /// its children's margins inside: `content_top` is its content box's
    /// formatting-context y, `top` the margins above its border box.
    pub fn closed(content_top: f32, top: Strut) -> Cursor {
        Cursor {
            open: false,
            edge: content_top,
            pending: Strut::default(),
            bottom: 0.0,
            top,
            pin: None,
        }
    }

    /// What is pending above the next child, to lay it out with.
    pub fn above(&self) -> Above {
        Above {
            strut: self.pending,
            edge: self.edge(),
            pin: self.pin.filter(|_| self.open),
        }
    }

    fn edge(&self) -> f32 {
        if self.open {
            self.edge
        } else {
            clamp_px(self.edge + self.bottom)
        }
    }

    /// The formatting-context y where the next content would start if the
    /// pending margins resolved now: where a float or a line goes.
    pub fn position(&self) -> f32 {
        self.above().resolved(self.pending)
    }

    /// The formatting-context y of the content-box top, as far as it is
    /// known (while the top is open it is where it lands if nothing more
    /// collapses into it).
    pub fn content_top(&self) -> f32 {
        if self.open {
            self.position()
        } else {
            self.edge
        }
    }

    /// Places `child` and returns its border-box top from the content-box
    /// top.
    pub fn place(&mut self, child: Placed) -> f32 {
        if child.through {
            let y = if self.open {
                0.0
            } else {
                clamp_px(self.bottom + child.top.resolve())
            };
            self.pending = child.top.join(child.bottom);
            return y;
        }
        let y = if self.open {
            self.edge = self.above().resolved(child.top);
            self.open = false;
            self.top = child.top;
            0.0
        } else {
            clamp_px(self.bottom + child.top.resolve())
        };
        self.bottom = clamp_px(y + child.height.max(0.0));
        self.pending = child.bottom;
        y
    }

    /// Places a child whose top has clearance: its border box goes at
    /// formatting-context y `at`, and nothing above collapses with its top
    /// margin (§9.5.2). Returns its border-box top from the content-box top.
    pub fn place_cleared(&mut self, at: f32, height: f32, bottom: Strut) -> f32 {
        self.close();
        // Clearance can be negative (§9.5.2): the box goes at `at` even if
        // that overlaps the previous one, which is where it was laid out.
        let y = clamp_px(at - self.edge);
        self.bottom = clamp_px(y + height.max(0.0));
        self.pending = bottom;
        y
    }

    /// Starts the content of a quirky container (the body or a table
    /// cell in quirks mode): quirky margins collapsing into its top go.
    pub fn start_quirky(&mut self) {
        self.pending = self.pending.at_quirky_start();
    }

    /// Resolves the container's top margin where the margins pending now
    /// put it: what comes next no longer collapses through its top.
    pub fn close(&mut self) {
        if self.open {
            self.edge = self.above().resolved(self.pending);
            self.open = false;
            self.top = self.pending;
            self.pending = Strut::default();
        }
    }

    /// Makes the content at least `bottom` high from the content-box top.
    pub fn reach(&mut self, bottom: f32) {
        self.bottom = self.bottom.max(clamp_px(bottom));
    }

    /// Whether nothing has resolved the container's top margin.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The bottom of the last box placed, from the content-box top,
    /// without the margins below it.
    pub fn content_bottom(&self) -> f32 {
        self.bottom
    }

    /// The margins below the last box placed.
    pub fn pending(&self) -> Strut {
        self.pending
    }

    /// The margins above the container's border box, once its top is
    /// resolved (while open, everything pending is).
    pub fn top(&self) -> Strut {
        if self.open { self.pending } else { self.top }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positive_and_negative_margins_collapse_to_max_plus_min() {
        let strut = Strut::of(30.0).join(Strut::of(10.0)).join(Strut::of(-10.0));
        assert_eq!(strut.resolve(), 20.0);
        assert_eq!(Strut::of(-5.0).join(Strut::of(-15.0)).resolve(), -15.0);
        assert_eq!(Strut::default().resolve(), 0.0);
        assert_eq!(Strut::of(f32::NAN).resolve(), 0.0);
        assert!(Strut::of(f32::INFINITY).resolve().is_finite());
    }

    #[test]
    fn an_open_top_hands_the_first_margin_to_the_parent() {
        let mut cursor = Cursor::open(Above::default(), Strut::of(20.0));
        let child = Placed {
            top: cursor.above().strut.join(Strut::of(30.0)),
            height: 16.0,
            bottom: Strut::of(30.0),
            through: false,
        };
        assert_eq!(cursor.place(child), 0.0);
        assert_eq!(cursor.top().resolve(), 30.0);
        let second = Placed {
            top: cursor.above().strut.join(Strut::of(10.0)),
            height: 16.0,
            bottom: Strut::of(40.0),
            through: false,
        };
        assert_eq!(cursor.place(second), 46.0);
        assert_eq!(cursor.content_bottom(), 62.0);
        assert_eq!(cursor.pending().resolve(), 40.0);
    }

    #[test]
    fn a_child_that_collapses_through_joins_the_margins_around_it() {
        let mut cursor = Cursor::closed(100.0, Strut::default());
        let empty = Placed {
            top: Strut::of(10.0),
            height: 0.0,
            bottom: Strut::of(25.0),
            through: true,
        };
        assert_eq!(cursor.place(empty), 10.0);
        assert_eq!(cursor.position(), 125.0);
        let next = Placed {
            top: cursor.above().strut.join(Strut::of(5.0)),
            height: 1.0,
            bottom: Strut::default(),
            through: false,
        };
        assert_eq!(cursor.place(next), 25.0);
    }

    /// `block-quirks-margins`: an empty `p` and the next one start a cell
    /// without their quirky margins, a set margin stays, and the last
    /// one's bottom margin does not count at the cell's end.
    #[test]
    fn quirky_margins_go_at_a_quirky_containers_edges() {
        let quirky = Strut::flagged(16.0, true);
        let mut cell = Cursor::closed(0.0, Strut::default());
        cell.start_quirky();
        let empty = Placed {
            top: cell.above().strut.join(quirky),
            height: 0.0,
            bottom: quirky,
            through: true,
        };
        assert_eq!(cell.place(empty), 0.0);
        let first = Placed {
            top: cell.above().strut.join(quirky).join(Strut::of(4.0)),
            height: 16.0,
            bottom: quirky,
            through: false,
        };
        assert_eq!(cell.place(first), 4.0);
        let last = Placed {
            top: cell.above().strut.join(quirky),
            height: 16.0,
            bottom: quirky,
            through: false,
        };
        assert_eq!(cell.place(last), 36.0, "between boxes they count");
        assert_eq!(cell.pending().resolve(), 16.0);
        assert_eq!(cell.pending().without_quirky().resolve(), 0.0);
    }

    /// Clearance absorbs the margins that collapse into a cleared box's
    /// top, its first child's included: both land on the cleared position.
    #[test]
    fn a_pinned_box_puts_its_first_child_on_the_pin() {
        let mut parent = Cursor::closed(0.0, Strut::default());
        let pin = Above {
            strut: Strut::default(),
            edge: 100.0,
            pin: Some(100.0),
        };
        let mut cleared = Cursor::open(pin, Strut::of(10.0));
        assert_eq!(cleared.position(), 100.0);
        let first = Placed {
            top: cleared.above().strut.join(Strut::of(20.0)),
            height: 16.0,
            bottom: Strut::default(),
            through: false,
        };
        assert_eq!(cleared.place(first), 0.0);
        assert_eq!(cleared.content_top(), 100.0);
        assert_eq!(parent.place_cleared(100.0, 16.0, Strut::default()), 100.0);
        assert_eq!(parent.content_bottom(), 116.0);
    }
}
