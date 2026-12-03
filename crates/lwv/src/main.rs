//! `lwv` — what lazywebview made of a fixture, for `tools/lw.py`.
//!
//!     lwv dump PAGE.html --width 800 [--height 800] --mode fixed --json OUT.json [--list OUT.txt]
//!     lwv dump PAGE.html --width 800 --mode real --json OUT.json [--png OUT.png]
//!     lwv bench PAGE.html... [--width 800] [--height 800]
//!
//! `--mode fixed` measures text like the LwFixed test font Chrome is given
//! for the reference: every code point is 1em wide. `--mode real` needs the
//! DirectWrite host of `win32ui-webview` (PLAN.md, track W). The height
//! defaults to the reference viewport's (`tools/reference.py`).

mod real;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use lazywebview::{FontId, FontMetrics, FontRequest, Host, Page, RenderOptions, Size};

/// The 1x1 placeholder `tools/extract.py` puts in place of remote images.
/// Any other URL is an image that did not load.
const PLACEHOLDER: &str = "data:image/gif;base64,R0lGODlhAQABAIAAAMzMzAAAACwAAAAAAQABAAACAkQBADs=";

/// What `tools/reference.py` appends to the page Chrome loads in fixed mode,
/// minus the font itself. The engine must see the same rule: it changes
/// computed style (`<pre>` is 13px only while its family is `monospace`).
/// Elements carrying `data-lw` are left out of the dump on both sides.
const FIXED_FONT_STYLE: &str =
    "<style data-lw>*,*::before,*::after{font-family:LwFixed!important}</style>";

/// The host for `--mode fixed`: LwFixed's metrics, no fonts involved.
struct FixedHost;

impl Host for FixedHost {
    fn font(&mut self, _request: &FontRequest<'_>) -> FontId {
        FontId(0)
    }

    fn font_metrics(&mut self, _font: FontId, size: f32) -> FontMetrics {
        FontMetrics {
            ascent: size * 0.8,
            descent: size * 0.2,
            line_gap: 0.0,
            x_height: size * 0.8,
        }
    }

    fn text_width(&mut self, _font: FontId, size: f32, text: &str) -> f32 {
        text.chars().filter(|c| !zero_width(*c)).count() as f32 * size
    }

    fn image_size(&mut self, url: &str) -> Option<Size> {
        (url == PLACEHOLDER).then_some(Size {
            width: 1.0,
            height: 1.0,
        })
    }
}

/// Code points a shaper gives no advance (Unicode's default ignorables that
/// show up in mail, and controls).
fn zero_width(c: char) -> bool {
    matches!(c as u32,
        0x00..=0x1F | 0x7F..=0x9F | 0xAD | 0x34F | 0x61C | 0x180B..=0x180F | 0x200B..=0x200F
        | 0x202A..=0x202E | 0x2060..=0x206F | 0xFE00..=0xFE0F | 0xFEFF | 0xE0000..=0xE0FFF)
}

/// Renders per page in `bench`; its best is the gated figure.
const BENCH_RUNS: usize = 5;

struct Args {
    pages: Vec<PathBuf>,
    width: f32,
    height: f32,
    mode: String,
    json: Option<PathBuf>,
    list: Option<PathBuf>,
    png: Option<PathBuf>,
}

fn parse(mut raw: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut args = Args {
        pages: Vec::new(),
        width: 800.0,
        height: 800.0,
        mode: "fixed".into(),
        json: None,
        list: None,
        png: None,
    };
    while let Some(arg) = raw.next() {
        let mut value = || raw.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--width" => args.width = value()?.parse().map_err(|_| "--width takes a number")?,
            "--height" => args.height = value()?.parse().map_err(|_| "--height takes a number")?,
            "--mode" => args.mode = value()?,
            "--json" => args.json = Some(value()?.into()),
            "--list" => args.list = Some(value()?.into()),
            "--png" => args.png = Some(value()?.into()),
            _ => args.pages.push(arg.into()),
        }
    }
    if args.pages.is_empty() {
        return Err("no page given".into());
    }
    Ok(args)
}

fn read(page: &PathBuf) -> Result<String, String> {
    let text = std::fs::read_to_string(page).map_err(|e| format!("{}: {e}", page.display()))?;
    Ok(text
        .strip_prefix('\u{feff}')
        .map(str::to_owned)
        .unwrap_or(text))
}

fn dump(args: &Args) -> Result<(), String> {
    let page = match args.mode.as_str() {
        "fixed" if args.png.is_some() => return Err("--png needs --mode real".into()),
        "fixed" => render(read(&args.pages[0])? + FIXED_FONT_STYLE, args)?,
        "real" => real::render(read(&args.pages[0])?, args)?,
        other => return Err(format!("--mode {other} is not fixed or real")),
    };
    if let Some(path) = &args.json {
        std::fs::write(path, page.dump.to_json()).map_err(|e| e.to_string())?;
    }
    if let Some(path) = &args.list {
        std::fs::write(path, lazywebview::dump::display_list_text(&page.list))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Renders on a thread with the stack the engine asks for, as a host does.
/// The thread is part of what `bench` times; spawning one is microseconds.
fn render(html: String, args: &Args) -> Result<Page, String> {
    let options = RenderOptions::new(args.width, args.height);
    std::thread::Builder::new()
        .stack_size(lazywebview::RENDER_STACK_BYTES)
        .spawn(move || lazywebview::render(&html, &mut FixedHost, &options))
        .map_err(|e| format!("cannot start the render thread: {e}"))?
        .join()
        .map_err(|_| "the render thread panicked".to_owned())
}

/// One JSON line per page: the best and the median of a few runs, in
/// milliseconds.
fn bench(args: &Args) -> Result<(), String> {
    for path in &args.pages {
        let html = read(path)? + FIXED_FONT_STYLE;
        let mut times = Vec::with_capacity(BENCH_RUNS);
        let mut items = 0;
        for _ in 0..BENCH_RUNS {
            let start = Instant::now();
            let page = render(html.clone(), args)?;
            times.push(start.elapsed().as_secs_f64() * 1000.0);
            items = page.list.items().len();
        }
        times.sort_by(f64::total_cmp);
        let (best, median) = (times[0], times[times.len() / 2]);
        let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("?");
        println!(
            "{{\"name\":\"{name}\",\"render_ms\":{best:.3},\"median_ms\":{median:.3},\"items\":{items}}}"
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut raw = std::env::args().skip(1);
    let result = match raw.next().as_deref() {
        Some("dump") => parse(raw).and_then(|args| dump(&args)),
        Some("bench") => parse(raw).and_then(|args| bench(&args)),
        _ => Err("usage: lwv dump|bench PAGE.html [--width W] [--height H] [--mode fixed|real] [--json OUT] [--list OUT] [--png OUT]".into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("lwv: {message}");
            ExitCode::FAILURE
        }
    }
}
