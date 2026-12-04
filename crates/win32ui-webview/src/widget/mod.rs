//! The owner-drawn widget behind [`WebView`](crate::WebView): it keeps the
//! newest rendered page, scrolls it, and replays the visible band with the
//! [`Painter`].
//!
//! All state sits behind `RefCell`s because win32ui's `CustomWidget` hands
//! out `&self`. Paint and input never overlap (one UI thread, and repaints
//! are queued), so a borrow is never held across either.

mod input;
mod scroll;

use std::cell::RefCell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use lazywebview::{ColorScheme, DisplayList};
use win32ui::d2d::{D2dCanvas, RectF};
use win32ui::gdi::Canvas;
use win32ui::{Color, CustomWidget, Hwnd, Input, Rect, Renderer, Theme, WidgetCx};

use crate::fonts::Fonts;
use crate::images::{ImageStore, Wake};
use crate::limits::MAX_IMAGE_REQUESTS;
use crate::links::LinkSchemes;
use crate::paint::{Painter, Scene};
use crate::selection::Selection;
use crate::worker::{Job, Rendered, Worker};

/// An event a [`WebView`](crate::WebView) raises.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebViewEvent {
    /// The user clicked a link whose target is safe to hand on (`http`,
    /// `https`, `mailto`, `tel`, or a scheme the host added with
    /// `WebView::set_link_schemes`); the host decides what to do with it.
    LinkClicked(String),
    /// The user clicked a link the view will not hand on: another scheme
    /// (`javascript:`, `file:`), a local or relative path, a `#fragment`, or
    /// a target holding control characters. The text is the `href` made fit
    /// to show: control and invisible characters dropped, the white space
    /// around it removed, cut to
    /// [`MAX_REFUSED_HREF_CHARS`](crate::limits::MAX_REFUSED_HREF_CHARS)
    /// with an ellipsis. It is for telling the user, never for opening; a
    /// link left blank by that raises nothing.
    LinkRefused(String),
    /// The render thread could not be started, so no page will ever be laid
    /// out and the view stays blank; the text says why. Raised once, while
    /// the view is being created.
    RenderFailed(String),
}

/// How long frames took, for judging scrolling.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FrameStats {
    /// Frames painted since the view was made.
    pub frames: u64,
    /// The last frame, from the start of painting to the end of the draw
    /// (Direct2D's `EndDraw` included).
    pub last: Duration,
    /// The slowest frame so far.
    pub worst: Duration,
    /// The last frame's replay alone: issuing the draw calls, before
    /// `EndDraw` flushes them.
    pub last_replay: Duration,
}

/// A press of the left button that has not been released.
#[derive(Clone, Copy)]
pub(super) enum Drag {
    /// Selecting text from `anchor`; `moved` once the pointer left the
    /// click slop, which stops the release from being a click.
    Text {
        anchor: Option<lazywebview::TextPosition>,
        press: (i32, i32),
        moved: bool,
    },
    /// Dragging the scrollbar thumb, grabbed `grab` px below its top.
    Thumb { grab: f32 },
}

pub(super) struct State {
    pub html: Arc<str>,
    pub fonts: Arc<Fonts>,
    /// The generation of the newest job sent.
    pub generation: u64,
    /// Renders older than this belong to a previous document.
    pub load_generation: u64,
    /// The next job is for a new document: render it without waiting.
    pub urgent: bool,
    /// The first render of a new document has not arrived: when it does,
    /// scroll to the top and forget the selection.
    pub reset_pending: bool,
    pub page: Option<Rendered>,
    /// The page is a list handed in with `show`: there is no HTML to lay out
    /// again when the window changes size.
    pub prebuilt: bool,
    /// The viewport (CSS px) the newest job was made for.
    pub requested: (f32, f32),
    /// The viewport (CSS px) at the last paint.
    pub viewport: (f32, f32),
    pub scale: f32,
    /// Scroll offset in device pixels.
    pub scroll: i32,
    pub wheel_rest: f32,
    pub background: Color,
    pub scheme: ColorScheme,
    pub links: LinkSchemes,
    pub selection: Option<Selection>,
    pub drag: Option<Drag>,
    pub seen_arrivals: u64,
    /// The arrival count a relayout was last asked for, so one image does
    /// not cause a render per poll.
    pub relayout_epoch: u64,
    /// A frame left work (an upload) for the next one.
    pub repaint: bool,
    pub frame_started: Option<Instant>,
    pub stats: FrameStats,
}

pub(crate) struct WebWidget {
    worker: Worker,
    images: Arc<ImageStore>,
    pub(super) state: RefCell<State>,
    painter: RefCell<Painter>,
    pub(super) clipboard_owner: Hwnd,
}

impl WebWidget {
    pub fn new(
        images: Arc<ImageStore>,
        wake: Wake,
        clipboard_owner: Hwnd,
        scale: f32,
    ) -> win32ui::Result<WebWidget> {
        images.set_wake(Some(Arc::clone(&wake)));
        Ok(WebWidget {
            worker: Worker::start(Arc::clone(&images), wake),
            images,
            state: RefCell::new(State {
                html: "".into(),
                fonts: Arc::new(Fonts::new()?),
                generation: 0,
                load_generation: 0,
                urgent: true,
                reset_pending: false,
                page: None,
                prebuilt: false,
                requested: (0.0, 0.0),
                viewport: (0.0, 0.0),
                scale,
                scroll: 0,
                wheel_rest: 0.0,
                background: Color::rgb(255, 255, 255),
                scheme: ColorScheme::Light,
                links: LinkSchemes::default(),
                selection: None,
                drag: None,
                seen_arrivals: 0,
                relayout_epoch: 0,
                repaint: false,
                frame_started: None,
                stats: FrameStats::default(),
            }),
            painter: RefCell::new(Painter::new()),
            clipboard_owner,
        })
    }

    /// Starts a new document; the current page stays on show until the new
    /// one is laid out.
    pub fn load(&self, html: String) {
        let mut state = self.state.borrow_mut();
        // A new `Fonts` per document keeps win32ui's never-evicting font
        // table from growing across a reader's whole session.
        if let Ok(fonts) = Fonts::new() {
            state.fonts = Arc::new(fonts);
        }
        state.html = html.into();
        state.prebuilt = false;
        state.generation += 1;
        state.load_generation = state.generation;
        state.urgent = true;
        state.reset_pending = true;
        state.requested = (0.0, 0.0);
    }

    /// Shows a ready-made list, laid out with the faces of `fonts`, in place
    /// of a document: for tests and demos that build lists by hand.
    pub fn show(&self, list: DisplayList, fonts: Arc<Fonts>) {
        let mut state = self.state.borrow_mut();
        state.generation += 1;
        state.load_generation = state.generation;
        state.prebuilt = true;
        let done = Rendered {
            generation: state.generation,
            list: Arc::new(list),
            fonts,
            image_epoch: self.images.arrivals(),
        };
        state.reset_pending = true;
        self.adopt(&mut state, done);
    }

    /// Asks for the images of the current page again: a new fetcher may get
    /// ones the last could not.
    pub fn refetch(&self) {
        if let Some(page) = &self.state.borrow().page {
            for image in page.list.images().iter().take(MAX_IMAGE_REQUESTS) {
                self.images.request(&image.url);
            }
        }
    }

    pub fn set_background(&self, color: Color) {
        self.state.borrow_mut().background = color;
    }

    pub fn set_color_scheme(&self, scheme: ColorScheme) {
        let mut state = self.state.borrow_mut();
        state.scheme = scheme;
        state.requested = (0.0, 0.0);
    }

    pub fn set_link_schemes(&self, links: LinkSchemes) {
        self.state.borrow_mut().links = links;
    }

    /// Why there is no render thread, if it could not be started.
    pub fn render_failure(&self) -> Option<&str> {
        self.worker.failure()
    }

    pub fn frame_stats(&self) -> FrameStats {
        self.state.borrow().stats
    }

    /// Sends a render job for the current viewport.
    fn render(&self, state: &mut State) {
        state.generation += 1;
        state.requested = state.viewport;
        self.worker.send(Job {
            generation: state.generation,
            html: Arc::clone(&state.html),
            width: state.viewport.0,
            height: state.viewport.1,
            color_scheme: state.scheme,
            fonts: Arc::clone(&state.fonts),
            immediate: std::mem::take(&mut state.urgent),
        });
    }

    /// Takes in what the worker and the image threads have finished: the
    /// newest render, and images that arrived. Returns whether anything
    /// changed that needs a repaint.
    pub fn poll(&self) -> bool {
        let mut state = self.state.borrow_mut();
        let mut changed = false;
        if let Some(done) = self.worker.latest()
            && done.generation >= state.load_generation
            && state
                .page
                .as_ref()
                .is_none_or(|p| done.generation > p.generation)
        {
            self.adopt(&mut state, done);
            changed = true;
        }
        let arrivals = self.images.arrivals();
        if arrivals != state.seen_arrivals {
            state.seen_arrivals = arrivals;
            changed = true;
            if arrivals > state.relayout_epoch && !state.prebuilt && self.layout_is_stale(&state) {
                state.relayout_epoch = arrivals;
                self.render(&mut state);
            }
        }
        changed
    }

    fn adopt(&self, state: &mut State, done: Rendered) {
        for image in done.list.images().iter().take(MAX_IMAGE_REQUESTS) {
            self.images.request(&image.url);
        }
        self.painter.borrow_mut().reset();
        state.page = Some(done);
        if std::mem::take(&mut state.reset_pending) {
            state.scroll = 0;
            state.selection = None;
        }
        state.scroll = scroll::clamp(state.scroll, content_px(state), viewport_px(state));
        state.stats = FrameStats::default();
    }

    /// Whether an image that layout used arrived after the page was laid out.
    fn layout_is_stale(&self, state: &State) -> bool {
        state.page.as_ref().is_some_and(|page| {
            page.list.images().iter().any(|image| {
                image.affects_layout && self.images.arrived_after(&image.url, page.image_epoch)
            })
        })
    }

    /// Whether the page is laid out for the newest document and size, and
    /// every image it uses has been settled.
    pub fn is_ready(&self) -> bool {
        self.poll();
        let state = self.state.borrow();
        state.page.as_ref().is_some_and(|page| {
            page.generation == state.generation
                && !page
                    .list
                    .images()
                    .iter()
                    .any(|image| self.images.is_pending(&image.url))
        })
    }

    /// The page's height in CSS px, 0 before the first render.
    pub fn content_height(&self) -> f32 {
        let state = self.state.borrow();
        state
            .page
            .as_ref()
            .map_or(0.0, |page| page.list.size().height)
    }

    /// The scroll offset in CSS px.
    pub fn scroll(&self) -> f32 {
        let state = self.state.borrow();
        state.scroll as f32 / state.scale
    }

    pub fn set_scroll(&self, css_px: f32) {
        let mut state = self.state.borrow_mut();
        let wanted = (css_px * state.scale).round() as i32;
        state.scroll = scroll::clamp(wanted, content_px(&state), viewport_px(&state));
    }

    pub fn select_all(&self) {
        let mut state = self.state.borrow_mut();
        state.selection = state
            .page
            .as_ref()
            .and_then(|page| crate::selection::whole_page(&page.list));
    }

    /// The selected text as Ctrl+C would copy it.
    pub fn selected_text(&self) -> Option<String> {
        let state = self.state.borrow();
        let selection = state.selection.filter(|s| !s.is_empty())?;
        let page = state.page.as_ref()?;
        let (from, to) = selection.ordered();
        Some(page.list.selected_text(from, to))
    }

    fn draw_scrollbar(state: &State, canvas: &mut D2dCanvas<'_>, bounds: RectF) {
        let scale = state.scale;
        let Some(thumb) = scroll::thumb(content_px(state), viewport_px(state), state.scroll, scale)
        else {
            return;
        };
        let x = bounds.right - (scroll::BAR_MARGIN + scroll::BAR_WIDTH);
        let top = thumb.top / scale;
        let rect = RectF::new(x, top, x + scroll::BAR_WIDTH, top + thumb.height / scale);
        let tint = if state.background.luminance() < 0.5 {
            255
        } else {
            0
        };
        let alpha = if matches!(state.drag, Some(Drag::Thumb { .. })) {
            150
        } else {
            105
        };
        canvas.fill_rounded_rect_rgba(
            rect,
            scroll::BAR_WIDTH / 2.0,
            win32ui::d2d::Rgba::with_alpha(tint, tint, tint, alpha),
        );
    }
}

/// The page's height in device pixels.
pub(super) fn content_px(state: &State) -> i32 {
    state.page.as_ref().map_or(0, |page| {
        (page.list.size().height * state.scale).ceil() as i32
    })
}

/// The window's height in device pixels.
pub(super) fn viewport_px(state: &State) -> i32 {
    (state.viewport.1 * state.scale).round() as i32
}

impl CustomWidget for WebWidget {
    type Event = WebViewEvent;

    fn paint(&self, canvas: &Canvas, bounds: Rect, _theme: &Theme) {
        canvas.fill_rect(bounds, self.state.borrow().background);
    }

    fn renderer(&self) -> Renderer {
        Renderer::Direct2D
    }

    fn wants_arrow_keys(&self) -> bool {
        true
    }

    fn paint_d2d(&self, canvas: &mut D2dCanvas<'_>, bounds: RectF, _theme: &Theme) {
        let started = Instant::now();
        let mut state = self.state.borrow_mut();
        state.frame_started = Some(started);
        state.scale = canvas.scale();
        state.viewport = (bounds.width(), bounds.height());
        let wanted = state.viewport;
        let differs = |a: f32, b: f32| (a - b).abs() >= 0.5;
        if !state.prebuilt
            && wanted.0 >= 1.0
            && (differs(wanted.0, state.requested.0) || differs(wanted.1, state.requested.1))
        {
            self.render(&mut state);
        }
        state.scroll = scroll::clamp(state.scroll, content_px(&state), viewport_px(&state));
        canvas.clear(state.background);
        if let Some(page) = &state.page {
            let top = state.scroll as f32 / state.scale;
            canvas.set_translation(0.0, -top);
            let scene = Scene {
                list: &page.list,
                fonts: &page.fonts,
                images: &self.images,
                selection: state.selection,
            };
            let outcome =
                self.painter
                    .borrow_mut()
                    .paint(canvas, &scene, top, top + bounds.height());
            state.repaint = outcome.deferred_uploads;
            canvas.set_translation(0.0, 0.0);
        }
        Self::draw_scrollbar(&state, canvas, bounds);
        state.stats.last_replay = started.elapsed();
    }

    fn input(&self, input: Input, cx: &mut WidgetCx<WebViewEvent>) {
        input::handle(self, input, cx);
    }
}
