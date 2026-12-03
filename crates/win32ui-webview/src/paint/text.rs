//! `Item::Text`: DirectWrite layouts kept between frames, drawn with their
//! baseline on the item's baseline.
//!
//! win32ui offers no cheaper way to draw one run than a `Layout`, and
//! building one costs far more than drawing it, so a scroll frame must find
//! its layouts already made. They are keyed by the item's index in the list
//! and the segment of the run, and dropped when the list is replaced.

use std::collections::HashMap;

use lazywebview::Color;
use win32ui::d2d::{D2dCanvas, Font, Layout, PointF, RichLayout, Span};

use super::geometry::rgba;
use crate::limits::TEXT_LAYOUT_ENTRIES;

/// A layout and what drawing it needs to know.
struct Entry {
    layout: Layout,
    /// Distance from the layout's top to its baseline: the font's ascent, or
    /// more when a fallback font on the line is taller.
    ascent: f32,
    /// Set only for translucent text: `draw_text` takes an opaque colour,
    /// while a rich layout's span carries alpha.
    translucent: Option<RichLayout>,
    used: u64,
}

#[derive(Default)]
pub(super) struct TextCache {
    entries: HashMap<(u32, u32), Entry>,
    frame: u64,
}

/// Where and in what colour a segment is drawn.
pub(super) struct Placement {
    pub x: f32,
    /// The baseline, already on a device pixel.
    pub baseline: f32,
    pub color: Color,
}

impl TextCache {
    /// Forgets every layout: the list they belong to is gone.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Starts a frame; layouts not used in it become the first to go.
    pub fn begin_frame(&mut self) {
        self.frame += 1;
    }

    /// Draws `text` (the `segment`th piece of item `item`) in `font`.
    pub fn draw(
        &mut self,
        canvas: &mut D2dCanvas<'_>,
        font: &Font,
        key: (u32, u32),
        text: &str,
        at: &Placement,
    ) {
        if !self.entries.contains_key(&key) {
            self.make_room();
            let Some(entry) = build(font, text, at.color, self.frame) else {
                return;
            };
            self.entries.insert(key, entry);
        }
        let Some(entry) = self.entries.get_mut(&key) else {
            return;
        };
        entry.used = self.frame;
        let origin = PointF::new(at.x, at.baseline - entry.ascent);
        match &entry.translucent {
            Some(rich) => canvas.draw_rich_text(rich, origin),
            None => canvas.draw_text(
                &entry.layout,
                origin,
                win32ui::Color::rgb(at.color.r, at.color.g, at.color.b),
            ),
        }
    }

    /// Keeps the cache within its bound: drops what this frame has not
    /// used, and everything if that is not enough.
    fn make_room(&mut self) {
        if self.entries.len() < TEXT_LAYOUT_ENTRIES {
            return;
        }
        let frame = self.frame;
        self.entries.retain(|_, entry| entry.used == frame);
        if self.entries.len() >= TEXT_LAYOUT_ENTRIES {
            self.entries.clear();
        }
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

fn build(font: &Font, text: &str, color: Color, frame: u64) -> Option<Entry> {
    let layout = font.layout(text, f32::INFINITY).ok()?;
    let ascent = layout
        .lines()
        .first()
        .map_or_else(|| font.metrics().ascent, |line| line.baseline);
    let translucent = if color.a == u8::MAX {
        None
    } else {
        let span = Span::new(text).color(rgba(color));
        font.rich_layout(&[span], f32::INFINITY).ok()
    };
    Some(Entry {
        layout,
        ascent,
        translucent,
        used: frame,
    })
}

/// Splits a run into the pieces drawn one by one when it has letter- or
/// word-spacing, which a DirectWrite layout cannot apply: every character
/// for letter-spacing, every word (with the space that ends it) for
/// word-spacing, and the whole run otherwise.
pub(super) fn segments(text: &str, letter_spacing: f32, word_spacing: f32) -> Vec<&str> {
    if letter_spacing != 0.0 {
        text.char_indices()
            .map(|(at, c)| text.get(at..at + c.len_utf8()).unwrap_or(""))
            .collect()
    } else if word_spacing != 0.0 {
        text.split_inclusive(' ').collect()
    } else {
        vec![text]
    }
}

#[cfg(test)]
mod tests {
    use win32ui::d2d::FontSpec;
    use win32ui::d2d::TextSystem;

    use super::*;

    #[test]
    fn segments_follow_the_spacing() {
        assert_eq!(segments("ab cd", 0.0, 0.0), ["ab cd"]);
        assert_eq!(segments("ab cd", 0.0, 2.0), ["ab ", "cd"]);
        assert_eq!(segments("aé", 1.0, 2.0), ["a", "é"]);
        assert!(segments("", 1.0, 0.0).is_empty());
    }

    #[test]
    fn a_layout_has_a_baseline_inside_it() {
        let Ok(system) = TextSystem::new() else {
            return;
        };
        let Ok(font) = system.font(&FontSpec::new("Arial", 16.0)) else {
            return;
        };
        let black = Color {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        };
        let Some(entry) = build(&font, "Hello", black, 1) else {
            panic!("layout")
        };
        assert!(entry.ascent > 8.0 && entry.ascent < entry.layout.height());
        assert!(entry.translucent.is_none());
        let faint = Color { a: 40, ..black };
        assert!(build(&font, "Hello", faint, 1).is_some_and(|e| e.translucent.is_some()));
    }

    #[test]
    fn the_cache_stays_bounded() {
        let mut cache = TextCache::default();
        let Ok(system) = TextSystem::new() else {
            return;
        };
        let Ok(font) = system.font(&FontSpec::new("Arial", 12.0)) else {
            return;
        };
        let black = Color {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        };
        for n in 0..TEXT_LAYOUT_ENTRIES as u32 * 2 {
            cache.make_room();
            if let Some(entry) = build(&font, "x", black, cache.frame) {
                cache.entries.insert((n, 0), entry);
            }
            if n % 1000 == 0 {
                cache.begin_frame();
            }
            assert!(cache.len() <= TEXT_LAYOUT_ENTRIES);
        }
    }
}
