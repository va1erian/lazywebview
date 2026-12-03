//! The style sheet parser and the `style=` attribute parser.
#![no_main]

use lazywebview::fuzz;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let css = String::from_utf8_lossy(data);
    fuzz::parse_stylesheet(&css);
    fuzz::parse_style_attribute(&css);
});
