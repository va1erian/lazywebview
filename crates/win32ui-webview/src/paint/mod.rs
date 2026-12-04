//! Replaying a [`DisplayList`] onto a win32ui [`D2dCanvas`].
//!
//! The widget scrolls by calling [`Painter::paint`] with the visible band;
//! everything expensive (text layouts, uploaded bitmaps) is kept in the
//! [`Painter`] between frames, so a scroll frame replays draw calls and
//! builds nothing it built before.

mod border;
mod geometry;
mod gradient;
mod images;
mod text;

use std::collections::HashMap;

use lazywebview::{DisplayList, Item};
use win32ui::d2d::{D2dCanvas, RectF};

use self::geometry::{Scale, clip_rounded, fill_rounded, finite, pop_clips, rgba, rounded};
use self::images::Uploads;
use self::text::{Placement, TextCache, segments};
use crate::fonts::Fonts;
use crate::images::ImageStore;
use crate::selection::{self, Selection};

/// Glyphs can overhang their text rectangle; replay a little more than the
/// viewport so an overhanging glyph at the edge is not cut off.
const OVERHANG: f32 = 4.0;

/// The translucent blue behind selected text.
const HIGHLIGHT: win32ui::d2d::Rgba = win32ui::d2d::Rgba::with_alpha(51, 144, 255, 96);

/// What one frame draws.
pub struct Scene<'a> {
    pub list: &'a DisplayList,
    pub fonts: &'a Fonts,
    pub images: &'a ImageStore,
    pub selection: Option<Selection>,
}

/// What a frame left undone.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Outcome {
    /// Items replayed.
    pub items: usize,
    /// An image was ready but not uploaded yet: paint again soon.
    pub deferred_uploads: bool,
}

/// Paints display lists; keeps the caches between frames.
#[derive(Default)]
pub struct Painter {
    text: TextCache,
    uploads: Uploads,
    /// The reading-order run of each text item, made when a selection first
    /// needs it.
    runs: Option<HashMap<u32, u32>>,
    /// How many canvas clips each open `PushClip` made, for its `PopClip`.
    clips: Vec<usize>,
}

impl Painter {
    pub fn new() -> Painter {
        Painter::default()
    }

    /// Replays the items of `scene.list` that touch the page band
    /// `top..bottom` (page px). The canvas is expected to be translated by
    /// the scroll offset already.
    pub fn paint(
        &mut self,
        canvas: &mut D2dCanvas<'_>,
        scene: &Scene<'_>,
        top: f32,
        bottom: f32,
    ) -> Outcome {
        self.clips.clear();
        self.text.begin_frame();
        self.uploads.begin_frame();
        let scale = Scale(canvas.scale());
        let band = (top - OVERHANG, bottom + OVERHANG);
        let mut outcome = Outcome::default();
        let items = scene.list.items();
        for item in scene.list.visible(band.0, band.1) {
            outcome.items += 1;
            let index = index_of(items, item);
            self.item(canvas, scene, scale, band, item, index);
        }
        outcome.deferred_uploads = self.uploads.deferred;
        outcome
    }

    /// Drops what was cached for the list being replaced. Call it whenever
    /// the list changes: layouts are keyed by item index, which means
    /// nothing in another list.
    pub fn reset(&mut self) {
        self.text.clear();
        self.runs = None;
        self.uploads.forget_indices();
    }

    /// Releases the uploaded bitmaps (the canvas is needed to do it).
    pub fn release_images(&mut self, canvas: &mut D2dCanvas<'_>) {
        self.uploads.clear(canvas);
    }

    fn item(
        &mut self,
        canvas: &mut D2dCanvas<'_>,
        scene: &Scene<'_>,
        scale: Scale,
        band: (f32, f32),
        item: &Item,
        index: u32,
    ) {
        match item {
            Item::Rect { rect, radii, color } => {
                if color.a == 0 || !finite(*rect) {
                    return;
                }
                let rect = scale.rect(*rect);
                match rounded(rect, radii) {
                    Some(round) => fill_rounded(canvas, round, rgba(*color)),
                    None => canvas.fill_rect_rgba(rect, rgba(*color)),
                }
            }
            Item::Border {
                rect,
                radii,
                widths,
                colors,
                styles,
            } => border::draw(canvas, scale, *rect, radii, widths, colors, styles),
            Item::Text { .. } => self.text(canvas, scene, scale, item, index),
            Item::Image {
                image,
                dest,
                radii,
                alpha,
            } => {
                if !finite(*dest) {
                    return;
                }
                let Some(id) = self.image(canvas, scene, *image) else {
                    return;
                };
                let dest = scale.rect(*dest);
                self.clipped(canvas, dest, radii, |canvas| {
                    images::draw(canvas, id, dest, *alpha)
                });
            }
            Item::Tiles {
                image,
                area,
                radii,
                origin,
                tile,
                repeat,
                alpha,
            } => {
                if !finite(*area) {
                    return;
                }
                let Some(id) = self.image(canvas, scene, *image) else {
                    return;
                };
                let area = scale.rect(*area);
                images::draw_tiles(
                    canvas, scale, id, area, radii, *origin, *tile, *repeat, *alpha, band,
                );
            }
            Item::Gradient {
                rect,
                radii,
                angle,
                stops,
            } => {
                if !finite(*rect) {
                    return;
                }
                let rect = scale.rect(*rect);
                self.clipped(canvas, rect, radii, |canvas| {
                    gradient::fill(canvas, rect, *angle, stops)
                });
            }
            Item::PushClip { rect, radii } => {
                if !finite(*rect) {
                    // The list's index hides such a clip; this keeps the
                    // pushes and pops balanced if one is replayed anyway.
                    canvas.push_clip(RectF::default());
                    self.clips.push(1);
                    return;
                }
                let rect = scale.rect(*rect);
                // A failed layer must still leave one clip open for the
                // matching pop.
                let mut layers =
                    rounded(rect, radii).map_or(0, |round| clip_rounded(canvas, round));
                if layers == 0 {
                    canvas.push_clip(rect);
                    layers = 1;
                }
                self.clips.push(layers);
            }
            Item::PopClip => pop_clips(canvas, self.clips.pop().unwrap_or(1)),
        }
    }

    /// Runs `draw` clipped to the rounded corners of `rect`, if it has any.
    fn clipped(
        &mut self,
        canvas: &mut D2dCanvas<'_>,
        rect: RectF,
        radii: &lazywebview::Radii,
        draw: impl FnOnce(&mut D2dCanvas<'_>),
    ) {
        let round = rounded(rect, radii);
        let layers = round.map_or(0, |round| clip_rounded(canvas, round));
        draw(canvas);
        pop_clips(canvas, layers);
    }

    fn image(
        &mut self,
        canvas: &mut D2dCanvas<'_>,
        scene: &Scene<'_>,
        image: u32,
    ) -> Option<win32ui::d2d::ImageId> {
        let url = &scene.list.images().get(image as usize)?.url;
        self.uploads.get(canvas, scene.images, image, url)
    }

    fn text(
        &mut self,
        canvas: &mut D2dCanvas<'_>,
        scene: &Scene<'_>,
        scale: Scale,
        item: &Item,
        index: u32,
    ) {
        let Item::Text {
            rect,
            baseline,
            font,
            size,
            color,
            letter_spacing,
            word_spacing,
            text,
        } = item
        else {
            return;
        };
        if !(finite(*rect) && baseline.is_finite()) {
            return;
        }
        let Some(face) = scene.fonts.font(*font, *size) else {
            return;
        };
        let string = scene.list.text(text);
        if let Some(selection) = scene.selection.filter(|s| !s.is_empty()) {
            self.highlight(canvas, scene, &selection, index, &face);
        }
        if color.a == 0 {
            return;
        }
        let baseline = scale.snap(*baseline);
        let parts = segments(string, *letter_spacing, *word_spacing);
        let mut x = rect.x;
        for (part, segment) in parts.iter().zip(0u32..) {
            let at = Placement {
                x,
                baseline,
                color: *color,
            };
            self.text.draw(canvas, &face, (index, segment), part, &at);
            if parts.len() > 1 {
                let spaces = part.bytes().filter(|&b| b == b' ').count() as f32;
                x += face.width(part)
                    + letter_spacing * part.chars().count() as f32
                    + word_spacing * spaces;
            }
        }
    }

    /// Paints the selected part of text item `index` behind its glyphs.
    fn highlight(
        &mut self,
        canvas: &mut D2dCanvas<'_>,
        scene: &Scene<'_>,
        selection: &Selection,
        index: u32,
        face: &win32ui::d2d::Font,
    ) {
        let runs = self.runs.get_or_insert_with(|| {
            (0u32..)
                .zip(scene.list.reading_order())
                .map(|(run, text_run)| (text_run.item, run))
                .collect()
        });
        let Some(&run) = runs.get(&index) else {
            return;
        };
        let Some((style, string)) = selection::run(scene.list, run) else {
            return;
        };
        if let Some((from, to)) = selection::highlight(selection, run, &style, string, face) {
            let rect = RectF::new(from, style.rect.y, to, style.rect.y + style.rect.height);
            canvas.fill_rect_rgba(rect, HIGHLIGHT);
        }
    }
}

/// The index of `item` in `items`, from where it sits in memory:
/// [`DisplayList::visible`] yields items without their positions.
fn index_of(items: &[Item], item: &Item) -> u32 {
    let offset = (std::ptr::from_ref(item) as usize).wrapping_sub(items.as_ptr() as usize);
    u32::try_from(offset / std::mem::size_of::<Item>()).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use lazywebview::{Color, DisplayListBuilder, Radii, Rect, Size};

    use super::*;

    fn list() -> DisplayList {
        let mut builder = DisplayListBuilder::new(Size {
            width: 100.0,
            height: 100.0,
        });
        for n in 0..5 {
            builder.push(Item::Rect {
                rect: Rect {
                    x: 0.0,
                    y: n as f32 * 10.0,
                    width: 5.0,
                    height: 5.0,
                },
                radii: Radii::default(),
                color: Color {
                    r: 1,
                    g: 2,
                    b: 3,
                    a: 255,
                },
            });
        }
        builder.build()
    }

    #[test]
    fn items_are_found_by_their_address() {
        let list = list();
        let items = list.items();
        for (expected, item) in items.iter().enumerate() {
            assert_eq!(index_of(items, item) as usize, expected);
        }
        let visible: Vec<u32> = list
            .visible(15.0, 35.0)
            .map(|i| index_of(items, i))
            .collect();
        assert_eq!(visible, [2, 3]);
    }
}
