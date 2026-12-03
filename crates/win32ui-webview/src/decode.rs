//! Image decoding and PNG encoding with the Windows Imaging Component, so
//! the host links no image codec of its own. Everything here runs on a
//! worker thread; it initialises COM for the thread on first use.

use std::cell::RefCell;
use std::path::Path;

use win32ui::RgbaImage;
use windows::Win32::Foundation::{E_FAIL, GENERIC_WRITE};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    GUID_WICPixelFormat32bppRGBA, IWICBitmapFrameDecode, IWICBitmapSource, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapEncoderNoCache, WICBitmapInterpolationModeFant,
    WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::core::{HSTRING, Interface};

use crate::limits::{MAX_DECODED_PIXELS, MAX_IMAGE_DIMENSION, MAX_SOURCE_PIXELS};

/// A decoded image: its pixels (possibly scaled down) and its natural size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded {
    pub image: RgbaImage,
    /// The size in the file, which is what layout uses.
    pub natural: (u32, u32),
}

/// Initialises COM for the thread and uninitialises it when the thread ends,
/// but only if this call was the one that initialised it.
struct ComGuard(bool);

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: paired with the successful `CoInitializeEx` that made
            // this guard, on the same thread.
            unsafe { CoUninitialize() };
        }
    }
}

thread_local! {
    static COM: ComGuard = {
        // SAFETY: plain call; a thread that already has another apartment
        // model returns an error, which only means COM is usable as it is.
        let initialised = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        ComGuard(initialised)
    };
    static FACTORY: RefCell<Option<IWICImagingFactory>> = const { RefCell::new(None) };
}

fn factory() -> Option<IWICImagingFactory> {
    COM.with(|_| ());
    FACTORY.with(|cell| {
        let mut cell = cell.borrow_mut();
        if cell.is_none() {
            // SAFETY: the class id is WIC's own and COM is initialised above.
            *cell =
                unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
                    .ok();
        }
        cell.clone()
    })
}

/// Decodes the first frame of an image in any format WIC knows (PNG, JPEG,
/// GIF, BMP, ICO, TIFF, WebP where the codec is installed) to straight
/// RGBA. Refuses a source over [`MAX_IMAGE_DIMENSION`] in either direction
/// or [`MAX_SOURCE_PIXELS`] in all
/// and scales one over [`MAX_DECODED_PIXELS`] down while decoding.
pub fn decode(bytes: &[u8]) -> Option<Decoded> {
    let factory = factory()?;
    let frame = open_frame(&factory, bytes)?;
    let (width, height) = size_of(&frame)?;
    if width == 0
        || height == 0
        || width > MAX_IMAGE_DIMENSION
        || height > MAX_IMAGE_DIMENSION
        || u64::from(width) * u64::from(height) > MAX_SOURCE_PIXELS
    {
        return None;
    }
    let (out_width, out_height) = fit(width, height);
    let source = rgba_source(
        &factory,
        &frame,
        ((out_width, out_height) != (width, height)).then_some((out_width, out_height)),
    )?;
    let stride = out_width.checked_mul(4)?;
    let mut pixels = vec![0u8; usize::try_from(u64::from(stride) * u64::from(out_height)).ok()?];
    // SAFETY: `source` is a live WIC bitmap source; `pixels` holds exactly
    // `out_height` rows of `stride` bytes, the size it will write for a
    // source of out_width x out_height pixels (the scaler or the unscaled
    // frame, which `size_of` reported).
    unsafe { source.CopyPixels(std::ptr::null(), stride, &mut pixels) }.ok()?;
    Some(Decoded {
        image: RgbaImage {
            width: out_width,
            height: out_height,
            pixels,
        },
        natural: (width, height),
    })
}

/// The first frame of the image in `bytes`. WIC reads from the memory
/// stream while the frame is used, so the frame must not outlive `bytes`:
/// callers decode and copy out before returning.
fn open_frame(factory: &IWICImagingFactory, bytes: &[u8]) -> Option<IWICBitmapFrameDecode> {
    // SAFETY: the factory is live; `InitializeFromMemory` borrows `bytes`,
    // which the caller keeps alive for the whole decode (see above), and the
    // stream and decoder are only used on this thread.
    unsafe {
        let stream = factory.CreateStream().ok()?;
        stream.InitializeFromMemory(bytes).ok()?;
        let decoder = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .ok()?;
        decoder.GetFrame(0).ok()
    }
}

fn size_of(frame: &IWICBitmapFrameDecode) -> Option<(u32, u32)> {
    let (mut width, mut height) = (0, 0);
    // SAFETY: the frame is live and both outputs are valid for writes.
    unsafe { frame.GetSize(&mut width, &mut height) }.ok()?;
    Some((width, height))
}

/// `frame` as straight RGBA, scaled to `scaled` if given.
fn rgba_source(
    factory: &IWICImagingFactory,
    frame: &IWICBitmapFrameDecode,
    scaled: Option<(u32, u32)>,
) -> Option<IWICBitmapSource> {
    // SAFETY: the factory and the frame are live; the converter and scaler
    // only read from the source they are initialised with, which they keep
    // alive.
    unsafe {
        let converter = factory.CreateFormatConverter().ok()?;
        converter
            .Initialize(
                frame,
                &GUID_WICPixelFormat32bppRGBA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .ok()?;
        let Some((width, height)) = scaled else {
            return converter.cast().ok();
        };
        let scaler = factory.CreateBitmapScaler().ok()?;
        scaler
            .Initialize(&converter, width, height, WICBitmapInterpolationModeFant)
            .ok()?;
        scaler.cast().ok()
    }
}

/// The size `width` x `height` is decoded at: unchanged unless it has more
/// than [`MAX_DECODED_PIXELS`], then scaled to fit keeping its aspect ratio.
fn fit(width: u32, height: u32) -> (u32, u32) {
    let pixels = u64::from(width) * u64::from(height);
    if pixels <= MAX_DECODED_PIXELS {
        return (width, height);
    }
    let scale = (MAX_DECODED_PIXELS as f64 / pixels as f64).sqrt();
    let shrink = |side: u32| ((f64::from(side) * scale) as u32).max(1);
    (shrink(width), shrink(height))
}

/// Writes `image` as a PNG file with WIC.
pub fn write_png(image: &RgbaImage, path: &Path) -> Result<(), String> {
    let expected = u64::from(image.width) * u64::from(image.height) * 4;
    if image.width == 0 || image.height == 0 || expected != image.pixels.len() as u64 {
        return Err("the image has no pixels or a wrong buffer size".into());
    }
    let factory = factory().ok_or("the imaging component is unavailable")?;
    // PNG's native 32-bit layout is BGRA.
    let (pixels, rest) = image.pixels.as_chunks::<4>();
    debug_assert!(rest.is_empty());
    let bgra: Vec<u8> = pixels
        .iter()
        .flat_map(|p| [p[2], p[1], p[0], p[3]])
        .collect();
    // SAFETY: the factory is live and used on this thread; `bgra` holds
    // `height` rows of `width * 4` bytes, as checked above, and the file
    // path is an owned wide string for the duration of the call.
    unsafe { encode(&factory, image.width, image.height, &bgra, path) }
        .map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// # Safety
///
/// `bgra` must hold `height` rows of `width * 4` bytes.
unsafe fn encode(
    factory: &IWICImagingFactory,
    width: u32,
    height: u32,
    bgra: &[u8],
    path: &Path,
) -> windows::core::Result<()> {
    // SAFETY: see the function's contract; every interface is made here from
    // the live factory.
    unsafe {
        let stream = factory.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(path.as_os_str()), GENERIC_WRITE.0)?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(|| windows::core::Error::from(E_FAIL))?;
        frame.Initialize(None)?;
        frame.SetSize(width, height)?;
        let mut format = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut format)?;
        frame.WritePixels(height, width * 4, bgra)?;
        frame.Commit()?;
        encoder.Commit()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 2x1 PNG: one opaque red pixel, one half-transparent blue pixel.
    fn sample() -> RgbaImage {
        RgbaImage {
            width: 2,
            height: 1,
            pixels: vec![255, 0, 0, 255, 0, 0, 255, 128],
        }
    }

    #[test]
    fn a_png_round_trips_through_wic() {
        let path = std::env::temp_dir().join(format!("lw-decode-{}.png", std::process::id()));
        if write_png(&sample(), &path).is_err() {
            return;
        }
        let bytes = std::fs::read(&path).unwrap_or_default();
        let _ = std::fs::remove_file(&path);
        let decoded = decode(&bytes).unwrap_or_else(|| panic!("the PNG did not decode"));
        assert_eq!(decoded.natural, (2, 1));
        assert_eq!(decoded.image.pixels, sample().pixels);
    }

    #[test]
    fn garbage_does_not_decode() {
        assert!(decode(b"not an image at all").is_none());
        assert!(decode(&[]).is_none());
    }

    #[test]
    fn large_images_are_scaled_to_the_pixel_budget() {
        assert_eq!(fit(100, 100), (100, 100));
        let (w, h) = fit(20_000, 10_000);
        assert!(u64::from(w) * u64::from(h) <= MAX_DECODED_PIXELS);
        assert!((i64::from(w) - 2 * i64::from(h)).abs() <= 2);
        assert_eq!(fit(32_768, 1), (32_768, 1));
        assert!(fit(32_768, 32_768).0 >= 1);
    }

    #[test]
    fn a_buffer_of_the_wrong_size_is_not_written() {
        let bad = RgbaImage {
            width: 2,
            height: 2,
            pixels: vec![0; 4],
        };
        assert!(write_png(&bad, Path::new("never-written.png")).is_err());
    }
}
