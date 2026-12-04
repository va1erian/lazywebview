//! Rendering to pixels without a visible app, for the test harness.
//!
//! win32ui has no offscreen render target (`docs/WIN32UI-NEEDS.md`), so the
//! list is painted into a borderless window and read back with
//! `PrintWindow`. Windows paints only the part of a window that is on the
//! screen, so a page taller than the screen is painted and read one
//! screen-high band at a time and the bands are joined. The window lives on
//! its own thread with DPI
//! virtualisation switched on, which makes the scale 1.0 whatever the
//! display's: one CSS pixel is one device pixel, as in the Chrome reference.
//! It is on screen (but never takes focus or a taskbar button) for the
//! fraction of a second the render takes: Windows paints nothing for a
//! window placed off screen.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use lazywebview::{DisplayList, RENDER_STACK_BYTES, RenderOptions};
use win32ui::d2d::D2dSurface;
use win32ui::{
    Color, LResult, Message, Rect, RgbaImage, TimerId, Window, WindowClass, WindowExStyle,
    WindowHandler, WindowStyle,
};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_UNAWARE, SetThreadDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

use crate::fonts::Fonts;
use crate::images::ImageStore;
use crate::limits::MAX_HEADLESS_HEIGHT;
use crate::paint::{Painter, Scene};
use crate::text::DirectWriteHost;

/// `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`: no focus, no taskbar button.
const QUIET_WINDOW: u32 = 0x0800_0080;
/// Time for DWM to take the frame before it is read back.
const SETTLE_MS: u32 = 120;
/// A render that has not finished by now is given up on.
const WATCHDOG_MS: u32 = 15_000;

static CLASSES: AtomicU32 = AtomicU32::new(0);

type Shared = Rc<RefCell<Option<Result<RgbaImage, String>>>>;

struct Handler {
    list: Arc<DisplayList>,
    fonts: Arc<Fonts>,
    images: Arc<ImageStore>,
    background: Color,
    surface: RefCell<Option<D2dSurface>>,
    painter: RefCell<Painter>,
    painted: Cell<bool>,
    /// Page rows already read back, and the pixels read so far.
    done: Cell<u32>,
    pixels: RefCell<Vec<u8>>,
    /// The page row the window currently shows at its top.
    top: Cell<u32>,
    page_height: u32,
    band_height: u32,
    settle: Cell<Option<TimerId>>,
    watchdog: Cell<Option<TimerId>>,
    out: Shared,
}

impl Handler {
    fn paint(&self, window: &Window) {
        let mut surface = self.surface.borrow_mut();
        if surface.is_none() {
            *surface = D2dSurface::new(window.hwnd()).ok();
        }
        let Some(surface) = surface.as_ref() else {
            return self.finish(window, Err("Direct2D is unavailable".into()));
        };
        let Ok(mut canvas) = surface.begin_draw() else {
            return;
        };
        if canvas.scale() != 1.0 {
            return self.finish(
                window,
                Err("display scaling could not be turned off".into()),
            );
        }
        canvas.clear(self.background);
        let scene = Scene {
            list: &self.list,
            fonts: &self.fonts,
            images: &self.images,
            selection: None,
        };
        let top = self.top.get() as f32;
        canvas.set_translation(0.0, -top);
        let outcome = self.painter.borrow_mut().paint(
            &mut canvas,
            &scene,
            top,
            top + self.band_height as f32,
        );
        let _ = canvas.end_draw();
        if outcome.deferred_uploads {
            window.invalidate();
        } else if !self.painted.replace(true) {
            self.settle.set(window.set_timer(SETTLE_MS).ok());
        }
    }

    /// Keeps the rows of the band just captured that are new, and asks for
    /// the next band; `None` once the page is whole. The last band is
    /// shifted up to end at the page's bottom so every band is full height.
    fn take_band(&self, window: &Window, band: RgbaImage) -> Result<Option<RgbaImage>, String> {
        let row_bytes = (band.width as usize)
            .checked_mul(4)
            .ok_or("the page is too wide")?;
        let skip = self.done.get() - self.top.get();
        let fresh = band.pixels.get(skip as usize * row_bytes..);
        let mut pixels = self.pixels.borrow_mut();
        pixels.extend_from_slice(fresh.ok_or("the capture is smaller than the window")?);
        let done = self.top.get() + band.height;
        self.done.set(done);
        if done < self.page_height {
            self.top.set(done.min(self.page_height - self.band_height));
            self.painted.set(false);
            window.invalidate();
            return Ok(None);
        }
        // Windows hands back black for a window it did not draw, which is
        // what a locked desktop or a running screen saver does to it.
        if pixels
            .iter()
            .enumerate()
            .all(|(i, &byte)| i % 4 == 3 || byte == 0)
        {
            return Err("the capture is entirely black: the desktop is not drawing (is the screen locked or a screen saver running?), or the page is black throughout".into());
        }
        Ok(Some(RgbaImage {
            width: band.width,
            height: self.page_height,
            pixels: std::mem::take(&mut pixels),
        }))
    }

    fn finish(&self, window: &Window, result: Result<RgbaImage, String>) {
        if self.out.borrow().is_none() {
            *self.out.borrow_mut() = Some(result);
        }
        window.destroy();
        win32ui::quit(0);
    }
}

impl WindowHandler for Handler {
    fn message(&self, window: &Window, message: Message) -> Option<LResult> {
        if D2dSurface::is_erase_background(&message) {
            return Some(1);
        }
        match message {
            Message::Create => {
                self.watchdog.set(window.set_timer(WATCHDOG_MS).ok());
                None
            }
            Message::Paint => {
                self.paint(window);
                Some(0)
            }
            Message::Timer { id } if Some(id) == self.settle.get() => {
                window.kill_timer(id);
                let band = window.capture().map_err(|e| e.to_string());
                match band.and_then(|band| self.take_band(window, band)) {
                    Ok(None) => {}
                    Ok(Some(page)) => self.finish(window, Ok(page)),
                    Err(message) => self.finish(window, Err(message)),
                }
                Some(0)
            }
            Message::Timer { id } if Some(id) == self.watchdog.get() => {
                self.finish(
                    window,
                    Err("timed out waiting for the window to paint".into()),
                );
                Some(0)
            }
            _ => None,
        }
    }
}

/// Paints `list` at scale 1 onto `background` and returns the pixels: as
/// wide as the page and as tall (up to [`MAX_HEADLESS_HEIGHT`]). `host` is
/// the one the list was laid out with: its fonts and images are what the
/// list refers to.
pub fn render_to_image(
    list: Arc<DisplayList>,
    host: &DirectWriteHost,
    background: Color,
) -> Result<RgbaImage, String> {
    // A hand-built list never asked the host for its images' sizes, which is
    // what decodes a `data:` URL in place.
    for image in list.images() {
        let _ = host.images().size(&image.url);
    }
    let size = list.size();
    let width = size.width.ceil().max(1.0) as i32;
    let height = (size.height.ceil().max(1.0) as u32).min(MAX_HEADLESS_HEIGHT);
    let (fonts, images) = (Arc::clone(host.fonts()), Arc::clone(host.images()));
    std::thread::Builder::new()
        .name("lazywebview-headless".into())
        .spawn(move || {
            let handler = Handler {
                list,
                fonts,
                images,
                background,
                surface: RefCell::new(None),
                painter: RefCell::new(Painter::new()),
                painted: Cell::new(false),
                done: Cell::new(0),
                pixels: RefCell::new(Vec::new()),
                top: Cell::new(0),
                page_height: height,
                band_height: height,
                settle: Cell::new(None),
                watchdog: Cell::new(None),
                out: Rc::default(),
            };
            window_render(handler, width)
        })
        .map_err(|e| format!("cannot start the render thread: {e}"))?
        .join()
        .unwrap_or_else(|_| Err("the render thread panicked".into()))
}

/// The window the band is painted in: as wide as the page and as tall as the
/// screen allows, so the part Windows paints is all of it.
fn window_render(mut handler: Handler, width: i32) -> Result<RgbaImage, String> {
    // SAFETY: a plain constant, and it affects only the calling thread.
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_UNAWARE) };
    // SAFETY: `GetSystemMetrics` reads no memory; it runs after the thread
    // became DPI-unaware, so it answers in the same pixels the window uses.
    let (screen_width, screen_height) =
        unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    let width = width.min(screen_width.max(1));
    handler.band_height = handler
        .page_height
        .min(u32::try_from(screen_height).unwrap_or(1).max(1));
    win32ui::init();
    let name = format!(
        "lazywebview.headless.{}",
        CLASSES.fetch_add(1, Ordering::Relaxed)
    );
    let class = WindowClass::register(&name, handler.background).map_err(|e| e.to_string())?;
    let out = Rc::clone(&handler.out);
    let window = Window::create(
        class,
        None,
        WindowStyle::new().popup().visible(),
        WindowExStyle::new().with(QUIET_WINDOW),
        Rect::new(0, 0, width, handler.band_height as i32),
        "lazywebview",
        handler,
    )
    .map_err(|e| format!("cannot create a window: {e}"))?;
    window.show();
    win32ui::run();
    let result = out.borrow_mut().take();
    drop(window);
    result.unwrap_or_else(|| Err("the window closed before painting".into()))
}

/// Renders `html` the way a host would (on a thread with the engine's
/// stack, with DirectWrite measuring and `data:` images decoded) and paints
/// it. `viewport` is the CSS size the page is laid out for.
pub fn render_html(html: &str, viewport: (f32, f32)) -> Result<RgbaImage, String> {
    let host = DirectWriteHost::new().map_err(|e| e.to_string())?;
    let html = html.to_owned();
    let mut worker_host = host.shared();
    let list = std::thread::Builder::new()
        .stack_size(RENDER_STACK_BYTES)
        .spawn(move || {
            let host = &mut worker_host;
            lazywebview::render(&html, host, &RenderOptions::new(viewport.0, viewport.1)).list
        })
        .map_err(|e| format!("cannot start the render thread: {e}"))?
        .join()
        .map_err(|_| "the render thread panicked".to_owned())?;
    render_to_image(Arc::new(list), &host, Color::rgb(255, 255, 255))
}

/// [`render_to_image`] on white, cut off at `viewport_width` (as the
/// reference screenshots are) and written to `path` as a PNG.
pub fn render_to_png(
    list: Arc<DisplayList>,
    host: &DirectWriteHost,
    viewport_width: f32,
    path: &std::path::Path,
) -> Result<(), String> {
    let mut image = render_to_image(list, host, Color::rgb(255, 255, 255))?;
    crop_width(&mut image, viewport_width);
    crate::decode::write_png(&image, path)
}

fn crop_width(image: &mut RgbaImage, width: f32) {
    let width = (width.max(1.0) as u32).min(image.width);
    if width == image.width {
        return;
    }
    let (from, to) = (image.width as usize * 4, width as usize * 4);
    image.pixels = image
        .pixels
        .chunks_exact(from)
        .flat_map(|row| &row[..to])
        .copied()
        .collect();
    image.width = width;
}
