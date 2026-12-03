# lazywebview — plan

A small, script-less HTML/CSS engine for email, and its win32ui host.
[AGENTS.md](AGENTS.md) is how to work here (LazyOS's code standards); this
file is what gets built, in what order, and how each piece proves it is done.

## Goal

| Priority | Target | How it is checked |
|---|---|---|
| Decoupled | The engine emits a display list and names no toolkit, rasteriser, font or image library. win32ui, xui and anything else replay it. | `crates/lazywebview` has no dependency on a UI or graphics crate (CI: `cargo tree`). |
| Small | The engine adds **≤ 2 MiB** to a release binary built with esMail's profile. The win32ui host is budgeted separately at ≤ 300 KiB on top of win32ui itself. | `lw.py size` |
| Fast | A mail goes from HTML to display list in **≤ 100 ms** (opt-level 3, one core); first paint in esMail well under 1 s; scrolling replays the list at display rate with no re-layout. | `lw.py bench`, host frame timer |
| Correct | Renders real HTML mail like Chrome does. | `lw.py score` against Chrome's DOM, computed style, geometry and pixels |
| Static | No scripting, no animation or transitions, no forms beyond drawing them, no `:hover` restyle. | — |

"Better than Blitz" has two measured baselines: `esmail-win32.exe` with Blitz
is **12,569,600 bytes** (release, same profile, 2026-12-03), and Blitz needed a
vendored `blitz-dom` with three table-layout patches to render mail correctly,
plus a rebuild of the whole document on resize because it does not restyle
tables across a `@media` breakpoint. Each is a micro-fixture here
(`table-percent-columns`, `table-min-content-wins`,
`table-cell-display-block`, `css-media-queries`). Its fourth patch is a
security rule this engine keeps by construction: nothing in a page can make
the engine or a host read a local file or a UNC path (see "Hostile input").

## What the corpus says

Fourteen real mails (private; `lw.py extract` turns them into fixtures
`m01`..`m14`). Their markup decides the scope:

- **Tables are the layout system**: 516 tables, 708 cells, nested up to **18
  deep** (`m11`); 6 of 14 mails have no doctype, so **quirks mode** is not
  optional.
- `display`: block 142, inline-block 110, none 47, inline-table 13, a handful
  of `table-*`. **No flex, no grid.** `float` 9 times, `position` 3 times.
- Presentational attributes everywhere: `width` 634, `cellpadding`/`cellspacing`
  ~490 each, `align` 408, `border` 396, `height` 181, `valign` 175,
  `bgcolor` 162.
- Most-used properties: `width`, `font-size`, `color`, `margin`, `line-height`,
  `padding`, `text-align`, `display`, `background-color`, `height`,
  `font-family`, `vertical-align`, `max-width`, `text-decoration`,
  `font-weight`, `border`, `border-radius` (149), `background` (122),
  `border-collapse` (120), `min-width`, `box-sizing`, `text-transform`,
  `word-break`.
- 30 `@media` rules (mobile stacking), 4 `@font-face`, 11 `:hover`, 12 `:not`.
  The breakpoints: `max-width: 480px` (9 rules, the commonest), 600–645 (9),
  768 and up (5). Hence the two reference widths, **800 and 480**.
- Every one of the 172 images is remote.

## Architecture

```
            html: &str                        Host (trait, implemented by the embedder)
                │                              ├ font(request) -> FontId
   ┌────────────▼─────────────┐                ├ font_metrics(font, size)
   │ html    tokenizer + tree │                ├ text_width(font, size, text)
   │ css     parser, selectors│                └ image_size(url)
   │ style   cascade, computed│◄── asks ───────────┘
   │ layout  block/inline/table
   │ paint   fragments -> list│
   └────────────┬─────────────┘
                ▼
        DisplayList  (rects, borders, text runs, images, tiles, gradients, clips; links)
                │ replayed by
   ┌────────────┴───────────┬───────────────────────┐
 win32ui-webview        xui widget (later)        anything else
 DirectWrite + Direct2D  `Canvas` + `TextShaper`
```

**The engine never shapes, rasterises or decodes.** The host measures text
with the text stack it will draw with, so a line that fits at layout fits at
paint, and the engine carries no font tables. The host reports image sizes and
keeps the pixels. This is the same split litehtml uses and it maps onto both
toolkits as they are today: win32ui has `TextSystem`/`Font::width` (usable off
the UI thread) and xui has `TextShaper`, and neither exposes glyph runs.

**Scrolling is replay, not tiles.** The display list is flat and in paint
order; `DisplayList::visible(top, bottom)` returns the slice a viewport needs
(a band index built once per layout). A frame is a few hundred Direct2D calls,
so there is no tile cache, no 48 MB budget and no engine round-trip while
scrolling.

**No opacity groups.** Neither canvas has layers; `opacity` is folded into each
colour's and image's alpha. Overlapping children of a translucent box blend
slightly differently from Chrome; accepted.

**Threading.** `render` is a plain function over `&str` and `&mut dyn Host`;
nothing in the engine is `!Send`. A host runs it on a worker and swaps the
finished list in. A late image size means another `render`; at ≤ 100 ms that is
cheaper than incremental layout and far simpler.

**Hostile input.** Mail is written by strangers. The engine never panics,
never recurses or allocates without a bound (nesting depth, node count, style
sheet size, table spans and image dimensions are clamped to limits in one
`limits.rs`), does arithmetic on sizes from the page with saturating or
checked operations, and has no code path that opens a file or a socket. A
host resolves only what its `ImageFetcher` is given and must refuse `file:`,
UNC and other local schemes. `lazywebview` is `#![forbid(unsafe_code)]`.

The contract types exist now in `crates/lazywebview/src/{host,display_list,
geom,dump}.rs`. They are a **draft until P0 freezes them**.

### Crates

| Crate | What | Depends on |
|---|---|---|
| `lazywebview` | the engine | std only, plus what P0's spikes admit |
| `win32ui-webview` | `Host` over DirectWrite, display-list painter over Direct2D, the `WebView` control | lazywebview, win32ui |
| `lwv` | harness CLI: `dump`, `bench` | lazywebview (`dump` feature) |
| `size-probe` | smallest consumer, for the size gate | lazywebview |
| *(later)* `xui-lazywebview` | the same host for xui, in the xui repository | lazywebview, xui-core |

### Engine modules (each a directory, files ≤ 500 lines)

| Module | Owns | Hands on |
|---|---|---|
| `html/` | tokenizer, tree builder (implied tags, table foster parenting, adoption-agency subset, quirks detection), entities | `dom::Document` |
| `dom/` | arena DOM: `NodeId(u32)`, tag atoms, attribute lists | — |
| `css/` | CSS Syntax tokenizer, declarations, values, shorthands, selectors, `@media`, `@font-face` (ignored), `@supports` | `Stylesheet` |
| `style/` | UA sheet (standards + quirks), presentational attributes, cascade, inheritance, computed values | `ComputedStyle` per element |
| `layout/` | box tree, block, inline, table, float, list, replaced; intrinsic sizes with memoisation | fragment tree |
| `paint/` | fragments → `DisplayList`, links, band index | `DisplayList` |
| `dump.rs` | the harness dump (`dump` feature) | JSON |

## CSS and HTML scope

**In** (the corpus needs it): block and inline formatting, margin collapsing,
`inline-block`, the full CSS 2.1 table model (auto and fixed layout,
`border-collapse`, spans, `<col>`, percentage and pixel columns, anonymous
table boxes, `display: table*` on any element, `display: block` cells),
`float`/`clear`, lists and markers, replaced elements (`<img>` with attribute
and CSS sizing, aspect ratio, `max-width: 100%`, `object-fit`), `box-sizing`,
min/max sizes, `overflow: hidden`, `visibility`, `opacity`, backgrounds
(colour, image, position, size, repeat, `linear-gradient`), borders (all
sides, solid/dashed/dotted/double), `border-radius`, text (`line-height`,
`vertical-align`, `text-align` incl. justify, `text-indent`, `letter-spacing`,
`word-spacing`, `text-transform`, `text-decoration`, `white-space`,
`word-break`, `overflow-wrap`), fonts (family lists, weight, style, size
keywords, `font` shorthand), units (px, pt, em, rem, %, vw/vh, `calc()` of
those), colours (named, hex, `rgb[a]`, `hsl[a]`), `!important`, `inherit`/
`initial`, `@media` on width / `screen` / `prefers-color-scheme`, selectors
(type, class, id, attribute, descendant/child/sibling combinators,
`:first-child`, `:last-child`, `:nth-child`, `:not`, `:link`), presentational
attributes (`width`, `height`, `align`, `valign`, `bgcolor`, `background`,
`border`, `cellpadding`, `cellspacing`, `<font>`, `<center>`, `nowrap`,
`hspace`/`vspace`, body `text`/`link`), quirks mode.

**Later, behind fixtures that need it** (absent from the corpus, common in
newer mail): single-line `display: flex`, `position: relative/absolute`,
`box-shadow`, `text-shadow`, `::before`/`::after`, bidi (`dir=rtl`),
`text-overflow`, CSS variables.

**Out**: scripting, animation, transitions, transforms, grid, multi-column,
forms as controls, SVG, `<video>`, web fonts (`@font-face` is parsed and
skipped), `:hover`/`:focus` restyle, printing, VML (inside conditional
comments, so already invisible).

## Budgets

| What | Budget | Gate |
|---|---|---|
| Engine in a release binary | 2,097,152 bytes | `lw.py size` exits 1 over |
| Any new dependency | its measured size delta stated in the PR | reviewer |
| HTML → display list, one mail | 100 ms at opt-level 3 | `lw.py bench` exits 1 over |
| Any fixture | finishes in 20 s even in a debug-ish build | `lw.py run` timeout (`table-nested-deep`, `m11`) |
| Scroll frame (replay of the visible band) | 4 ms | win32ui-webview bench (track W) |
| Panics, hangs | none, on any input (`panic = "abort"` kills the host) | seeded fuzz tests in CI (`--features fuzz`), `cargo fuzz` targets, track T |
| Source files | under 500 lines | `tools/check_file_length.py` |

## Phases

Work items are `ID — what — acceptance`. One agent owns one item; an item
names the files it may touch.

### P0 — foundation (one agent, serial; everything else waits on it)

- **P0-1 Dependency spikes.** For each candidate, link it into `size-probe`
  and record `lw.py size` in `docs/DECISIONS.md`: HTML (hand-written tokenizer
  + tree builder vs `html5ever`), CSS (hand-written vs `cssparser`), line
  breaking (`unicode-linebreak` vs a hand-written UAX #14 subset). Default
  expectation: hand-written for all three; a dependency is admitted only if
  its measured cost is under 150 KiB and it removes more risk than it adds.
  — *Decision table committed.*
- **P0-2 Internal interfaces.** `dom::Document`, `css::Stylesheet`,
  `style::ComputedStyle`, the layout entry points (`intrinsic_widths(box)`,
  `layout(box, containing_width) -> Fragment`) and the fragment tree, as
  compiling types with `todo`-free stubs, so tracks A–D can build against
  them. Also `limits.rs` (see "Hostile input"). — *`cargo build --workspace`
  green.*
- **P0-3 Freeze the public contract.** Review `Host`, `DisplayList`, `Item`,
  `dump` against both toolkits (the survey notes are in `docs/HOSTS.md`);
  implement `DisplayList::visible`. After this, a change to these files needs
  a PLAN.md edit in the same PR. — *`lwv dump` writes a dump for the
  trivial page `<p>x`.*
- **P0-4 CI.** GitHub Actions on Windows and Linux running the "Before you
  push" list of AGENTS.md: fmt, clippy, tests, file length,
  `lw.py score --check` on the micro-fixtures (references are committed; no
  browser needed), `lw.py size`, `lw.py bench`. Also one job that builds
  `lazywebview` with LazyOS's pinned toolchain (`nightly-2026-09-25` today):
  development uses the latest stable (1.100.1, `rust-toolchain.toml`) but the
  crate's `rust-version` stays at what its consumers pin. — *Green on both.*

### P1 — parallel tracks

Each track has one layer of the scoreboard to itself, so its progress is
visible while the others are unfinished.

| Track | Module(s) | Depends on | Done when (`lw.py score`, fixed mode, both widths) |
|---|---|---|---|
| **A** HTML parser | `html/`, `dom/` | P0 | `dom` = 1.000 on every micro-fixture and mail |
| **B** CSS + cascade | `css/`, `style/` | P0; A for full runs | `style` ≥ 0.995 everywhere; every miss explained in the PR |
| **C1** Box tree, block, replaced | `layout/{tree,block,replaced}` | P0; B | `layout` = 1.000 on `block-*`, `inline-images` |
| **C2** Inline + text | `layout/inline/` | C1's entry points | `text` = 1.000 on `inline-*`; `layout` = 1.000 on `inline-*` |
| **C3** Tables | `layout/table/` | C1's entry points | `layout` = 1.000 on `table-*`; `table-nested-deep` under 5 ms |
| **C4** Floats, lists | `layout/{float,list}` | C1, C2 | `layout` = 1.000 on `block-float`, `block-lists` |
| **D** Paint | `paint/` | fragment tree (P0) | display-list snapshots for `paint-*` reviewed and committed; `visible()` property test |
| **W** win32ui host | `crates/win32ui-webview` | P0-3 only | see below |
| **T** Tooling | `tools/`, `corpus/micro/`, fuzz | — | see below |

Notes per track:

- **A** — Spec order matters more than cleverness: tokenizer states, then
  insertion modes, with `in table` / `in row` / `in cell` and foster parenting
  first because mail is tables. `parse-*` fixtures are the unit tests; Chrome's
  DOM for all 14 mails is the acceptance. No `<script>` states, no
  `document.write`. Detect all three modes from the doctype: no-quirks,
  quirks, and **limited-quirks** (XHTML 1.0 Transitional, the usual mail
  doctype); the reference dump carries `quirks` and the doctype's name and
  identifiers.
- **B** — Order: tokenizer → declarations and shorthand expansion → selector
  matching with rules bucketed by id/class/tag (mail has few rules and
  thousands of inline `style=`; parse inline declarations straight into the
  cascade) → presentational attributes as author-level zero-specificity rules
  → UA sheet matching Chrome's (including the quirks sheet: tables do not
  inherit `font-size`/`color`/`line-height` etc. in quirks mode) → computed
  values. Can run on Chrome-correct DOMs only once A lands; until then work
  from `css-*` fixtures and unit tests.
- **C1** — Margin collapsing, auto margins, `box-sizing`, min/max, percentage
  resolution, replaced-element sizing. Owns the shared contract every
  formatting context implements, including **intrinsic-size memoisation**:
  each box caches min-/max-content width, and a table cell is laid out at
  most once per distinct available width. This is the rule that keeps 18-deep
  tables linear; litehtml went exponential here and needed a patch.
- **C2** — White-space collapsing, line breaking (UAX #14 per P0-1), line box
  height and baseline alignment, `vertical-align`, `text-align`, inline-block
  and inline images as atomic inlines, the line-height quirk that both
  quirks and limited-quirks mode apply (an image alone in a cell gets no
  strut, which is what keeps sliced-image mails gapless). In
  fixed mode Chrome's line boxes are exact arithmetic (every code point is
  1em), so `text` can reach 1.000 on the micro-fixtures. Measured on the
  references: 1,772 of 1,855 line widths are whole ems; 56 of the rest are
  justified lines (exact too, once justification is implemented) and about
  27 (1.5%) are emoji or symbols Chrome takes from a system font regardless.
  Those stay as known misses, which is why P2's bar for `text` is 0.97.
- **C3** — CSS 2.1 §17 plus what browsers actually do (the HTML spec's table
  model, and "CSS Tables 3" where 2.1 is silent): anonymous box generation,
  column width distribution with percentages/pixels/auto, `width` as a
  minimum against min-content, spans, row heights and `height` on cells and
  rows, `border-collapse` conflict resolution, `display: block` on cells.
- **D** — Emit a clip only where the page needs one (`overflow: hidden`,
  rounded images): a clip per box makes every frame several times dearer, as
  LazyOS found. Painting order (CSS 2.1 appendix E, without z-index), background
  positioning/tiling, border geometry with radii, text decorations as rects,
  clips, opacity folding, link rectangles, the band index. Tested by snapshot
  of `lwv dump --list` text, reviewed by eye once per fixture.
- **W** — Starts the day P0-3 lands, against hand-built display lists:
  1. `Host` over win32ui's `TextSystem` (font matching like Chrome on Windows:
     default `Times New Roman` 16 px, `sans-serif` → Arial, `monospace` →
     Consolas 13 px, `Helvetica` → Arial), which makes `lwv --mode real` work.
  2. Painter: `Item` → `D2dCanvas`. Needs in win32ui (PRs there, listed in
     `docs/HOSTS.md`): text with alpha, drawing at a baseline origin,
     letter-spacing, an offscreen render target for headless PNGs.
  3. `lwv dump --png` through the painter, so the `pixel` layer lights up.
  4. `WebView<M>` control with the API esMail's reader already calls: `new`,
     `load`, `set_image_fetcher`, `set_background`, `is_ready`, `invalidate`,
     `LinkClicked`; wheel/keyboard scrolling and a scrollbar; hand cursor on
     links; selection and Ctrl+C; WIC image decoding with a byte-budgeted
     cache; a worker thread for `render`.
  — *Done when `pixel` ≥ 0.98 on the micro-fixtures in real mode, a scroll
  frame replays in ≤ 4 ms on `m02`, and the `view` example opens every mail.*
- **T** — Owns the harness. Fuzzing the LazyOS way: a `fuzz` cargo feature
  with seeded, deterministic mutation tests that run in `cargo test` on CI
  (HTML tokenizer and tree builder, CSS parser, whole `render`, seeded with
  the fixtures), plus `cargo fuzz` targets for long local runs: no panic, no
  hang, no unbounded allocation.
  New micro-fixtures on request from other tracks. Per-phase timings in
  `lwv bench` (parse/style/layout/paint) once those phases exist. Optional,
  with the owner's approval: `lw.py snapshot-images` to fetch the corpus's
  real images once into `private/` so image-heavy mails are tested with real
  sizes. Today every remote image in a mail fixture is a *loaded* 1×1
  placeholder. The state esMail actually starts in, images not loaded at all
  (`image_size` returns `None`: alt text, or a box from the attributes), is
  covered by `inline-images-unloaded` and needs more fixtures from track C1.

### P2 — convergence on real mail (parallel, one agent per 2–3 mails)

Loop per mail: `lw.py diff mNN` → take the first layout miss whose parent is
right → **reduce it to a micro-fixture** (commit it with its reference) → fix
in the owning module → `lw.py score --check`. No fix lands without the
micro-fixture; the mail corpus is private and cannot guard CI.

*Done when, for all 14 mails at both widths: fixed mode `layout` ≥ 0.99 and
`text` ≥ 0.97; real mode `layout` ≥ 0.95 and `pixel` ≥ 0.97; every remaining
miss is listed in `docs/KNOWN.md` with its cause.*

### P3 — esMail integration

- Replace `blitz-view-d2d` with `win32ui-webview` in `esmail-win32` behind the
  unchanged view API; keep Blitz selectable for one release for A/B.
- Measure `esmail-win32.exe` before/after. Starting point 12.57 MB; the
  result should be the same binary without Blitz, Stylo, Taffy, Parley and
  vello_cpu plus at most 2.3 MiB (unmeasured until a build without Blitz
  exists; P3's first step is that measurement). Delete `vendor/blitz-dom`.
- Feed lazywebview the DOM-ready HTML esMail's sanitiser produces; consider
  sharing its tokenizer to drop `html5ever`/`ammonia` later (separate decision).
- xui: `xui-lazywebview`, replaying onto `Canvas`; replaces `xui-blitz` and
  `xui-litehtml` on LazyOS, where the text host is xui-canvas's shaper.

## Dependency graph

```
P0 ──┬─ A ──┐
     ├─ B ──┼─ C1 ─┬─ C2 ─┬─ C4 ─┐
     │      │      └─ C3 ─┘      ├─ P2 ─ P3
     ├─ D ──┴────────────────────┤
     ├─ W ───────────────────────┘
     └─ T (continuous)
```

Seven agents can run from the end of P0 (A, B, C1, D, W, T, and C3 against
C1's stubs); C2 and C4 join when C1's entry points are real.

## Risks

- **Table layout is where every small engine fails.** Mitigation: it is its
  own track with the most micro-fixtures, and Chrome's geometry is the oracle
  rather than the spec text.
- **Hand-written HTML parsing drifts from the spec.** Mitigation: the `dom`
  layer compares the whole tree with Chrome on every fixture; P0-1 keeps
  `html5ever` as the measured fallback.
- **Host text ≠ Chrome text in real mode.** Line breaks can differ by a word
  when DirectWrite and HarfBuzz disagree by a fraction of a pixel. Mitigation:
  correctness is proven in fixed mode; real mode has a looser tolerance and is
  judged by pixels.
- **win32ui lacks a few drawing features** (text alpha, letter-spacing,
  offscreen target). They are small upstream PRs but they are in another
  repository; track W owns getting them merged.
- **Folded opacity and no bidi** are visible approximations. Both are listed
  in "Later"; neither appears in the corpus beyond `direction: ltr`.
