# AGENTS.md

Guidance for AI agents working in this repository. [PLAN.md](PLAN.md) says
what is being built and which item is yours; this file holds what every change
needs: the values, the performance rules, how to verify, and what CI enforces.

The code standards are [LazyOS's](https://github.com/va1erian/lazyos)
(its `AGENTS.md` and the "Code standards" section of its `README.md`), applied
to an HTML engine. Where this file is silent, that one decides.

## Core values

1. **Security first.** A mail is written by a stranger. Treat every byte of
   HTML and CSS as hostile: validate lengths and ranges, use checked or
   saturating arithmetic on any size that comes from the page, bound every
   resource (nesting depth, node count, style-sheet size, spans, image
   dimensions; the limits live in one `limits.rs`), and **never panic on
   untrusted input** (the hosts ship `panic = "abort"`). The engine opens no
   file and no socket; a host fetches only through its `ImageFetcher` and
   refuses `file:`, UNC and other local schemes. `lazywebview` is
   `#![forbid(unsafe_code)]`; elsewhere every `unsafe` block is minimal and
   has a `// SAFETY:` comment stating the invariant it relies on.
2. **The display list is the fabric.** The engine names no toolkit,
   rasteriser, font or image library; hosts replay the list and answer the
   `Host` trait. Nothing crosses that boundary any other way. The public
   contract (`host.rs`, `display_list.rs`, `geom.rs`, `dump.rs`) and the
   interfaces between engine modules are frozen after P0: changing one needs a
   PLAN.md edit in the same PR and a note to whoever depends on it.
3. **Performance is a feature.** See the next section. A change that makes
   layout, paint or scrolling slower, or the binary bigger, is a regression
   even if it is correct.
4. **Evidence over assertion.** Layout is verified against Chrome's geometry,
   drawing by reading real pixels, size and speed by the gates. Do not claim a
   change works from source, or from a green score on the wrong fixture.
   Prefer the existing harness so results compare across runs.
5. **Small, readable, one way to do it.** Small single-purpose functions,
   descriptive names, types that make invalid states unrepresentable, comments
   that explain *why* (a browser quirk being matched, an invariant, a spec
   section), files under 500 lines. Match the style of the surrounding code.
   Prefer deleting code to adding it; no dead code, no speculative
   abstraction. One harness (`tools/lw.py`), one dump format, one place for
   limits.
6. **Chrome is the oracle, not the spec.** When they disagree, match Chrome
   and say so in a comment naming the fixture.

## Performance

Speed and size are checked, not assumed.

- **Budgets** (PLAN.md): the engine adds ≤ 2 MiB to a release binary
  (`lw.py size`); a mail renders in ≤ 100 ms (`lw.py bench`); a scroll frame
  replays in ≤ 4 ms.
- **No quadratic or exponential layout.** Intrinsic sizes are memoised per
  box and a table cell is laid out at most once per distinct available width.
  `table-nested-deep` and `m11` (tables 18 deep) are the tripwires; `lw.py run`
  kills a render after 20 s.
- **Hot paths allocate nothing per node.** No cloning of strings or styles in
  cascade, layout or paint; no re-measuring text that was measured; arenas
  and indices over `Rc` and `Box` trees.
- **The UI thread does no layout, decoding or I/O.** A host renders on a
  worker and hands over a finished list; the UI thread only replays it.
- **Do not push a clip on a hot paint path.** The painter emits a clip only
  where the page needs one. Replay only the visible band
  (`DisplayList::visible`).
- **Pay for what you use.** The `dump` feature and anything else for tests
  compiles out of a shipping build. Adding or upgrading a dependency needs its
  `lw.py size` delta in the PR; no dependency of `lazywebview` may pull in a
  UI, graphics, font or image crate.
- **Measure.** After touching layout or paint, run `lw.py bench` and say the
  numbers in the PR. If a change trades speed for simplicity, say so.

## The verification loop

Everything goes through one script (Python 3; Pillow and numpy for pixels):

```bash
python -I -X utf8 tools/lw.py diff table-percent-columns   # where one fixture first goes wrong
python -I -X utf8 tools/lw.py score table-                 # scores for a group of fixtures
python -I -X utf8 tools/lw.py score --check                # the ratchet: nothing may regress
python -I -X utf8 tools/lw.py score --update               # record improved scores (commit scoreboard.json)
python -I -X utf8 tools/lw.py size                         # engine bytes vs the 2 MiB budget
python -I -X utf8 tools/lw.py bench                        # render time per fixture vs 100 ms
python -I -X utf8 tools/lw.py view m07 --y 800             # reference | ours | difference, as a PNG
```

A fixture is scored in layers — `dom`, `style`, `layout`, `text`, and, in real
mode, `pixel` and `ink` — each the fraction of Chrome's nodes (or pixels) we match ([docs/DUMP.md](docs/DUMP.md)).
Read them left to right: a layer means nothing until the one before it is
near 1. `diff` lists, per layer, the first misses **whose parent is right**:
that is where a bug starts; the misses below it usually follow from it.

Every fixture is rendered at two widths, **800** and **480** (below the
breakpoint most mobile mail styles use), in two text modes:

- **fixed** — Chrome is given `LwFixed`, a font in which every code point is a
  1em square (ascent 0.8, descent 0.2), and `lwv` measures text the same way.
  Geometry is exact arithmetic on any OS. This is where correctness is
  proven; tolerance 0.5 px.
- **real** — system fonts through the host (DirectWrite). Windows only,
  tolerance 2 px, judged mostly by pixels (`ink` first: `pixel` counts white
  page area).

Fixtures:

- `corpus/micro/*.html` — small, one feature each, committed with their Chrome
  references (`corpus/micro/ref/`). CI runs these. Named after the track that
  owns the feature: `parse-`, `css-`, `block-`, `inline-`, `table-`, `paint-`.
- `m01`..`m14` — real mail, **private**: `private/` of the main checkout,
  never committed, read from there by every worktree. Without it you still
  have the micro-fixtures.

Adding a micro-fixture: write the HTML, run `lw.py ref NAME`, **look at the
PNG it wrote** to check it shows what you meant, commit both. `ref` needs
Chrome and `tools/fonts/LwFixed.ttf`, which is generated, not committed:
`python -I tools/makefont.py path/to/Ahem.ttf` (Ahem is in
web-platform-tests, `fonts/Ahem.ttf`). For `<img>` use the placeholder
`data:` URL from an existing fixture; never a URL.

Verify visual work by looking at it: `lw.py view` writes a PNG; Read it.

## Project conventions

- **Never touch the network from a fixture or a test.** Mail images carry
  per-recipient tracking tokens. `tools/extract.py` makes fixtures hermetic
  and the reference browsers run with the network cut; keep it that way.
- **Never commit or publish anything from `private/`**, including screenshots
  of mail and text quoted from one. Reduce a mail bug to a micro-fixture with
  made-up content; refer to mails as `m07`.
- **Every fix comes with the micro-fixture that fails without it.** The mail
  corpus cannot guard CI.
- **Parsers and layout ship with tests of both kinds**, as LazyOS asks of
  kernel components: correctness tests (unit tests and micro-fixtures: normal
  input, edge cases, known-bad input) and stress tests (the seeded mutation
  tests behind the `fuzz` feature, deep nesting, huge spans). New parsing or
  layout code is not done until both exist.
- **No bare `unwrap`/`expect`**, and no indexing or slicing with a value
  derived from input; the workspace lints deny the first two. Malformed HTML
  and CSS are normal input, not errors.
- **Keep source files under 500 lines** (`tools/check_file_length.py`, empty
  allowlist); split by responsibility along a real seam.
- **Stay in your module.** PLAN.md names the files each item owns. If your
  item is blocked on another track's module, do not patch it: write the
  failing micro-fixture, name the item it belongs to in your PR, and move on.
- **Ratchets only go up.** `scoreboard.json` records the best score of every
  fixture; `score --update` never lowers an entry and `score --check` fails
  on any regression. Never loosen a tolerance, skip a fixture or `#[ignore]`
  a test to get green; fix the cause.
- Toolchain: the latest stable Rust, pinned in `rust-toolchain.toml`; edition
  2024. `rust-version` in `Cargo.toml` stays at what consumers build with
  (LazyOS pins a nightly), so do not use a feature newer than it.

## Before you push: run the CI basics (required)

Run these **before every push**, not after the first red run:

```bash
cargo fmt --all -- --check                        # `cargo fmt --all` fixes it
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --features fuzz -- -D warnings
cargo test --workspace
cargo test --workspace --features fuzz            # the seeded mutation tests
python -I tools/check_file_length.py
python -I -X utf8 tools/lw.py score --check --modes fixed
python -I -X utf8 tools/lw.py size
python -I -X utf8 tools/lw.py bench
```

Tests build at `opt-level = 1` (`[profile.test]`): the stress and fuzz tests
lay out multi-megabyte pages, and debug assertions and overflow checks stay on.
`LW_FUZZ_ITERS=N` makes the fuzz run longer.

**Real mode opens windows.** `lwv --mode real` draws in a window on the
desktop, so it needs an awake, unlocked Windows desktop, and it takes over
that desktop while it runs. Agents use `--modes fixed` (as above) unless the
task says to run real mode; the default on Windows is both, which is why the
flag is spelled out. `lw.py ref` is safe: Chrome runs headless.

All green, or the PR says exactly which one is not and why. If a check cannot
run in your environment, say which instead of leaving it for CI to find. If
you raised scores, run `score --update` and commit `scoreboard.json` in the
same PR.

**When your ticket is merged**, remove what it left behind: the worktree
(`git worktree remove PATH`, from the main checkout) and its target directory
(`cargo clean --target-dir $CARGO_TARGET_DIR`, then delete the empty folder).
A full engine build is gigabytes; a dozen stale ones fill a disk.

## Pre-PR review (required)

Before opening or finalising a pull request, run a thorough review of the
branch with the **`/code-review` skill** (pass `--fix` or fix the findings
yourself). An agent without that skill uses the equivalent: a review in a
fresh context that did not write the change, given the diff and not your
conclusions. Do not skip this because the change is small or the tests pass.

1. Run it when the work is committed and the CI basics are green.
2. Scope: correctness, security (hostile input, bounds, arithmetic, `unsafe`
   soundness in the hosts), both kinds of tests, the conventions above, and
   visual verification for anything that draws.
3. **Parsers, layout, paint and the hosts' drawing code get the stronger
   review**: `/code-review high`, run again after fixing until a pass finds
   nothing real. Give the reviewer the risks to attack: unbounded recursion or
   allocation on nested input, integer and float overflow on sizes from the
   page, quadratic behaviour, off-by-one clips, unbalanced clip pushes,
   stride and format assumptions in image code, a panic on any input.
4. Fix every real finding, or say in the PR why one was declined.
5. In the PR description: your item's acceptance line from PLAN.md and the
   numbers you got, which review ran and what it changed, which checks you
   ran locally, and what you did not do.

## Working in a swarm

- One item, one branch, one worktree (`git worktree add`). On Windows keep
  `target/` short: `CARGO_TARGET_DIR=E:/t/<branch>`.
- `scoreboard.json` is the one file everyone edits. On a conflict, merge main
  and re-run `score --update`; it keeps the higher score of each entry.
- Keep PRs focused: one item, one phase per commit, a message that says why.
  If a plan item turns out wrong, fix PLAN.md in the same commit.
