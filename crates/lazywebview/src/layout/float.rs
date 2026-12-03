//! Floats (track C4): CSS 2.1 §9.5, §9.5.2 (clearance).
//!
//! A [`FloatContext`] holds the floats placed so far in one block
//! formatting context, in coordinates relative to that context root's
//! content-box top-left. Block layout (C1) creates one per formatting
//! context root, places floats among blocks and asks for clearance; inline
//! layout (C2) asks it how much room a line has and places floats met
//! inside a line. A float's own box is laid out through
//! [`LayoutContext::layout`](super::LayoutContext::layout) with
//! [`Sizing::FitContent`](super::context::Sizing); the context only
//! decides where its margin box goes.
//!
//! Until C4 lands this is the context of a page without floats: the full
//! width everywhere, and nothing recorded.

use crate::geom::{Point, Size};
use crate::style::{Clear, Float};

/// The horizontal room left by floats over a stretch of height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    /// From the context's left edge to where content may start.
    pub left: f32,
    /// How wide the content may be.
    pub width: f32,
}

/// The floats of one block formatting context.
#[derive(Debug, Clone, PartialEq)]
pub struct FloatContext {
    width: f32,
}

impl FloatContext {
    /// A context whose content box is `width` wide.
    pub fn new(width: f32) -> Self {
        FloatContext { width }
    }

    /// The room for content from `top` to `top + height`: what a line box
    /// or a block that establishes a formatting context may use.
    pub fn room(&self, top: f32, height: f32) -> Room {
        let _ = (top, height);
        Room {
            left: 0.0,
            width: self.width,
        }
    }

    /// Places a float whose margin box is `size` on `side`, no higher than
    /// `top`, records it, and returns its margin box's top-left.
    pub fn place(&mut self, side: Float, size: Size, top: f32) -> Point {
        let x = match side {
            Float::Right => (self.width - size.width).max(0.0),
            Float::Left | Float::None => 0.0,
        };
        Point { x, y: top }
    }

    /// The lowest a box with `clear` may start at, given it would start at
    /// `top`.
    pub fn clear(&self, clear: Clear, top: f32) -> f32 {
        let _ = clear;
        top
    }

    /// The bottom of the lowest float: a formatting context root's auto
    /// height includes its floats (§10.6.7).
    pub fn bottom(&self) -> f32 {
        0.0
    }
}
