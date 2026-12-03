//! Layout: from the DOM and its computed styles to a tree of positioned
//! fragments (PLAN.md, tracks C1–C4).
//!
//! The pipeline is: [`tree::build::build`] makes the box tree (C1, with
//! C3's `table::fix_up`); [`layout`] lays its root out in the viewport and
//! returns the [`FragmentTree`] that paint and the dump read. How the
//! formatting contexts work together, and who owns which file, is the
//! contract in [`context`].

pub mod block;
pub mod context;
pub mod float;
pub mod fragment;
pub mod inline;
pub mod list;
mod placeholder;
pub mod replaced;
pub mod table;
pub mod tree;

pub use context::LayoutContext;
pub use fragment::{FragmentKind, FragmentTree, Visit};
pub use tree::BoxTree;

use crate::dom::Document;
use crate::geom::Size;
use crate::host::Host;
use crate::style::Styles;

/// Lays `boxes` out in a viewport of `viewport` CSS px.
pub fn layout(
    document: &Document,
    styles: &Styles,
    boxes: &BoxTree,
    host: &mut dyn Host,
    viewport: Size,
) -> FragmentTree {
    let mut cx = LayoutContext::new(document, styles, boxes, host, viewport);
    cx.layout_root();
    cx.fragments
}
