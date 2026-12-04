//! The public [`WebView`]: an HTML view hosted in its own win32ui child
//! window, laid out on a worker thread and replayed with Direct2D.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use lazywebview::{ColorScheme, DisplayList};
use win32ui::{Color, Custom, Result, Ui};

use crate::images::{ImageFetcher, ImageStore, Wake};
use crate::links::{InvalidScheme, LinkSchemes};
use crate::text::DirectWriteHost;
use crate::widget::{FrameStats, WebViewEvent, WebWidget};

/// An HTML view in a child window. Its API is the part of the other HTML
/// views' (`litehtml_view_d2d::HtmlView`, `blitz_view_d2d::BlitzHtmlView`)
/// that esMail's reading pane calls, so switching engines is one line.
/// Selection, copy and scrolling happen inside the view.
///
/// `on_frame` is the app message that tells the host the worker has sent
/// something new: call [`invalidate`](Self::invalidate) when it arrives.
/// `on_event` maps the view's [`WebViewEvent`]s to the app's message type.
pub struct WebView<M: 'static> {
    custom: Custom<WebWidget, M>,
    images: Arc<ImageStore>,
}

impl<M: Send + 'static> WebView<M> {
    /// Creates the view, loading `html`, and starts its worker thread. If
    /// that thread cannot be started the view is still made, blank, and
    /// [`WebViewEvent::RenderFailed`] is queued for the host.
    pub fn new(
        ui: &mut Ui<M>,
        html: String,
        on_frame: impl Fn() -> M + Send + Sync + 'static,
        on_event: impl Fn(WebViewEvent) -> Option<M> + 'static,
    ) -> Result<WebView<M>> {
        let images = Arc::new(ImageStore::new());
        let proxy = ui.proxy();
        let wake: Wake = Arc::new(move || {
            let _ = proxy.send(on_frame());
        });
        let scale = ui.dpi() as f32 / 96.0;
        let widget = WebWidget::new(Arc::clone(&images), wake, ui.hwnd(), scale)?;
        let failed = widget
            .render_failure()
            .and_then(|why| on_event(WebViewEvent::RenderFailed(why.to_owned())));
        let view = WebView {
            custom: Custom::new(ui, widget)?.on_event(on_event),
            images,
        };
        if let Some(message) = failed {
            ui.emit(message);
        }
        view.load(html);
        Ok(view)
    }
}

impl<M: 'static> WebView<M> {
    fn widget(&self) -> Rc<RefCell<WebWidget>> {
        self.custom.widget()
    }

    /// Loads a new page, replacing whatever is shown once it is laid out.
    pub fn load(&self, html: String) {
        self.widget().borrow().load(html);
        self.custom.invalidate();
    }

    /// Shows a display list built by hand (with `host`'s fonts) instead of a
    /// document: for tests and demos of the painter.
    pub fn show(&self, list: DisplayList, host: &DirectWriteHost) {
        self.widget().borrow().show(list, Arc::clone(host.fonts()));
        self.custom.invalidate();
    }

    /// The view's rectangle in screen coordinates, in device pixels.
    pub fn window_rect(&self) -> win32ui::Rect {
        self.custom.window_rect()
    }

    /// Sets how `http(s)` images are fetched, or `None` (the default) to
    /// leave them unloaded. The fetcher runs on background threads and may
    /// block. `data:` images need no fetcher; every other scheme is refused.
    pub fn set_image_fetcher(&self, fetcher: Option<ImageFetcher>) {
        self.images.set_fetcher(fetcher);
        self.widget().borrow().refetch();
        self.custom.invalidate();
    }

    /// Sets the colour behind the document and wherever it paints nothing
    /// (white by default).
    pub fn set_background(&self, color: Color) {
        self.widget().borrow().set_background(color);
        self.custom.invalidate();
    }

    /// Sets what `@media (prefers-color-scheme)` sees, and lays the page out
    /// again.
    pub fn set_color_scheme(&self, scheme: ColorScheme) {
        self.widget().borrow().set_color_scheme(scheme);
        self.custom.invalidate();
    }

    /// Sets the link schemes handed on with [`WebViewEvent::LinkClicked`]
    /// besides the built-in `http`, `https`, `mailto` and `tel`, replacing
    /// any set before; an empty list restores the default. Names come
    /// without their colon (`"esmail-attachment"`) and compare without
    /// regard to case. If one is not a scheme name nothing changes. A click
    /// on any other link raises [`WebViewEvent::LinkRefused`].
    pub fn set_link_schemes(&self, extra: &[&str]) -> std::result::Result<(), InvalidScheme> {
        self.widget()
            .borrow()
            .set_link_schemes(LinkSchemes::new(extra)?);
        Ok(())
    }

    /// Whether the page is laid out for the newest size and every image it
    /// uses has been fetched or has failed.
    pub fn is_ready(&self) -> bool {
        self.widget().borrow().is_ready()
    }

    /// Takes in what the worker finished and repaints: call it when
    /// `on_frame`'s message arrives.
    pub fn invalidate(&self) {
        self.widget().borrow().poll();
        self.custom.invalidate();
    }

    /// Selects all the text on the page.
    pub fn select_all(&self) {
        self.widget().borrow().select_all();
        self.custom.invalidate();
    }

    /// The selected text, as Ctrl+C would copy it.
    pub fn selected_text(&self) -> Option<String> {
        self.widget().borrow().selected_text()
    }

    /// The scroll offset in CSS px.
    pub fn scroll(&self) -> f32 {
        self.widget().borrow().scroll()
    }

    /// Scrolls to `css_px` from the top, clamped to the page.
    pub fn set_scroll(&self, css_px: f32) {
        self.widget().borrow().set_scroll(css_px);
        self.custom.invalidate();
    }

    /// How long recent frames took to paint.
    pub fn frame_stats(&self) -> FrameStats {
        self.widget().borrow().frame_stats()
    }

    /// The page's height in CSS px, 0 before the first render.
    pub fn content_height(&self) -> f32 {
        self.widget().borrow().content_height()
    }
}

impl<M: 'static> win32ui::AsControl for WebView<M> {
    fn control(&self) -> &win32ui::Control {
        self.custom.control()
    }
}
