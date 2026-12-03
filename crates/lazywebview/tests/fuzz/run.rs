//! Running cases: a case is a seed, the input the test makes from it, and a
//! viewport the seed also picks. Every case runs on a thread with the stack
//! `render` is documented to need, under a time limit, and a failure names
//! the test and the seed that replays it.
//!
//! Environment:
//!
//! - `LW_FUZZ_ITERS=N`: cases per test (default 300); raise it for a long run.
//! - `LW_FUZZ_SEED=N`: moves every test to other seeds (default 0).
//! - `LW_FUZZ_CASE=0xHEX`: runs only that case seed, the replay a failure prints.
//! - `LW_FUZZ_TIMEOUT_MS=N`: the limit for one case (default 20000).
//! - `LW_FUZZ_TRACE=1`: prints each case's seed before it runs, for the one
//!   failure that prints nothing: a stack overflow aborts the process.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::mpsc;
use std::time::Duration;

use lazywebview::fuzz::{self, TrivialHost};
use lazywebview::{RENDER_STACK_BYTES, RenderOptions, Size};

use super::rng::{Rng, hash, mix};

/// Cases per test: a few seconds for the whole suite on CI.
const DEFAULT_ITERS: usize = 300;

const VIEWPORTS: &[(f32, f32)] = &[
    (800.0, 800.0),
    (480.0, 800.0),
    (800.0, 800.0),
    (480.0, 800.0),
    (320.0, 568.0),
    (1280.0, 720.0),
    (1.0, 1.0),
    (0.0, 0.0),
    (-5.0, 100.0),
    (100_000.0, 5.0),
    (1.0e30, 1.0e30),
    (f32::NAN, 800.0),
    (800.0, f32::INFINITY),
];

struct Config {
    iters: usize,
    seed: u64,
    replay: Option<u64>,
    timeout: Duration,
    trace: bool,
}

fn number(name: &str) -> Option<u64> {
    let text = std::env::var(name).ok()?;
    let parsed = match text.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16),
        None => text.parse(),
    };
    Some(parsed.unwrap_or_else(|_| panic!("{name}={text} is not a number")))
}

fn config() -> &'static Config {
    static CONFIG: OnceLock<Config> = OnceLock::new();
    CONFIG.get_or_init(|| Config {
        iters: number("LW_FUZZ_ITERS").map_or(DEFAULT_ITERS, |n| n as usize),
        seed: number("LW_FUZZ_SEED").unwrap_or(0),
        replay: number("LW_FUZZ_CASE"),
        timeout: Duration::from_millis(number("LW_FUZZ_TIMEOUT_MS").unwrap_or(20_000)),
        trace: std::env::var_os("LW_FUZZ_TRACE").is_some(),
    })
}

/// The case seeds of test `test`: its own stream, the same on every run.
pub fn seeds(test: &str) -> Vec<u64> {
    let config = config();
    let base = mix(hash(test) ^ config.seed);
    (0..config.iters as u64).map(|i| mix(base ^ i)).collect()
}

/// Runs `make(seed)` for each seed of `test`, or for the replayed one.
pub fn run(test: &str, make: impl Fn(u64) -> String) {
    run_seeds(test, seeds(test), make);
}

/// As [`run`], for a test that chooses its own seeds (a seed it decodes).
pub fn run_seeds(test: &str, seeds: Vec<u64>, make: impl Fn(u64) -> String) {
    let config = config();
    let chosen = config.replay.map_or(seeds, |seed| vec![seed]);
    for seed in chosen {
        let html = make(seed);
        if config.trace {
            eprintln!("[{test}] case 0x{seed:x} ({} bytes)", html.len());
        }
        if let Err(why) = run_case(seed, &html) {
            fail(test, seed, &html, &why);
        }
    }
}

fn run_case(seed: u64, html: &str) -> Result<(), String> {
    let (width, height) = *Rng::new(seed ^ 0x5EED).pick(VIEWPORTS);
    let (sender, receiver) = mpsc::channel();
    let html = html.to_owned();
    let worker = std::thread::Builder::new()
        .stack_size(RENDER_STACK_BYTES)
        .spawn(move || {
            let _ = sender.send(check(&html, width, height));
        })
        .map_err(|e| format!("cannot start the render thread: {e}"))?;
    match receiver.recv_timeout(config().timeout) {
        Ok(result) => {
            let _ = worker.join();
            result
        }
        Err(mpsc::RecvTimeoutError::Timeout) => Err(format!(
            "no answer within {:?} (a hang, or a layout gone exponential)",
            config().timeout
        )),
        Err(mpsc::RecvTimeoutError::Disconnected) => Err(match worker.join() {
            Err(payload) => format!("panicked: {}", message(&payload)),
            Ok(()) => "the render thread ended without a result".to_owned(),
        }),
    }
}

fn message(payload: &Box<dyn std::any::Any + Send>) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("(no message)")
}

/// What one input must satisfy, in the order a bug shows up: the parsers
/// alone (their limits), then the whole pipeline and the list it makes.
fn check(html: &str, width: f32, height: f32) -> Result<(), String> {
    let stats = fuzz::parse_html(html);
    if stats.nodes > fuzz::MAX_NODES {
        return Err(format!(
            "the parser kept {} nodes, over MAX_NODES ({})",
            stats.nodes,
            fuzz::MAX_NODES
        ));
    }
    // The document is depth 0 and a text node may hang below the deepest element.
    if stats.depth > fuzz::MAX_DOM_DEPTH + 1 {
        return Err(format!(
            "the parser nested {} deep, over MAX_DOM_DEPTH ({})",
            stats.depth,
            fuzz::MAX_DOM_DEPTH
        ));
    }
    fuzz::parse_stylesheet(html);
    fuzz::parse_style_attribute(html);
    let page = lazywebview::render(html, &mut TrivialHost, &RenderOptions::new(width, height));
    let viewport = Size {
        width: fuzz::clamp_px(width).max(0.0),
        height: fuzz::clamp_px(height).max(0.0),
    };
    fuzz::check_list(&page.list, viewport)
}

fn fail(test: &str, seed: u64, html: &str, why: &str) -> ! {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fuzz-failures");
    let file = dir.join(format!("{test}-{seed:x}.html"));
    let saved = match std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&file, html)) {
        Ok(()) => format!("input ({} bytes) saved to {}", html.len(), file.display()),
        Err(e) => format!("input not saved: {e}"),
    };
    panic!(
        "fuzz test `{test}` failed on case seed 0x{seed:x}: {why}\n{saved}\n\
         replay: LW_FUZZ_CASE=0x{seed:x} cargo test -p lazywebview --features fuzz --test fuzz {test}"
    );
}
