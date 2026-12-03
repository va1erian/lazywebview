//! What the engine asks of whoever embeds it.
//!
//! lazywebview has no font or image code. The host measures text with the
//! same text stack it will draw with (DirectWrite under win32ui, the
//! backend's shaper under xui), and tells the engine how big an image is.
//! That is what keeps the engine small and what makes a line that fits at
//! layout time fit at paint time.

use crate::geom::Size;

/// A font face the host resolved; opaque to the engine, which hands it back
/// in [`Item::Text`](crate::Item::Text).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FontId(pub u32);

/// The face a run of text asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontRequest<'a> {
    /// The computed `font-family`: a comma-separated list, generic names
    /// (`sans-serif`) included, most wanted first.
    pub families: &'a str,
    /// 1 to 1000; 400 is normal, 700 bold.
    pub weight: u16,
    pub italic: bool,
}

/// A face's vertical metrics at one size, in CSS pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontMetrics {
    pub ascent: f32,
    pub descent: f32,
    pub line_gap: f32,
    pub x_height: f32,
}

/// The embedder's text and image services. Called during layout only, from
/// the thread that runs it.
pub trait Host {
    /// Resolves a face. The same request must give the same id.
    fn font(&mut self, request: &FontRequest<'_>) -> FontId;

    /// `font`'s metrics at `size` CSS pixels.
    fn font_metrics(&mut self, font: FontId, size: f32) -> FontMetrics;

    /// The advance of `text` on one line at `size` CSS pixels. The engine
    /// has already collapsed white space and chosen the break points; it
    /// asks for words and for whole runs, so a host should cache by string.
    fn text_width(&mut self, font: FontId, size: f32, text: &str) -> f32;

    /// The natural size of the image at `url` (as written in the page), or
    /// `None` while it is unknown, blocked or broken. A host that learns a
    /// size later lays the page out again.
    fn image_size(&mut self, url: &str) -> Option<Size>;
}
