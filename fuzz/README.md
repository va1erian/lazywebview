# Fuzz targets

Long-running `cargo fuzz` targets for the engine; the seeded tests that run
in CI live in `crates/lazywebview/tests/fuzz`. This directory is its own
workspace, so CI and `lw.py size` never build it. Needs a nightly toolchain
and `cargo install cargo-fuzz`.

    cd fuzz
    cargo +nightly fuzz run render -- -max_total_time=60 -rss_limit_mb=2048

Targets: `render` (the whole pipeline and the display list's invariants),
`html_parse`, `css_parse`. Seed a run with the micro-fixtures:
`cargo +nightly fuzz run render corpus/render ../corpus/micro` (libFuzzer
writes what it finds into the first directory, so list `corpus/render` first). A crash is saved to
`fuzz/artifacts/`; to turn it into a regression, reduce it to a micro-fixture.
On Windows the AddressSanitizer runtime (`clang_rt.asan_dynamic-x86_64.dll`,
in the MSVC `bin/Hostx64/x64` directory) must be on `PATH`, or the target dies
with `STATUS_DLL_NOT_FOUND`; `--sanitizer none` also works, without ASan.
