//! `position: relative` (CSS 2.1 §9.4.3): a box is laid out where it would
//! be in flow, then drawn shifted by its insets, and everything in it with
//! it. Layout never sees the shift (nothing else moves), so it is applied
//! to the page coordinates of the fragment walk, which paint and the dump
//! both read.

use crate::geom::{Point, Size};
use crate::layout::fragment::FragmentKind;
use crate::layout::fragment::Walk;
use crate::layout::{FragmentTree, Visit};
use crate::limits::clamp_px;
use crate::style::computed::LengthAuto;
use crate::style::{ComputedStyle, Direction, Display, Position, Styles};

/// [`FragmentTree::walk`] with the page coordinates of every fragment
/// shifted by the relative offsets of the boxes it is in.
pub(crate) fn walk<'a>(fragments: &'a FragmentTree, styles: &'a Styles) -> Shifted<'a> {
    Shifted {
        fragments,
        styles,
        walk: fragments.walk(),
        open: Vec::new(),
    }
}

/// What a fragment's descendants inherit while it is open.
struct Open {
    /// The sum of the offsets of the relative boxes among its ancestors,
    /// itself included.
    shift: Point,
    /// The content box of the nearest block container, the base of
    /// percentage insets, and whether its height is definite.
    base: Size,
    definite_height: bool,
}

pub(crate) struct Shifted<'a> {
    fragments: &'a FragmentTree,
    styles: &'a Styles,
    walk: Walk<'a>,
    open: Vec<Open>,
}

impl Iterator for Shifted<'_> {
    type Item = Visit;

    fn next(&mut self) -> Option<Visit> {
        let visit = self.walk.next()?;
        let Visit::Enter(id, origin) = visit else {
            self.open.pop();
            return Some(visit);
        };
        let parent = self.open.last();
        let mut open = Open {
            shift: parent.map_or_else(Point::default, |p| p.shift),
            base: parent.map_or_else(Size::default, |p| p.base),
            definite_height: parent.is_some_and(|p| p.definite_height),
        };
        if let Some(fragment) = self.fragments.get(id)
            && let FragmentKind::Box { edges, .. } = fragment.kind
        {
            let style = self.styles.get(fragment.style);
            if style.position == Position::Fixed {
                // Placed against the viewport, so no ancestor moves it.
                open.shift = Point::default();
            }
            if style.position == Position::Relative {
                let offset = offset(style, open.base, open.definite_height);
                open.shift = Point {
                    x: clamp_px(open.shift.x + offset.x),
                    y: clamp_px(open.shift.y + offset.y),
                };
            }
            if style.display != Display::Inline {
                open.base = Size {
                    width: (fragment.size.width
                        - edges.border.left
                        - edges.border.right
                        - edges.padding.left
                        - edges.padding.right)
                        .max(0.0),
                    height: (fragment.size.height
                        - edges.border.top
                        - edges.border.bottom
                        - edges.padding.top
                        - edges.padding.bottom)
                        .max(0.0),
                };
                open.definite_height = style.height != LengthAuto::Auto;
            }
        }
        let shifted = Point {
            x: clamp_px(origin.x + open.shift.x),
            y: clamp_px(origin.y + open.shift.y),
        };
        self.open.push(open);
        Some(Visit::Enter(id, shifted))
    }
}

/// How far a relative box styled `style` moves: `left` and `top` win over
/// `right` and `bottom` (the other way round for `right-to-left` text), a
/// percentage is of the containing block's content box, and a percentage
/// height of one whose height is not definite is `auto`, which is 0.
fn offset(style: &ComputedStyle, base: Size, definite_height: bool) -> Point {
    let resolve = |length: LengthAuto, base: f32| match length {
        LengthAuto::Auto => None,
        LengthAuto::Length(length) => Some(length.resolve(base)),
    };
    let vertical_base = if definite_height { base.height } else { 0.0 };
    let (left, right) = (
        resolve(style.inset.left, base.width),
        resolve(style.inset.right, base.width),
    );
    let (top, bottom) = (
        resolve(style.inset.top, vertical_base),
        resolve(style.inset.bottom, vertical_base),
    );
    let x = match (left, right) {
        (Some(_), Some(right)) if style.inherited.direction == Direction::Rtl => -right,
        (Some(left), _) => left,
        (None, Some(right)) => -right,
        (None, None) => 0.0,
    };
    Point {
        x,
        y: top.or_else(|| bottom.map(|bottom| -bottom)).unwrap_or(0.0),
    }
}
