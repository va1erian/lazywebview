//! The whole pipeline: `render` on arbitrary bytes read as HTML, then the
//! display list's invariants. The first byte picks the viewport.
#![no_main]

use lazywebview::fuzz::{self, TrivialHost};
use lazywebview::{RENDER_STACK_BYTES, RenderOptions, Size};
use libfuzzer_sys::fuzz_target;

const WIDTHS: [f32; 5] = [800.0, 480.0, 320.0, 1280.0, 1.0];

fuzz_target!(|data: &[u8]| {
    let Some((&first, rest)) = data.split_first() else {
        return;
    };
    let html = String::from_utf8_lossy(rest).into_owned();
    let width = WIDTHS[usize::from(first) % WIDTHS.len()];
    // libFuzzer runs on the process's main thread, whose stack is smaller
    // than the one `render` documents it needs.
    let worker = std::thread::Builder::new()
        .stack_size(RENDER_STACK_BYTES)
        .spawn(move || {
            let page =
                lazywebview::render(&html, &mut TrivialHost, &RenderOptions::new(width, 800.0));
            fuzz::check_list(
                &page.list,
                Size {
                    width,
                    height: 800.0,
                },
            )
        });
    match worker.map(|w| w.join()) {
        Ok(Ok(Ok(()))) => {}
        Ok(Ok(Err(why))) => panic!("display list invariant broken: {why}"),
        Ok(Err(_)) => panic!("render panicked"),
        Err(e) => panic!("cannot start the render thread: {e}"),
    }
});
