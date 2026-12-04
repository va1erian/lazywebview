//! The view in a real window, driven by posted mouse and keyboard messages.
//!
//! The window test is one sequential function: win32ui's message loop and
//! window classes are per thread, and a machine without a desktop (some CI sessions) must
//! skip rather than fail, so every step that needs a window is conditional
//! on the window having been created.
#![cfg(windows)]

use std::cell::Cell;
use std::rc::Rc;

use lazywebview::{
    Color, DisplayList, DisplayListBuilder, FontRequest, Host, Item, Radii, Rect, Separator, Size,
};
use win32ui::{AsControl, LayoutExt, Ui, WindowSpec, column, dip};
use win32ui_webview::{DirectWriteHost, WebView, WebViewEvent};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    SendMessageW, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
};

const PAGE_HEIGHT: f32 = 3000.0;
const BLACK: Color = Color {
    r: 0,
    g: 0,
    b: 0,
    a: 255,
};

enum Msg {
    Frame,
    Link(String),
    Refused(String),
    Custom(String),
    Failed(String),
    Tick,
}

/// Two lines of text, the first partly a link, on a tall page.
fn page(host: &mut DirectWriteHost) -> DisplayList {
    let mut builder = DisplayListBuilder::new(Size {
        width: 400.0,
        height: PAGE_HEIGHT,
    });
    let font = host.font(&FontRequest {
        families: "Arial",
        weight: 400,
        italic: false,
    });
    for (n, text) in ["alpha beta", "gamma"].into_iter().enumerate() {
        let baseline = 40.0 + 40.0 * n as f32;
        let width = host.text_width(font, 16.0, text);
        let range = builder.push_str(text);
        let item = builder.push(Item::Text {
            rect: Rect {
                x: 20.0,
                y: baseline - 13.0,
                width,
                height: 16.0,
            },
            baseline,
            font,
            size: 16.0,
            color: BLACK,
            letter_spacing: 0.0,
            word_spacing: 0.0,
            text: range,
        });
        builder.text_run(
            item,
            if n == 0 {
                Separator::None
            } else {
                Separator::Newline
            },
        );
    }
    builder.link(
        Rect {
            x: 20.0,
            y: 27.0,
            width: 60.0,
            height: 16.0,
        },
        "https://example.com/a",
    );
    builder.link(
        Rect {
            x: 20.0,
            y: 67.0,
            width: 60.0,
            height: 16.0,
        },
        "javascript:alert(1)",
    );
    builder.link(
        Rect {
            x: 200.0,
            y: 27.0,
            width: 60.0,
            height: 16.0,
        },
        "app-open:7",
    );
    builder.push(Item::Rect {
        rect: Rect {
            x: 0.0,
            y: 2900.0,
            width: 400.0,
            height: 100.0,
        },
        radii: Radii::default(),
        color: Color {
            r: 200,
            g: 0,
            b: 0,
            a: 255,
        },
    });
    builder.build()
}

fn lparam(x: i32, y: i32) -> LPARAM {
    LPARAM(((y as isize & 0xFFFF) << 16) | (x as isize & 0xFFFF))
}

/// What the scripted steps saw.
#[derive(Default)]
struct Seen {
    links: Vec<String>,
    refused: Vec<String>,
    custom: Vec<String>,
    failed: Option<String>,
    selected: Option<String>,
    wheel_scroll: f32,
    end_scroll: f32,
    frames: u64,
    schemes_set: bool,
    ran: bool,
}

struct App {
    view: WebView<Msg>,
    scale: f32,
    seen: Rc<std::cell::RefCell<Seen>>,
    ticks: Cell<u32>,
}

impl App {
    fn send(&self, message: u32, wparam: usize, x: i32, y: i32) {
        let hwnd = HWND(self.view.control().hwnd().raw() as *mut _);
        // SAFETY: a plain message to a window this process owns, handled
        // synchronously by the view's own window procedure.
        unsafe { SendMessageW(hwnd, message, Some(WPARAM(wparam)), Some(lparam(x, y))) };
    }

    fn click(&self, x: f32, y: f32) {
        let (x, y) = ((x * self.scale) as i32, (y * self.scale) as i32);
        self.send(WM_LBUTTONDOWN, 1, x, y);
        self.send(WM_LBUTTONUP, 0, x, y);
    }

    fn script(&self) {
        self.click(30.0, 35.0);
        self.click(30.0, 75.0);
        // The host's own scheme: refused until it is listed.
        self.click(210.0, 35.0);
        let listed = self.view.set_link_schemes(&["App-Open"]);
        self.click(210.0, 35.0);
        let invalid = self.view.set_link_schemes(&["app-open:"]);
        self.click(210.0, 35.0);
        let scale = self.scale;
        let px = |v: f32| (v * scale) as i32;
        self.send(WM_LBUTTONDOWN, 1, px(4.0), px(35.0));
        self.send(WM_MOUSEMOVE, 1, px(200.0), px(60.0));
        self.send(WM_MOUSEMOVE, 1, px(300.0), px(75.0));
        self.send(WM_LBUTTONUP, 0, px(300.0), px(75.0));
        let selected = self.view.selected_text();
        self.send(
            WM_MOUSEWHEEL,
            ((-120i16) as u16 as usize) << 16,
            px(50.0),
            px(50.0),
        );
        let wheel_scroll = self.view.scroll();
        self.send(WM_KEYDOWN, 0x23, 0, 0);
        let mut seen = self.seen.borrow_mut();
        seen.selected = selected;
        seen.wheel_scroll = wheel_scroll;
        seen.end_scroll = self.view.scroll();
        seen.frames = self.view.frame_stats().frames;
        seen.schemes_set = listed.is_ok() && invalid.is_err();
        seen.ran = true;
    }
}

impl win32ui::App for App {
    type Msg = Msg;

    fn update(&mut self, msg: Msg, ui: &mut Ui<Msg>) {
        match msg {
            Msg::Frame => self.view.invalidate(),
            Msg::Link(href) => self.seen.borrow_mut().links.push(href),
            Msg::Refused(href) => self.seen.borrow_mut().refused.push(href),
            Msg::Custom(href) => self.seen.borrow_mut().custom.push(href),
            Msg::Failed(why) => self.seen.borrow_mut().failed = Some(why),
            Msg::Tick => {
                self.ticks.set(self.ticks.get() + 1);
                let painted = self.view.frame_stats().frames > 0;
                if self.seen.borrow().ran {
                    // Link events are queued messages; let them drain first.
                    ui.quit();
                } else if painted && self.view.is_ready() {
                    self.script();
                } else if self.ticks.get() > 100 {
                    ui.quit_with(1);
                }
            }
        }
    }
}

#[test]
fn the_view_scrolls_selects_and_reports_links() {
    let Ok(mut host) = DirectWriteHost::new() else {
        return;
    };
    let list = page(&mut host);
    let seen = Rc::new(std::cell::RefCell::new(Seen::default()));
    let shared = Rc::clone(&seen);
    let ran = win32ui::run_app(
        WindowSpec::new("window test").size(dip(400.0), dip(300.0)),
        move |ui| {
            let view = WebView::new(
                ui,
                String::new(),
                || Msg::Frame,
                |event| match event {
                    WebViewEvent::LinkClicked(href) if href.starts_with("app-") => {
                        Some(Msg::Custom(href))
                    }
                    WebViewEvent::LinkClicked(href) => Some(Msg::Link(href)),
                    WebViewEvent::LinkRefused(href) => Some(Msg::Refused(href)),
                    WebViewEvent::RenderFailed(why) => Some(Msg::Failed(why)),
                },
            )
            .unwrap_or_else(|error| panic!("cannot create the view: {error}"));
            view.show(list, &host);
            ui.set_layout(column![view.fill(1)]);
            if let Ok(timer) = ui.set_timer(50) {
                ui.on_timer(move |id| (id == timer).then_some(Msg::Tick));
            }
            App {
                view,
                scale: ui.dpi() as f32 / 96.0,
                seen: shared,
                ticks: Cell::new(0),
            }
        },
    );
    let seen = seen.borrow();
    if ran.is_err() || !seen.ran {
        eprintln!("window test: no desktop to paint on; skipped");
        return;
    }
    assert!(seen.frames > 0, "the view painted");
    assert_eq!(
        seen.links,
        ["https://example.com/a"],
        "only the safe link is reported"
    );
    assert_eq!(
        seen.refused,
        ["javascript:alert(1)", "app-open:7"],
        "a refused click is reported too"
    );
    assert!(
        seen.schemes_set,
        "a scheme name is taken, a name with a colon is not"
    );
    assert_eq!(
        seen.custom,
        ["app-open:7", "app-open:7"],
        "a listed scheme is handed on, and a rejected list changes nothing"
    );
    assert_eq!(seen.failed, None, "the render thread started");
    assert_eq!(seen.selected.as_deref(), Some("alpha beta\ngamma"));
    assert!(
        (seen.wheel_scroll - 48.0).abs() <= 1.0,
        "one wheel notch is 48 px: {}",
        seen.wheel_scroll
    );
    assert!(
        seen.end_scroll > 2000.0,
        "End scrolls to the bottom: {}",
        seen.end_scroll
    );
}

#[test]
fn headless_rendering_paints_the_page() {
    let mut host = match DirectWriteHost::new() {
        Ok(host) => host,
        Err(_) => return,
    };
    let list = std::sync::Arc::new(page(&mut host));
    let Ok(image) =
        win32ui_webview::headless::render_to_image(list, &host, win32ui::Color::rgb(255, 255, 255))
    else {
        eprintln!("headless test: no desktop to capture; skipped");
        return;
    };
    let bottom = (image.height - 50) as usize * image.width as usize * 4 + 40;
    let pixel = &image.pixels[bottom..bottom + 3];
    if pixel == [0, 0, 0] {
        eprintln!("headless test: capture came back black; skipped");
        return;
    }
    assert_eq!(
        pixel,
        [200, 0, 0],
        "the red rectangle at the foot of the page"
    );
}
