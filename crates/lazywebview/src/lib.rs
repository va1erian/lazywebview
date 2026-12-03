//! `lazywebview` — a small, script-less HTML/CSS engine for email.
//!
//! HTML goes in, a [`DisplayList`] comes out. The engine parses, cascades
//! and lays out; it owns no window, draws nothing, and has no font or image
//! code: a [`Host`] measures text and sizes images, and a backend crate
//! (`win32ui-webview`, an xui widget) replays the list.
//!
//! This is the contract of PLAN.md's phase 0. The pipeline behind
//! [`render`] is still to be written.

#![forbid(unsafe_code)]

mod display_list;
#[cfg(feature = "dump")]
pub mod dump;
mod geom;
mod host;

pub use crate::display_list::{BorderStyle, DisplayList, Item, Link};
pub use crate::geom::{Color, Edges, Point, Radii, Rect, Size};
pub use crate::host::{FontId, FontMetrics, FontRequest, Host};

/// A page laid out at one width.
#[derive(Debug, Default)]
pub struct Page {
    pub list: DisplayList,
    /// What the harness compares with Chrome's view of the same page.
    #[cfg(feature = "dump")]
    pub dump: dump::Dump,
}

/// Parses `html` and lays it out `width` CSS pixels wide.
pub fn render(html: &str, host: &mut dyn Host, width: f32) -> Page {
    let _ = (html, host);
    Page {
        list: DisplayList {
            size: Size { width, height: 0.0 },
            ..DisplayList::default()
        },
        #[cfg(feature = "dump")]
        dump: dump::Dump {
            viewport_width: width,
            ..dump::Dump::default()
        },
    }
}
