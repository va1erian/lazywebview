//! `lazywebview` — a small, script-less HTML/CSS engine for email.
//!
//! HTML goes in, a [`DisplayList`] comes out. The engine parses, cascades
//! and lays out; it owns no window, draws nothing, and has no font or image
//! code: a [`Host`] measures text and sizes images, and a backend crate
//! (`win32ui-webview`, an xui widget) replays the list.
//!
//! The public contract is [`render`], [`RenderOptions`], the [`Host`] trait
//! and the [`DisplayList`]; everything else is internal and laid out in
//! PLAN.md ("Engine modules", "Module ownership").

#![forbid(unsafe_code)]
// P0 leaves the internal interfaces in place before the P1 tracks call
// them (PLAN.md, "Module ownership"). Remove this with the last track's PR,
// so dead code is caught again from then on.
#![allow(dead_code)]

mod css;
mod display_list;
mod dom;
#[cfg(feature = "dump")]
pub mod dump;
#[cfg(feature = "fuzz")]
pub mod fuzz;
mod geom;
mod host;
mod html;
mod layout;
mod limits;
mod paint;
mod style;

pub use crate::display_list::{
    BorderStyle, DisplayList, DisplayListBuilder, ImageRef, Item, Link, Separator, TextPosition,
    TextRun, Visible,
};
pub use crate::geom::{Color, Edges, Point, Radii, Rect, Size};
pub use crate::host::{FontId, FontMetrics, FontRequest, Host};

/// The stack `render` needs, in bytes: run it on a thread with at least
/// this much. Layout recurses once or twice per box level and the box tree
/// is at most 256 boxes deep (`limits.rs`); a stack overflow aborts the
/// host, so this is part of the contract, not a hint. (A provisional figure
/// until the formatting contexts exist to be measured: track T.)
pub const RENDER_STACK_BYTES: usize = 8 * 1024 * 1024;

/// Whether the viewer is in a light or a dark theme: what
/// `@media (prefers-color-scheme)` sees.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorScheme {
    #[default]
    Light,
    Dark,
}

/// What a page is rendered for.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct RenderOptions {
    /// The viewport's width in CSS px: the initial containing block, `vw`,
    /// and what `@media (max-width)` compares with.
    pub width: f32,
    /// The viewport's height in CSS px: `vh`, `@media (max-height)`, and
    /// the height `html`/`body` fill in quirks mode.
    pub height: f32,
    pub color_scheme: ColorScheme,
}

impl RenderOptions {
    /// A light-scheme viewport of `width` × `height` CSS px.
    pub fn new(width: f32, height: f32) -> Self {
        RenderOptions {
            width,
            height,
            color_scheme: ColorScheme::Light,
        }
    }

    /// The viewport with each side made finite, non-negative and bounded.
    fn viewport(&self) -> Size {
        Size {
            width: limits::clamp_px(self.width).max(0.0),
            height: limits::clamp_px(self.height).max(0.0),
        }
    }
}

/// A page laid out for one viewport.
#[derive(Debug, Default)]
pub struct Page {
    pub list: DisplayList,
    /// What the harness compares with Chrome's view of the same page.
    #[cfg(feature = "dump")]
    pub dump: dump::Dump,
}

/// Parses `html` and lays it out for `options`. Never panics, whatever the
/// input; call it on a worker thread with [`RENDER_STACK_BYTES`] of stack.
/// When the host learns an image's size that
/// [`ImageRef::affects_layout`] says layout used, it calls `render` again.
pub fn render(html: &str, host: &mut dyn Host, options: &RenderOptions) -> Page {
    let viewport = options.viewport();
    let media = css::MediaEnvironment {
        width: viewport.width,
        height: viewport.height,
        color_scheme: options.color_scheme,
    };
    let document = html::parse(html);
    let mut styles = style::cascade(&document, &media);
    let boxes = layout::tree::build::build(&document, &mut styles);
    let fragments = layout::layout(&document, &styles, &boxes, host, viewport);
    Page {
        list: paint::paint(&document, &styles, &fragments, host, viewport),
        #[cfg(feature = "dump")]
        dump: dump::build(&document, &styles, &fragments, host, viewport),
    }
}
