//! `Item::Image` and `Item::Tiles`: decoded images uploaded to the surface
//! once, under a byte budget.

use std::collections::HashMap;

use lazywebview::{Point, Radii, Size};
use win32ui::d2d::{D2dCanvas, ImageId, Interpolation, RectF};

use super::geometry::{Scale, rounded};
use crate::images::ImageStore;
use crate::limits::{MAX_TILES, MAX_UPLOADS_PER_FRAME, UPLOAD_BUDGET_BYTES};

struct Upload {
    url: String,
    bytes: usize,
    used: u64,
}

/// The images on the surface. A page refers to an image by its index in the
/// list; that index is resolved to the upload once per page, so a frame
/// never hashes a URL (a `data:` URL can be megabytes).
#[derive(Default)]
pub(super) struct Uploads {
    images: HashMap<ImageId, Upload>,
    by_url: HashMap<String, ImageId>,
    by_index: HashMap<u32, ImageId>,
    bytes: usize,
    frame: u64,
    uploaded: usize,
    /// An image was ready but its upload was left for a later frame.
    pub deferred: bool,
}

impl Uploads {
    pub fn begin_frame(&mut self) {
        self.frame += 1;
        self.uploaded = 0;
        self.deferred = false;
    }

    /// Forgets which list index meant which image: the list changed.
    pub fn forget_indices(&mut self) {
        self.by_index.clear();
    }

    /// Releases every image: the surface is gone or the budget must reset.
    pub fn clear(&mut self, canvas: &mut D2dCanvas<'_>) {
        for (id, _) in self.images.drain() {
            canvas.forget_image(id);
        }
        self.by_url.clear();
        self.by_index.clear();
        self.bytes = 0;
    }

    /// The uploaded image for list image `index` (at `url`), uploading it
    /// first if it is ready and this frame has uploads left. `None` means
    /// draw nothing yet.
    pub fn get(
        &mut self,
        canvas: &mut D2dCanvas<'_>,
        store: &ImageStore,
        index: u32,
        url: &str,
    ) -> Option<ImageId> {
        if let Some(&id) = self.by_index.get(&index) {
            self.touch(id);
            return Some(id);
        }
        if let Some(&id) = self.by_url.get(url) {
            self.by_index.insert(index, id);
            self.touch(id);
            return Some(id);
        }
        let decoded = store.get(url)?;
        if self.uploaded >= MAX_UPLOADS_PER_FRAME {
            self.deferred = true;
            return None;
        }
        let bytes = decoded.image.pixels.len();
        if bytes > UPLOAD_BUDGET_BYTES || !self.make_room(canvas, bytes) {
            return None;
        }
        let id = canvas.image(&decoded.image);
        self.uploaded += 1;
        self.bytes += bytes;
        self.by_url.insert(url.to_owned(), id);
        self.by_index.insert(index, id);
        self.images.insert(
            id,
            Upload {
                url: url.to_owned(),
                bytes,
                used: self.frame,
            },
        );
        Some(id)
    }

    fn touch(&mut self, id: ImageId) {
        if let Some(upload) = self.images.get_mut(&id) {
            upload.used = self.frame;
        }
    }

    /// Releases the least recently drawn images until `bytes` more fit;
    /// `false` if the rest are all in use by this frame.
    fn make_room(&mut self, canvas: &mut D2dCanvas<'_>, bytes: usize) -> bool {
        while self.bytes + bytes > UPLOAD_BUDGET_BYTES {
            let frame = self.frame;
            let oldest = self
                .images
                .iter()
                .filter(|(_, upload)| upload.used != frame)
                .min_by_key(|(_, upload)| upload.used)
                .map(|(id, _)| *id);
            let Some(id) = oldest else { return false };
            if let Some(upload) = self.images.remove(&id) {
                self.bytes -= upload.bytes;
                self.by_url.remove(&upload.url);
                self.by_index.retain(|_, held| *held != id);
                canvas.forget_image(id);
            }
        }
        true
    }
}

/// Draws the image over `dest`, smoothed, with `alpha`.
pub(super) fn draw(canvas: &mut D2dCanvas<'_>, id: ImageId, dest: RectF, alpha: u8) {
    canvas.draw_image(
        id,
        dest,
        None,
        f32::from(alpha) / 255.0,
        Interpolation::Linear,
    );
}

/// The tiles of one background that touch `band`: the (first index, count)
/// along one axis. A tile repeats from `origin` in both directions.
pub(super) fn tile_range(origin: f32, tile: f32, band: (f32, f32), repeat: bool) -> (i64, u64) {
    if !repeat {
        return (0, 1);
    }
    let first = ((band.0 - origin) / tile).floor();
    let last = ((band.1 - origin) / tile).ceil();
    let count = (last - first).max(0.0);
    (first as i64, count as u64)
}

/// Draws `tile`-sized copies of the image across `area`, the first at
/// `origin`, repeating along the axes `repeat` names. Only the tiles in
/// `band` (the part of the page on show) are drawn; a background that would
/// need more than [`MAX_TILES`] of them is filled with the brush instead,
/// which tiles at the image's own size from the page's corner.
#[expect(clippy::too_many_arguments, reason = "one call per Item::Tiles field")]
pub(super) fn draw_tiles(
    canvas: &mut D2dCanvas<'_>,
    scale: Scale,
    id: ImageId,
    area: RectF,
    radii: &Radii,
    origin: Point,
    tile: Size,
    repeat: (bool, bool),
    alpha: u8,
    band: (f32, f32),
) {
    if !(tile.width > 0.0 && tile.height > 0.0 && tile.width.is_finite() && tile.height.is_finite())
    {
        return;
    }
    let visible = (area.top.max(band.0), area.bottom.min(band.1));
    if visible.0 >= visible.1 || area.width() <= 0.0 {
        return;
    }
    let clip = rounded(area, radii);
    let pushed = match clip {
        Some(round) => canvas.push_clip_rounded(round).is_ok(),
        None => false,
    };
    if !pushed {
        canvas.push_clip(area);
    }
    let (first_x, nx) = tile_range(origin.x, tile.width, (area.left, area.right), repeat.0);
    let (first_y, ny) = tile_range(origin.y, tile.height, visible, repeat.1);
    if nx.saturating_mul(ny) > MAX_TILES {
        let fill = RectF::new(area.left, visible.0, area.right, visible.1);
        canvas.fill_image_tiled(id, fill, f32::from(alpha) / 255.0, Interpolation::Linear);
    } else {
        for j in 0..ny as i64 {
            for i in 0..nx as i64 {
                let left = origin.x + (first_x + i) as f32 * tile.width;
                let top = origin.y + (first_y + j) as f32 * tile.height;
                let dest = RectF::new(
                    scale.snap(left),
                    scale.snap(top),
                    scale.snap(left + tile.width),
                    scale.snap(top + tile.height),
                );
                draw(canvas, id, dest, alpha);
            }
        }
    }
    let _ = canvas.pop_clip();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_non_repeating_axis_has_one_tile() {
        assert_eq!(tile_range(40.0, 10.0, (0.0, 1000.0), false), (0, 1));
    }

    #[test]
    fn repeating_tiles_cover_the_band_in_both_directions() {
        let (first, count) = tile_range(35.0, 10.0, (100.0, 125.0), true);
        // Tiles start at 35 + 10k: the band is covered from k = 6 (95..105)
        // to k = 9 (125..135 only touches the edge).
        let left = 35.0 + first as f32 * 10.0;
        let right = left + count as f32 * 10.0;
        assert!(left <= 100.0 && right >= 125.0);
        assert!(count <= 4);
    }

    #[test]
    fn a_tile_before_the_origin_is_reached() {
        let (first, _) = tile_range(500.0, 100.0, (0.0, 300.0), true);
        assert!(first < 0);
    }

    #[test]
    fn a_hostile_tile_size_counts_as_too_many() {
        let (_, count) = tile_range(0.0, 0.001, (0.0, 10_000.0), true);
        assert!(count > MAX_TILES);
    }
}
