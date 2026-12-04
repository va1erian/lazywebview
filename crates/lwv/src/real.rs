//! `--mode real`: the engine measures with DirectWrite through
//! `win32ui-webview`, and `--png` paints the page the way a host would.

use lazywebview::Page;

use super::Args;

#[cfg(not(windows))]
pub fn render(_html: String, _args: &Args) -> Result<Page, String> {
    Err("--mode real needs Windows: it measures text with DirectWrite".into())
}

#[cfg(windows)]
pub fn render(html: String, args: &Args) -> Result<Page, String> {
    use std::sync::Arc;

    use lazywebview::RenderOptions;
    use win32ui_webview::DirectWriteHost;
    use win32ui_webview::headless::render_to_png;

    let host = DirectWriteHost::new().map_err(|e| format!("DirectWrite: {e}"))?;
    let mut worker_host = host.shared();
    let options = RenderOptions::new(args.width, args.height);
    let page = std::thread::Builder::new()
        .stack_size(lazywebview::RENDER_STACK_BYTES)
        .spawn(move || lazywebview::render(&html, &mut worker_host, &options))
        .map_err(|e| format!("cannot start the render thread: {e}"))?
        .join()
        .map_err(|_| "the render thread panicked".to_owned())?;
    if let Some(path) = &args.png {
        // The picture needs a desktop that draws (a CI session has none); the
        // layout dump does not, so a failed picture costs only the pixel layer.
        if let Err(error) = render_to_png(Arc::new(page.list.clone()), &host, args.width, path) {
            eprintln!("lwv: no picture: {error}");
        }
    }
    Ok(page)
}
