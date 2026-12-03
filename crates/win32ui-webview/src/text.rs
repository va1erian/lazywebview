//! The [`Host`] the engine measures with: DirectWrite through win32ui.

use std::sync::Arc;

use lazywebview::{FontId, FontMetrics, FontRequest, Host, Size};
use win32ui::d2d::Font;

use crate::fonts::Fonts;
use crate::images::ImageStore;

/// Measures text with the same fonts the painter draws with, so a line that
/// fits at layout time fits at paint time. Cheap to make: it holds two
/// shared handles, so the render worker makes one per render.
///
/// Widths are cached per (face, size, string) by win32ui's `Font`, which
/// remembers the most recent 16,384 strings of at most 256 bytes.
pub struct DirectWriteHost {
    fonts: Arc<Fonts>,
    images: Arc<ImageStore>,
    /// The font the last `text_width` used: layout asks for runs of one
    /// font in a row, and this skips the shared table's lock.
    last: Option<(FontId, u32, Font)>,
}

impl DirectWriteHost {
    /// A host with its own fonts and image store. Fails when DirectWrite is
    /// unavailable.
    pub fn new() -> win32ui::Result<DirectWriteHost> {
        Ok(Self::with(
            Arc::new(Fonts::new()?),
            Arc::new(ImageStore::new()),
        ))
    }

    pub(crate) fn with(fonts: Arc<Fonts>, images: Arc<ImageStore>) -> DirectWriteHost {
        DirectWriteHost {
            fonts,
            images,
            last: None,
        }
    }

    /// A host that shares this one's fonts and images, for the thread that
    /// lays a page out while this one stays with the painter.
    pub fn shared(&self) -> DirectWriteHost {
        Self::with(Arc::clone(&self.fonts), Arc::clone(&self.images))
    }

    /// The faces this host resolved, for the painter that replays the list.
    pub fn fonts(&self) -> &Arc<Fonts> {
        &self.fonts
    }

    /// The images this host knows, for the painter and for fetching.
    pub fn images(&self) -> &Arc<ImageStore> {
        &self.images
    }
}

impl Host for DirectWriteHost {
    fn font(&mut self, request: &FontRequest<'_>) -> FontId {
        self.fonts.face(request)
    }

    fn font_metrics(&mut self, font: FontId, size: f32) -> FontMetrics {
        self.fonts.metrics(font, size)
    }

    fn text_width(&mut self, font: FontId, size: f32, text: &str) -> f32 {
        let bits = size.to_bits();
        let cached = self
            .last
            .as_ref()
            .filter(|(id, last_bits, _)| *id == font && *last_bits == bits);
        let face = match cached {
            Some((_, _, face)) => face,
            None => {
                let Some(face) = self.fonts.font(font, size) else {
                    return 0.0;
                };
                &self.last.insert((font, bits, face)).2
            }
        };
        face.width(text)
    }

    fn image_size(&mut self, url: &str) -> Option<Size> {
        self.images.size(url)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arial() -> FontRequest<'static> {
        FontRequest {
            families: "Arial",
            weight: 400,
            italic: false,
        }
    }

    #[test]
    fn measures_text_and_caches_nothing_wrong() {
        let Ok(mut host) = DirectWriteHost::new() else {
            return;
        };
        let font = host.font(&arial());
        let wide = host.text_width(font, 16.0, "mmmmmmmm");
        let narrow = host.text_width(font, 16.0, "iiiiiiii");
        assert!(wide > narrow && narrow > 0.0);
        assert_eq!(host.text_width(font, 16.0, "mmmmmmmm"), wide);
        assert!(host.text_width(font, 32.0, "mmmmmmmm") > wide * 1.9);
        assert_eq!(host.text_width(font, 16.0, ""), 0.0);
        assert_eq!(host.text_width(font, f32::NAN, "x"), 0.0);
    }

    #[test]
    fn bold_is_wider_and_unknown_families_fall_back() {
        let Ok(mut host) = DirectWriteHost::new() else {
            return;
        };
        let regular = host.font(&arial());
        let bold = host.font(&FontRequest {
            weight: 700,
            ..arial()
        });
        assert!(
            host.text_width(bold, 16.0, "Hello world")
                > host.text_width(regular, 16.0, "Hello world")
        );
        let unknown = host.font(&FontRequest {
            families: "No Such Family Anywhere, sans-serif",
            ..arial()
        });
        let width = host.text_width(unknown, 16.0, "Hello world");
        assert_eq!(width, host.text_width(regular, 16.0, "Hello world"));
    }

    #[test]
    fn monospace_advances_are_equal() {
        let Ok(mut host) = DirectWriteHost::new() else {
            return;
        };
        let mono = host.font(&FontRequest {
            families: "monospace",
            ..arial()
        });
        let a = host.text_width(mono, 16.0, "iiii");
        let b = host.text_width(mono, 16.0, "mmmm");
        assert!((a - b).abs() < 0.01);
    }
}
