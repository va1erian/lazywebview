//! Shows an HTML file, or a hand-built display list, in a win32ui window.
//!
//! ```text
//! view FILE.html [--width W] [--height H] [--scroll Y] [--screenshot OUT.png]
//! view --demo [--screenshot OUT.png | --headless OUT.png]
//! view --bench [--items N] [--step PX]
//! view FILE.html --bench [--step PX]
//! ```
//!
//! `--screenshot` waits until the page is ready, captures the view and exits.
//! `--headless` paints the demo list without a visible app (scale 1, as the
//! test harness does). `--bench` scrolls a long hand-built list, or the page
//! given, and reports how long frames take.

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod demo;

#[cfg(windows)]
fn main() {
    app::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("view: win32ui-webview hosts lazywebview in a Windows window");
}
