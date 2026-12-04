//! Every bound the host puts on what a page or an image server can make it
//! do, with the reason for its value. The engine's own limits are private to
//! `lazywebview`; these are the host's.

/// Widest or tallest image source the host will open, in pixels. Matches the
/// engine's `MAX_IMAGE_DIMENSION`, so a size the host reports is one the
/// engine would not clamp.
pub const MAX_IMAGE_DIMENSION: u32 = 32_768;

/// Most pixels the host keeps of one decoded image; a larger source is
/// scaled down while decoding (its natural size is still reported). 8 MP is
/// 32 MiB of RGBA, so one image always fits the upload budget.
pub const MAX_DECODED_PIXELS: u64 = 8 * 1024 * 1024;

/// Most pixels a source may declare. Some codecs allocate the whole frame
/// while decoding, so a tiny file claiming 32768 x 32768 must be refused
/// before it is decoded; 64 MP covers camera originals.
pub const MAX_SOURCE_PIXELS: u64 = 64 * 1000 * 1000;

/// Largest encoded image (or `data:` URL payload) the host accepts, bytes.
pub const MAX_ENCODED_BYTES: usize = 32 * 1024 * 1024;

/// Decoded pixels kept in the store across pages, bytes; the least recently
/// used are dropped first.
pub const IMAGE_STORE_BYTES: usize = 128 * 1024 * 1024;

/// Most distinct image URLs one store tracks, so a page listing millions of
/// URLs cannot grow the table without bound.
pub const MAX_STORE_ENTRIES: usize = 4096;

/// Most image URLs one page makes the host fetch. The largest corpus mail
/// shows a few dozen.
pub const MAX_IMAGE_REQUESTS: usize = 512;

/// Fetches in flight at once.
pub const MAX_PARALLEL_FETCHES: usize = 4;

/// Image bytes kept uploaded to the GPU surface. win32ui evicts silently at
/// 64 MiB (and a stale handle then draws nothing), so stay well below it.
pub const UPLOAD_BUDGET_BYTES: usize = 48 * 1024 * 1024;

/// Most uploads one frame performs; the rest wait for the next frame, so a
/// page that just loaded its images scrolls smoothly while they arrive.
pub const MAX_UPLOADS_PER_FRAME: usize = 3;

/// Most characters of a refused link's `href` reported to the host
/// (`WebViewEvent::LinkRefused`) before the ellipsis that marks a cut: enough
/// to recognise it, short enough to show.
pub const MAX_REFUSED_HREF_CHARS: usize = 256;

/// Most distinct font families (with weight and style) a page may name.
/// Requests past it get the default face.
pub const MAX_FACES: usize = 256;

/// Most distinct (face, size) fonts built for one page; requests past it
/// get the default face at its default size.
pub const MAX_FONTS: usize = 512;

/// Text layouts kept between frames.
pub const TEXT_LAYOUT_ENTRIES: usize = 4096;

/// Most tiles one background draws one by one; a 1 px tile over a wide area
/// is hostile and falls back to the brush fill.
pub const MAX_TILES: u64 = 4096;

/// Most stops of one gradient that are used.
pub const MAX_GRADIENT_STOPS: usize = 256;

/// The largest height, in device pixels, of a headless render: the
/// references the harness compares with are cut off at the same height, and
/// a taller page would join more bands than a test should wait for.
pub const MAX_HEADLESS_HEIGHT: u32 = 16_000;
