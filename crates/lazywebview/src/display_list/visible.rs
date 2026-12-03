//! Culling for scrolling: which items a band of the page needs.
//!
//! Paint order is not top-to-bottom (CSS 2.1 appendix E paints every block
//! background before any text), so no contiguous slice of the list fits a
//! band. Instead each item gets its **visible extent** once per layout: the
//! vertical span of its bounds cut by the spans of every clip around it, an
//! empty extent if the clips hide it entirely (or its rectangle is not
//! finite). A `PushClip`'s extent is its own clipped span and its `PopClip`
//! gets the same, and an item inside a clip has an extent within the
//! clip's. So "emit what intersects the band"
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
        // The visible extent of each open clip; `None` when it shows nothing.
        let mut clips: Vec<Option<Extent>> = Vec::new();
        let mut extents = Vec::with_capacity(items.len());
        for item in items {
            let shown = match item {
                Item::PopClip => clips.pop().flatten(),
                Item::PushClip { rect, .. } => {
                    let shown = through(&clips, span(*rect));
                    clips.push(shown);
                    shown
                }
                other => through(&clips, other.bounds().and_then(span)),
            };
            extents.push(shown.unwrap_or(Extent::EMPTY));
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

/// What of `extent` the innermost open clip lets through. Culling is
/// vertical only (a viewport is a horizontal band of the page), so a clip
/// cuts the extent from above and below; one that leaves nothing hides it.
fn through(clips: &[Option<Extent>], extent: Option<Extent>) -> Option<Extent> {
    let extent = extent?;
    match clips.last() {
        None => Some(extent),
        Some(clip) => {
            let clip = (*clip)?;
            let cut = Extent {
                top: extent.top.max(clip.top),
                bottom: extent.bottom.min(clip.bottom),
            };
            (cut.top < cut.bottom).then_some(cut)
        }
    }
}

/// The vertical extent of `rect`, or `None` if it has a number that is not
/// finite: such an item can be drawn nowhere sensible, and calling it
/// hidden (with everything a clip like it encloses) keeps the rules above
/// exact.
fn span(rect: Rect) -> Option<Extent> {
    let finite = [rect.x, rect.y, rect.width, rect.height]
        .iter()
        .all(|n| n.is_finite());
    let bottom = rect.y + rect.height;
    (finite && bottom.is_finite()).then_some(Extent {
        top: rect.y,
        bottom,
    })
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
