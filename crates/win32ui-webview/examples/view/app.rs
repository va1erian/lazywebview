//! The window, the command line and the benchmark of the `view` example.

use std::path::{Path, PathBuf};
use std::time::Duration;

use lazywebview::DisplayList;
use win32ui::{LayoutExt, Rect as PxRect, Ui, WindowSpec, column, dip};
use win32ui_webview::{DirectWriteHost, WebView, WebViewEvent};

use super::demo;

enum Msg {
    FrameReady,
    Link(String),
    LinkRefused(String),
    RenderFailed(String),
    Tick,
}

/// What the command line asked for.
struct Options {
    page: Option<PathBuf>,
    demo: bool,
    bench: bool,
    items: usize,
    step: f32,
    screenshot: Option<PathBuf>,
    headless: Option<PathBuf>,
    width: f32,
    height: f32,
    scroll: f32,
}

fn parse() -> std::result::Result<Options, String> {
    let mut options = Options {
        page: None,
        demo: false,
        bench: false,
        items: 20_000,
        step: 37.0,
        screenshot: None,
        headless: None,
        width: 820.0,
        height: 700.0,
        scroll: 0.0,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        let number = |text: String| {
            text.parse::<f32>()
                .map_err(|_| format!("{arg} takes a number"))
        };
        match arg.as_str() {
            "--demo" => options.demo = true,
            "--bench" => options.bench = true,
            "--items" => options.items = value()?.parse().map_err(|_| "--items takes a number")?,
            "--step" => options.step = number(value()?)?,
            "--screenshot" => options.screenshot = Some(value()?.into()),
            "--headless" => options.headless = Some(value()?.into()),
            "--width" => options.width = number(value()?)?,
            "--height" => options.height = number(value()?)?,
            "--scroll" => options.scroll = number(value()?)?,
            flag if flag.starts_with("--") => return Err(format!("unknown flag {flag}")),
            path => options.page = Some(path.into()),
        }
    }
    if !(options.demo || options.bench || options.page.is_some()) {
        return Err("give an HTML file, --demo or --bench".into());
    }
    Ok(options)
}

struct App {
    view: WebView<Msg>,
    options: Options,
    ticks: u32,
    steps: Vec<Duration>,
    replays: Vec<Duration>,
}

/// How many ticks (50 ms each) to wait for a page before giving up.
const PATIENCE: u32 = 400;

impl win32ui::App for App {
    type Msg = Msg;

    fn update(&mut self, msg: Msg, ui: &mut Ui<Msg>) {
        match msg {
            Msg::FrameReady => self.view.invalidate(),
            Msg::Link(href) => eprintln!("view: link clicked: {href}"),
            Msg::LinkRefused(href) => eprintln!("view: link refused: {href}"),
            Msg::RenderFailed(why) => {
                eprintln!("view: {why}");
                ui.quit_with(1);
            }
            Msg::Tick => {
                self.ticks += 1;
                if self.options.bench {
                    self.bench_step(ui);
                } else if self.view.is_ready() && self.ticks > 4 {
                    self.view.set_scroll(self.options.scroll);
                    if self.ticks > 8 && self.options.screenshot.is_some() {
                        self.screenshot(ui);
                    }
                } else if self.ticks > PATIENCE {
                    eprintln!("view: the page never settled");
                    ui.quit_with(1);
                }
            }
        }
    }
}

impl App {
    fn screenshot(&self, ui: &mut Ui<Msg>) {
        let Some(path) = &self.options.screenshot else {
            return;
        };
        let outcome = ui
            .capture()
            .map_err(|e| e.to_string())
            .and_then(|image| crop(&image, ui.window_rect(), self.view.window_rect()))
            .and_then(|image| win32ui_webview::write_png(&image, path));
        match outcome {
            Ok(()) => eprintln!("view: wrote {}", path.display()),
            Err(error) => {
                eprintln!("view: screenshot failed: {error}");
                ui.quit_with(1);
                return;
            }
        }
        ui.quit();
    }

    /// One frame of the scrolling benchmark per tick: scroll a notch, then
    /// read how long the frame before took.
    fn bench_step(&mut self, ui: &mut Ui<Msg>) {
        const FRAMES: usize = 240;
        let stats = self.view.frame_stats();
        if stats.frames > 3 && self.ticks > 8 {
            self.steps.push(stats.last);
            self.replays.push(stats.last_replay);
        }
        if self.steps.len() >= FRAMES {
            report(&self.steps, &self.replays, self.view.content_height());
            ui.quit();
            return;
        }
        if self.ticks > PATIENCE * 20 {
            eprintln!("view: the benchmark never settled");
            ui.quit_with(1);
            return;
        }
        let scrolled = self.steps.len() as f32 * self.options.step;
        self.view.set_scroll(scrolled);
    }
}

/// The part of the window capture `inner` (the view, in screen pixels) covers.
fn crop(
    image: &win32ui::RgbaImage,
    outer: PxRect,
    inner: PxRect,
) -> std::result::Result<win32ui::RgbaImage, String> {
    let (x, y) = (
        (inner.left - outer.left).max(0) as u32,
        (inner.top - outer.top).max(0) as u32,
    );
    let (width, height) = (inner.width() as u32, inner.height() as u32);
    if x + width > image.width || y + height > image.height {
        return Err("the view lies outside the captured window".into());
    }
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for row in y..y + height {
        let start = ((row * image.width + x) * 4) as usize;
        pixels.extend_from_slice(
            image
                .pixels
                .get(start..start + (width * 4) as usize)
                .ok_or("short capture")?,
        );
    }
    Ok(win32ui::RgbaImage {
        width,
        height,
        pixels,
    })
}

fn report(frames: &[Duration], replays: &[Duration], page_height: f32) {
    let ms = |durations: &[Duration]| -> (f64, f64, f64) {
        let mut sorted: Vec<f64> = durations.iter().map(|d| d.as_secs_f64() * 1000.0).collect();
        sorted.sort_by(f64::total_cmp);
        let mean = sorted.iter().sum::<f64>() / sorted.len().max(1) as f64;
        let at = |q: f64| {
            sorted
                .get(((sorted.len() as f64 * q) as usize).min(sorted.len().saturating_sub(1)))
                .copied()
                .unwrap_or(0.0)
        };
        (mean, at(0.95), at(1.0))
    };
    let (mean, p95, worst) = ms(frames);
    let (rmean, rp95, rworst) = ms(replays);
    eprintln!(
        "view: page {page_height:.0} px tall, {} frames scrolled",
        frames.len()
    );
    eprintln!(
        "view: paint to end of draw   mean {mean:.2} ms  p95 {p95:.2} ms  worst {worst:.2} ms"
    );
    eprintln!(
        "view: replay only (no EndDraw) mean {rmean:.2} ms  p95 {rp95:.2} ms  worst {rworst:.2} ms"
    );
}

pub fn run() {
    let options = match parse() {
        Ok(options) => options,
        Err(message) => {
            eprintln!("view: {message}");
            eprintln!(
                "usage: view FILE.html | --demo | --bench  [--screenshot OUT.png] [--headless OUT.png] [--width W] [--height H] [--scroll Y] [--items N] [--step PX]"
            );
            std::process::exit(2);
        }
    };
    let Ok(mut host) = DirectWriteHost::new() else {
        eprintln!("view: DirectWrite is unavailable");
        std::process::exit(1);
    };
    let list: Option<DisplayList> = if options.bench && options.page.is_none() {
        Some(demo::long(&mut host, options.items))
    } else if options.demo {
        Some(demo::everything(&mut host))
    } else {
        None
    };
    if let (true, Some(list)) = (options.bench, &list) {
        eprintln!("view: the list has {} items", list.items().len());
    }
    if let Some(path) = &options.headless {
        std::process::exit(headless(list, &host, path));
    }
    let html = match &options.page {
        Some(path) => match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("view: cannot read {}: {error}", path.display());
                std::process::exit(1);
            }
        },
        None => String::new(),
    };
    let ran = win32ui::run_app(
        WindowSpec::new("win32ui-webview").size(dip(options.width), dip(options.height)),
        |ui| {
            let view = WebView::new(
                ui,
                html,
                || Msg::FrameReady,
                |event| match event {
                    WebViewEvent::LinkClicked(href) => Some(Msg::Link(href)),
                    WebViewEvent::LinkRefused(href) => Some(Msg::LinkRefused(href)),
                    WebViewEvent::RenderFailed(why) => Some(Msg::RenderFailed(why)),
                },
            )
            .unwrap_or_else(|error| {
                eprintln!("view: cannot create the view: {error}");
                std::process::exit(1);
            });
            if let Some(list) = list {
                view.show(list, &host);
            }
            ui.set_layout(column![view.fill(1)]);
            if let Ok(timer) = ui.set_timer(50) {
                ui.on_timer(move |id| (id == timer).then_some(Msg::Tick));
            }
            App {
                view,
                options,
                ticks: 0,
                steps: Vec::new(),
                replays: Vec::new(),
            }
        },
    );
    if let Err(error) = ran {
        eprintln!("view: {error}");
        std::process::exit(1);
    }
}

fn headless(list: Option<DisplayList>, host: &DirectWriteHost, path: &Path) -> i32 {
    let Some(list) = list else {
        eprintln!("view: --headless needs --demo");
        return 2;
    };
    let result = win32ui_webview::headless::render_to_image(
        std::sync::Arc::new(list),
        host,
        win32ui::Color::rgb(255, 255, 255),
    )
    .and_then(|image| win32ui_webview::write_png(&image, path));
    match result {
        Ok(()) => {
            eprintln!("view: wrote {}", path.display());
            0
        }
        Err(error) => {
            eprintln!("view: {error}");
            1
        }
    }
}
