//! Paint (PLAN.md, track D): from the fragment tree to a [`DisplayList`].
//!
//! The contract is [`paint`]. Track D owns everything in this directory:
//! painting order (CSS 2.1 appendix E without z-index), backgrounds
//! (colour, images as [`Item::Tiles`](crate::Item::Tiles), gradients),
//! borders with radii, text items from text fragments (font, size, colour,
//! letter and word spacing, the fragment's `justify`), text decorations as
//! rects, clips only where the page needs one (`overflow: hidden`, rounded
//! images), `opacity` multiplied down the tree and folded into each alpha,
//! `visibility: hidden`.
//!
//! Where the non-drawing parts of the list come from:
//!
//! - **Links**: one [`Link`](crate::Link) per box fragment of an `a[href]`
//!   element (one per line for an inline link), with the `href` read from
//!   the DOM; a fragment inside a link but not itself an `<a>` is covered by
//!   its ancestor's rectangles.
//! - **Images**: every `<img src>` with a fragment and every
//!   `background-image` URL, through
//!   [`DisplayListBuilder::image`](crate::DisplayListBuilder::image), marked
//!   `affects_layout` when [`FragmentTree::depends_on_image`] says so.
//! - **Reading order**: each text item is also added with
//!   [`DisplayListBuilder::text_run`](crate::DisplayListBuilder::text_run)
//!   in fragment-tree order, which is document order; the separator comes
//!   from the line (`forced_break`), block, row and cell boundaries crossed
//!   since the previous run.
//! - **The band index**: built by [`DisplayListBuilder::build`], once per
//!   layout.
//!
//! Until track D lands, the list has the page's size and its images, and
//! draws nothing.

use crate::display_list::{DisplayList, DisplayListBuilder};
use crate::dom::{Document, known};
use crate::geom::Size;
use crate::layout::{FragmentKind, FragmentTree, Visit};
use crate::style::Styles;

/// The display list of a laid-out page in a viewport of `viewport` px.
pub fn paint(
    document: &Document,
    styles: &Styles,
    fragments: &FragmentTree,
    viewport: Size,
) -> DisplayList {
    let _ = styles;
    let mut list = DisplayListBuilder::new(fragments.page_size(viewport));
    add_images(document, fragments, &mut list);
    list.build()
}

/// Lists every `<img>` that was laid out, so a host knows what to fetch.
fn add_images(document: &Document, fragments: &FragmentTree, list: &mut DisplayListBuilder) {
    for visit in fragments.walk() {
        let Visit::Enter(id, _) = visit else {
            continue;
        };
        let Some(fragment) = fragments.get(id) else {
            continue;
        };
        let Some(node) = fragment.node else {
            continue;
        };
        if !matches!(fragment.kind, FragmentKind::Box { .. }) {
            continue;
        }
        let src = document
            .element(node)
            .filter(|element| element.is_html(known::IMG))
            .and_then(|element| element.attribute(known::SRC));
        if let Some(src) = src {
            list.image(src, fragments.depends_on_image(node));
        }
    }
}
