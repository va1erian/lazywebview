//! Rendering to pixels without a visible app, for the test harness.
//!
//! win32ui has no offscreen render target (`docs/WIN32UI-NEEDS.md`), so the
//! list is painted into a borderless window exactly as big as the page and
//! read back with `PrintWindow`. The window lives on its own thread with DPI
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
        let height = self.list.size().height;
        let outcome = self
            .painter
            .borrow_mut()
            .paint(&mut canvas, &scene, 0.0, height);
        let _ = canvas.end_draw();
        if outcome.deferred_uploads {
            window.invalidate();
        } else if !self.painted.replace(true) {
            self.settle.set(window.set_timer(SETTLE_MS).ok());
        }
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
                self.finish(window, window.capture().map_err(|e| e.to_string()));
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
    let width = (size.width.ceil().max(1.0) as i32).min(16_384);
    let height = (size.height.ceil().max(1.0) as u32).min(MAX_HEADLESS_HEIGHT) as i32;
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
                settle: Cell::new(None),
                watchdog: Cell::new(None),
                out: Rc::default(),
            };
            window_render(handler, width, height)
        })
        .map_err(|e| format!("cannot start the render thread: {e}"))?
        .join()
        .unwrap_or_else(|_| Err("the render thread panicked".into()))
}

fn window_render(handler: Handler, width: i32, height: i32) -> Result<RgbaImage, String> {
    // SAFETY: a plain constant, and it affects only the calling thread.
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_UNAWARE) };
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
        Rect::new(0, 0, width, height),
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

/// [`render_to_image`] on white, written to `path` as a PNG.
pub fn render_to_png(
    list: Arc<DisplayList>,
    host: &DirectWriteHost,
    path: &std::path::Path,
) -> Result<(), String> {
    let image = render_to_image(list, host, Color::rgb(255, 255, 255))?;
    crate::decode::write_png(&image, path)
}
