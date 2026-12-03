//! The HTML tokenizer and tree builder alone, and the limits they enforce.
#![no_main]

use lazywebview::fuzz;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let stats = fuzz::parse_html(&String::from_utf8_lossy(data));
    assert!(stats.nodes <= fuzz::MAX_NODES, "{} nodes", stats.nodes);
    assert!(
        stats.depth <= fuzz::MAX_DOM_DEPTH + 1,
        "{} deep",
        stats.depth
    );
});
