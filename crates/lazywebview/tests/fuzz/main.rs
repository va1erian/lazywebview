//! Seeded, deterministic mutation tests: the LazyOS way of fuzzing, run by
//! `cargo test --features fuzz` so every change to the engine is fuzzed on
//! CI. Each test feeds inputs through the whole of `lazywebview::render` (and
//! the parsers alone) and checks that nothing panics or hangs, that the
//! parser's limits hold, and that the display list satisfies
//! `lazywebview::fuzz::check_list`. See `run.rs` for the environment
//! variables: a longer run, a replay, a trace.

mod dict;
mod fixtures;
mod generate;
mod mutate;
mod rng;
mod run;

use rng::Rng;

/// Fixtures up to this size are truncated at every byte offset; larger ones
/// at a few random offsets.
const EXHAUSTIVE_BYTES: usize = 128;
const OFFSETS_PER_LARGE_FIXTURE: usize = 8;

/// A random fixture, a seed-chosen mutation of it.
#[test]
fn mutated_fixtures() {
    run::run("mutated_fixtures", |seed| {
        let mut rng = Rng::new(seed);
        let (_, base) = rng.pick(fixtures::all());
        mutate::mutate(&mut rng, base, 6)
    });
}

/// A fixture with dictionary tokens (tags, attributes, entities, CSS) dropped
/// in at random places.
#[test]
fn dictionary_splices() {
    run::run("dictionary_splices", |seed| {
        let mut rng = Rng::new(seed);
        let (_, base) = rng.pick(fixtures::all());
        let count = rng.between(3, 24);
        mutate::splice(&mut rng, base, count)
    });
}

/// Every fixture cut short, as a truncated download is: all offsets of a
/// small one, a few of a large one. The case seed is `fixture << 32 | offset`.
#[test]
fn truncated_fixtures() {
    let mut seeds = Vec::new();
    let mut rng = Rng::new(rng::hash("truncated_fixtures"));
    for (index, (_, html)) in fixtures::all().iter().enumerate() {
        let offsets: Vec<usize> = if html.len() <= EXHAUSTIVE_BYTES {
            (0..=html.len()).collect()
        } else {
            (0..OFFSETS_PER_LARGE_FIXTURE)
                .map(|_| rng.below(html.len()))
                .collect()
        };
        seeds.extend(
            offsets
                .into_iter()
                .map(|offset| (index as u64) << 32 | offset as u64),
        );
    }
    run::run_seeds("truncated_fixtures", seeds, |seed| {
        let (_, html) = &fixtures::all()[(seed >> 32) as usize % fixtures::all().len()];
        mutate::truncated(html, (seed & 0xFFFF_FFFF) as usize)
    });
}

/// Nested tables, divs, formatting elements; to, and far past, the depth limits.
#[test]
fn deep_nesting() {
    run::run("deep_nesting", |seed| {
        generate::deep_nesting(&mut Rng::new(seed))
    });
}

/// Huge, negative and malformed `colspan`/`rowspan`/`width`, wide tables, more
/// cells than the node limit.
#[test]
fn table_spans() {
    run::run("table_spans", |seed| generate::spans(&mut Rng::new(seed)));
}

/// Megabyte attribute values, tag names and text; ten thousand attributes.
#[test]
fn giant_values() {
    run::run("giant_values", |seed| {
        generate::giant_values(&mut Rng::new(seed))
    });
}

/// Hostile style sheets and `style=` attributes over a page that reaches
/// tables, floats, inline blocks, images and lists.
#[test]
fn css_garbage() {
    run::run("css_garbage", |seed| {
        generate::css_garbage(&mut Rng::new(seed))
    });
}

/// Random characters, entities, tags and control codes.
#[test]
fn text_soup() {
    run::run("text_soup", |seed| generate::text_soup(&mut Rng::new(seed)));
}

/// A generated page, or a generated page that a mutation then damages.
#[test]
fn generated_then_mutated() {
    run::run("generated_then_mutated", |seed| {
        let mut rng = Rng::new(seed);
        let page = generate::any(&mut rng);
        if rng.one_in(2) {
            mutate::mutate(&mut rng, &page, 4)
        } else {
            page
        }
    });
}
