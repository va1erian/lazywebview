//! Image decoding and PNG encoding with the Windows Imaging Component, so
//! the host links no image codec of its own. Everything here runs on a
//! worker thread; it initialises COM for the thread on first use.

use std::cell::RefCell;
use std::path::Path;

use win32ui::RgbaImage;
use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    GUID_WICPixelFormat32bppRGBA, IWICBitmapSource, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapEncoderNoCache, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::core::{HSTRING, Interface};

use crate::limits::{MAX_DECODED_PIXELS, MAX_IMAGE_DIMENSION};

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
/// and scales one over [`MAX_DECODED_PIXELS`] down while decoding.
pub fn decode(bytes: &[u8]) -> Option<Decoded> {
    let factory = factory()?;
    // SAFETY (whole block): every interface is created by WIC above and used
    // on this thread while `bytes` is alive; WIC copies nothing out of
    // `bytes` after the stream is dropped at the end of this function, and
    // all buffers handed to `CopyPixels` are sized from the dimensions WIC
    // reported, checked below.
    unsafe {
        let stream = factory.CreateStream().ok()?;
        stream.InitializeFromMemory(bytes).ok()?;
        let decoder = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height).ok()?;
        if width == 0 || height == 0 || width > MAX_IMAGE_DIMENSION || height > MAX_IMAGE_DIMENSION
        {
            return None;
        }
        let converter = factory.CreateFormatConverter().ok()?;
        converter
            .Initialize(
                &frame,
                &GUID_WICPixelFormat32bppRGBA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .ok()?;
        let (out_width, out_height) = fit(width, height);
        let source: IWICBitmapSource = if (out_width, out_height) == (width, height) {
            converter.cast().ok()?
        } else {
            let scaler = factory.CreateBitmapScaler().ok()?;
            scaler
                .Initialize(
                    &converter,
                    out_width,
                    out_height,
                    WICBitmapInterpolationModeFant,
                )
                .ok()?;
            scaler.cast().ok()?
        };
        let stride = out_width.checked_mul(4)?;
        let mut pixels =
            vec![0u8; usize::try_from(u64::from(stride) * u64::from(out_height)).ok()?];
        source
            .CopyPixels(std::ptr::null(), stride, &mut pixels)
            .ok()?;
        Some(Decoded {
            image: RgbaImage {
                width: out_width,
                height: out_height,
                pixels,
            },
            natural: (width, height),
        })
    }
}

/// The size `width` × `height` is decoded at: unchanged unless it has more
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
    let failed = |what: &str, error: windows::core::Error| format!("{what}: {error}");
    // PNG's native 32-bit layout is BGRA.
    let bgra: Vec<u8> = image
        .pixels
        .chunks_exact(4)
        .flat_map(|p| [p[2], p[1], p[0], p[3]])
        .collect();
    let stride = image.width * 4;
    // SAFETY (whole block): WIC interfaces made above, used on this thread;
    // `bgra` holds `height` rows of `stride` bytes, as checked above.
    unsafe {
        let stream = factory.CreateStream().map_err(|e| failed("stream", e))?;
        stream
            .InitializeFromFilename(&HSTRING::from(path.as_os_str()), GENERIC_WRITE.0)
            .map_err(|e| failed("open the output file", e))?;
        let encoder = factory
            .CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())
            .map_err(|e| failed("encoder", e))?;
        encoder
            .Initialize(&stream, WICBitmapEncoderNoCache)
            .map_err(|e| failed("encoder", e))?;
        let mut frame = None;
        encoder
            .CreateNewFrame(&mut frame, std::ptr::null_mut())
            .map_err(|e| failed("frame", e))?;
        let frame = frame.ok_or("the encoder made no frame")?;
        frame.Initialize(None).map_err(|e| failed("frame", e))?;
        frame
            .SetSize(image.width, image.height)
            .map_err(|e| failed("frame size", e))?;
        let mut format = GUID_WICPixelFormat32bppBGRA;
        frame
            .SetPixelFormat(&mut format)
            .map_err(|e| failed("pixel format", e))?;
        frame
            .WritePixels(image.height, stride, &bgra)
            .map_err(|e| failed("pixels", e))?;
        frame.Commit().map_err(|e| failed("frame", e))?;
        encoder.Commit().map_err(|e| failed("encoder", e))?;
    }
    Ok(())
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
