//! Culling for scrolling: which items a band of the page needs.
//!
//! Paint order is not top-to-bottom (CSS 2.1 appendix E paints every block
//! background before any text), so no contiguous slice of the list fits a
//! band. Instead each item gets its **visible extent** once per layout: its
//! bounds intersected with the rectangles of every clip around it, an empty
//! extent if the clips hide it entirely. A `PushClip`'s extent is its own
//! clipped rectangle and its `PopClip` gets the same, and an item inside a
//! clip has an extent within the clip's. So "emit what intersects the band"
//! emits a pop exactly when it emits the push, and never emits an item
//! without the pushes around it: balanced by construction, with no clip
//! stack to rebuild at the start of a band.
//!
//! Items are grouped in fixed chunks of consecutive items with the union of
//! their extents; a query skips chunks that miss the band. Document order is
//! mostly top-to-bottom, so most chunks are local and a frame tests a few
//! chunks' worth of items however long the mail is.

use super::Item;
use crate::geom::Rect;

/// Items per chunk: small enough that a chunk spanning the band costs
/// little, large enough that the chunk scan is short.
const CHUNK: usize = 32;

/// A vertical extent `[top, bottom)`; empty when `top >= bottom`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Extent {
    top: f32,
    bottom: f32,
}

impl Extent {
    const EMPTY: Extent = Extent {
        top: f32::INFINITY,
        bottom: f32::NEG_INFINITY,
    };

    fn meets(self, top: f32, bottom: f32) -> bool {
        self.top < bottom && self.bottom > top
    }

    fn union(self, other: Extent) -> Extent {
        Extent {
            top: self.top.min(other.top),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

/// The per-item and per-chunk extents of one list.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct CullIndex {
    items: Vec<Extent>,
    chunks: Vec<Extent>,
}

impl CullIndex {
    /// Builds the index of `items`, whose clips must be balanced (the
    /// builder sees to it).
    pub(super) fn new(items: &[Item]) -> Self {
        let mut clips: Vec<Option<Rect>> = Vec::new();
        let mut extents = Vec::with_capacity(items.len());
        for item in items {
            let around = clips.last().copied().flatten();
            let extent = match item {
                Item::PopClip => {
                    let own = clips.pop().flatten();
                    own.map_or(Extent::EMPTY, extent_of)
                }
                Item::PushClip { rect, .. } => {
                    let own = clip(Some(*rect), around, clips.is_empty());
                    clips.push(own);
                    own.map_or(Extent::EMPTY, extent_of)
                }
                other => {
                    clip(other.bounds(), around, clips.is_empty()).map_or(Extent::EMPTY, extent_of)
                }
            };
            extents.push(extent);
        }
        let chunks = extents
            .chunks(CHUNK)
            .map(|chunk| chunk.iter().fold(Extent::EMPTY, |a, &b| a.union(b)))
            .collect();
        CullIndex {
            items: extents,
            chunks,
        }
    }
}

/// `bounds` as seen through the clip `around` (`None` with `unclipped`
/// means no clip at all; `None` otherwise means everything is clipped away).
fn clip(bounds: Option<Rect>, around: Option<Rect>, unclipped: bool) -> Option<Rect> {
    let bounds = bounds?;
    if unclipped {
        return Some(bounds);
    }
    intersect(bounds, around?)
}

fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let right = (a.x + a.width).min(b.x + b.width);
    let bottom = (a.y + a.height).min(b.y + b.height);
    if right > x && bottom > y {
        Some(Rect {
            x,
            y,
            width: right - x,
            height: bottom - y,
        })
    } else {
        None
    }
}

fn extent_of(rect: Rect) -> Extent {
    Extent {
        top: rect.y,
        bottom: rect.y + rect.height,
    }
}

/// The items of one band, from [`DisplayList::visible`](super::DisplayList::visible).
pub struct Visible<'a> {
    items: &'a [Item],
    index: &'a CullIndex,
    top: f32,
    bottom: f32,
    next: usize,
}

impl<'a> Visible<'a> {
    pub(super) fn new(items: &'a [Item], index: &'a CullIndex, top: f32, bottom: f32) -> Self {
        Visible {
            items,
            index,
            top,
            bottom,
            next: 0,
        }
    }
}

impl<'a> Iterator for Visible<'a> {
    type Item = &'a Item;

    fn next(&mut self) -> Option<&'a Item> {
        loop {
            let at = self.next;
            if at.is_multiple_of(CHUNK) {
                let chunk = self.index.chunks.get(at / CHUNK)?;
                if !chunk.meets(self.top, self.bottom) {
                    self.next = at + CHUNK;
                    continue;
                }
            }
            let item = self.items.get(at)?;
            self.next = at + 1;
            if self
                .index
                .items
                .get(at)
                .is_some_and(|e| e.meets(self.top, self.bottom))
            {
                return Some(item);
            }
        }
    }
}
