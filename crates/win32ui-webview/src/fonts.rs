//! The faces one page uses: what `FontId` means, shared between the worker
//! that measures with them and the UI thread that draws with them.
//!
//! One [`Fonts`] lives as long as one document. win32ui's `TextSystem` never
//! forgets a font it built, so a fresh one per document keeps the memory of a
//! long-running reader bounded by what a single mail names.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use lazywebview::{FontId, FontMetrics, FontRequest};
use win32ui::d2d::{Font, FontSpec, TextSystem};

use crate::families;
use crate::limits::{MAX_FACES, MAX_FONTS};

/// The face every unusable request falls back to.
const DEFAULT_FACE: FontId = FontId(0);
const DEFAULT_SIZE: f32 = 16.0;
/// Chrome's largest font size; also keeps DirectWrite away from huge em sizes.
const MAX_SIZE: f32 = 10_000.0;

/// A face as the page asked for it, with the family list already resolved.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Face {
    list: String,
    weight: u16,
    italic: bool,
}

#[derive(Default)]
struct Table {
    faces: Vec<Face>,
    ids: HashMap<Face, FontId>,
    /// A font per (face, size in bits).
    fonts: HashMap<(u32, u32), Font>,
}

/// Resolves [`FontRequest`]s to ids and ids to DirectWrite fonts.
/// `Send + Sync`: the render worker and the UI thread share one.
pub struct Fonts {
    system: TextSystem,
    table: Mutex<Table>,
}

impl Fonts {
    /// Fails when DirectWrite is unavailable.
    pub fn new() -> win32ui::Result<Fonts> {
        let fonts = Fonts {
            system: TextSystem::new()?,
            table: Mutex::new(Table::default()),
        };
        // Id 0 is the default face, so an unusable id has somewhere to go.
        fonts.face(&FontRequest {
            families: "",
            weight: 400,
            italic: false,
        });
        let _ = fonts.font(DEFAULT_FACE, DEFAULT_SIZE);
        Ok(fonts)
    }

    fn table(&self) -> std::sync::MutexGuard<'_, Table> {
        self.table.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The id of the face `request` names; the same request always gets the
    /// same id.
    pub fn face(&self, request: &FontRequest<'_>) -> FontId {
        let face = Face {
            list: families::font_list(request.families),
            weight: request.weight.clamp(1, 1000),
            italic: request.italic,
        };
        let mut table = self.table();
        if let Some(&id) = table.ids.get(&face) {
            return id;
        }
        if table.faces.len() >= MAX_FACES {
            return DEFAULT_FACE;
        }
        let id = FontId(u32::try_from(table.faces.len()).unwrap_or(u32::MAX));
        table.faces.push(face.clone());
        table.ids.insert(face, id);
        id
    }

    /// The font for `id` at `size` CSS px (device-independent pixels), or
    /// `None` if `size` is not a usable size.
    pub fn font(&self, id: FontId, size: f32) -> Option<Font> {
        if !(size.is_finite() && size > 0.0) {
            return None;
        }
        let size = size.min(MAX_SIZE);
        let mut table = self.table();
        let key = (id.0, size.to_bits());
        if let Some(font) = table.fonts.get(&key) {
            return Some(font.clone());
        }
        if table.fonts.len() >= MAX_FONTS {
            drop(table);
            return (id != DEFAULT_FACE || size != DEFAULT_SIZE)
                .then(|| self.font(DEFAULT_FACE, DEFAULT_SIZE))
                .flatten();
        }
        let face = table.faces.get(id.0 as usize).or(table.faces.first())?;
        let spec = FontSpec::new(face.list.clone(), size)
            .weight(face.weight)
            .italic(face.italic);
        let font = self.system.font(&spec).ok()?;
        table.fonts.insert(key, font.clone());
        Some(font)
    }

    /// `font`'s vertical metrics at `size`, all zero for an unusable size.
    pub fn metrics(&self, id: FontId, size: f32) -> FontMetrics {
        match self.font(id, size) {
            Some(font) => {
                let metrics = font.metrics();
                FontMetrics {
                    ascent: metrics.ascent,
                    descent: metrics.descent,
                    line_gap: metrics.line_gap,
                    x_height: metrics.x_height,
                }
            }
            None => FontMetrics {
                ascent: 0.0,
                descent: 0.0,
                line_gap: 0.0,
                x_height: 0.0,
            },
        }
    }

    /// How many distinct faces and (face, size) fonts have been built.
    #[cfg(test)]
    fn counts(&self) -> (usize, usize) {
        let table = self.table();
        (table.faces.len(), table.fonts.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(families: &str, weight: u16) -> FontRequest<'_> {
        FontRequest {
            families,
            weight,
            italic: false,
        }
    }

    #[test]
    fn the_same_request_gets_the_same_id() {
        let Ok(fonts) = Fonts::new() else { return };
        let a = fonts.face(&request("Arial, sans-serif", 400));
        assert_eq!(a, fonts.face(&request("Arial, sans-serif", 400)));
        assert_ne!(a, fonts.face(&request("Arial, sans-serif", 700)));
    }

    #[test]
    fn faces_are_bounded() {
        let Ok(fonts) = Fonts::new() else { return };
        for n in 0..MAX_FACES * 2 {
            fonts.face(&request(&format!("Family {n}"), 400));
        }
        assert_eq!(fonts.counts().0, MAX_FACES);
        let late = fonts.face(&request("Never seen", 400));
        assert_eq!(late, DEFAULT_FACE);
    }

    #[test]
    fn fonts_are_bounded_and_unusable_sizes_are_refused() {
        let Ok(fonts) = Fonts::new() else { return };
        let id = fonts.face(&request("Arial", 400));
        for size in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert!(fonts.font(id, size).is_none(), "{size}");
        }
        for n in 0..MAX_FONTS * 2 {
            let _ = fonts.font(id, 8.0 + n as f32 / 8.0);
        }
        assert!(fonts.counts().1 <= MAX_FONTS + 1);
    }

    #[test]
    fn metrics_are_positive_for_a_real_font() {
        let Ok(fonts) = Fonts::new() else { return };
        let id = fonts.face(&request("Arial", 400));
        let metrics = fonts.metrics(id, 16.0);
        assert!(metrics.ascent > 8.0 && metrics.descent > 1.0 && metrics.x_height > 4.0);
        assert_eq!(fonts.metrics(id, 0.0).ascent, 0.0);
    }
}
