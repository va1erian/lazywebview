//! Paint (PLAN.md, track D): from the fragment tree to a [`DisplayList`].
//!
//! The contract is [`paint`]. Track D owns everything in this directory.
//!
//! - [`scene`] flattens the fragment tree once, in document order, with what
//!   is inherited down it: opacity, text decorations, the enclosing link, and
//!   whether a box needs its clip.
//! - [`context`] paints in the order of CSS 2.1 appendix E without `z-index`:
//!   block backgrounds, floats, then inline content, each float, inline-block
//!   and clipped box painted whole. [`own`] paints one box's decoration
//!   ([`background`], [`border`], and for tables [`table`]'s layers), [`text`]
//!   text and its decorations, [`image`] an `<img>`; [`canvas`] the page's
//!   background first.
//! - [`order`] then registers, in document order, what a list carries besides
//!   drawing: one [`Link`](crate::Link) per box fragment of an `a[href]` (one
//!   per line for an inline link, and one for each image or block inside it),
//!   and each text item in the reading order with the separator the line,
//!   block, row and cell boundaries before it call for.
//! - Images (`<img src>` and `background-image` URLs) are listed through
//!   [`DisplayListBuilder::image`](crate::DisplayListBuilder::image), with
//!   `affects_layout` from [`FragmentTree::depends_on_image`] for an `<img>`.
//!   A background's is true only when its tile size follows the image's
//!   natural size: the list then depends on it, and the host must render again
//!   when it arrives, not just repaint.
//!
//! Every item goes through [`painter::Painter::push`], which makes it finite,
//! non-negative and drops it if it would draw nothing. Clips are emitted only
//! for a box with `overflow` that clips and whose content shows outside its
//! padding box, or whose corners are rounded, so a page costs a few clips,
//! not one per box.
//!
//! What layout hands paint, and what is missing from the frozen interfaces,
//! is in the pull request that added this module (natural image sizes above
//! all: see [`Resources`]).

mod background;
mod border;
mod canvas;
mod context;
mod geometry;
mod gradient;
mod image;
mod order;
mod own;
mod painter;
mod scene;
mod table;
mod text;

// Snapshots read the list through `dump`'s text form, so they build with the
// feature that `cargo test --workspace` turns on.
#[cfg(all(test, feature = "dump"))]
mod tests;

pub(crate) use painter::Resources;

use crate::display_list::{DisplayList, DisplayListBuilder};
use crate::dom::Document;
use crate::geom::Size;
use crate::layout::FragmentTree;
use crate::style::{BackgroundId, BackgroundImage, Styles};
use painter::Painter;
use scene::Scene;

/// The display list of a laid-out page in a viewport of `viewport` px.
///
/// Natural image sizes are not available here (layout asked the host for
/// them, and nothing carries them to paint), so a background or `object-fit`
/// that depends on one is not drawn; [`paint_with`] is the entry that takes
/// them.
pub fn paint(
    document: &Document,
    styles: &Styles,
    fragments: &FragmentTree,
    viewport: Size,
) -> DisplayList {
    let mut resources = StyleResources(styles);
    paint_with(document, styles, fragments, &mut resources, viewport)
}

/// [`paint`] with a say in where background images and natural image sizes
/// come from.
pub(crate) fn paint_with(
    document: &Document,
    styles: &Styles,
    fragments: &FragmentTree,
    resources: &mut dyn Resources,
    viewport: Size,
) -> DisplayList {
    let page = fragments.page_size(viewport);
    let scene = Scene::new(document, styles, fragments, page, viewport);
    let mut painter = Painter::new(&scene, resources, DisplayListBuilder::new(page));
    context::paint_page(&mut painter);
    order::register(&mut painter);
    painter.list.build()
}

/// The styles' own background table, and no natural sizes.
struct StyleResources<'a>(&'a Styles);

impl Resources for StyleResources<'_> {
    fn background(&self, id: BackgroundId) -> Option<&BackgroundImage> {
        self.0.background(id)
    }

    fn natural_size(&mut self, _url: &str) -> Option<Size> {
        None
    }
}
