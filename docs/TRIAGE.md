# Mail triage (I4)

**Status (G4):** rows 1, 5, 7 and 9 are fixed, and so are 12b (`keep-all`)
and 12a (the Arabic text moved to the real-only fixture `parse-entities-bidi`).
Row 2 is fixed too (`inline-box-around-block` and its empty-block cases, L2).
Each was checked against the scoreboard: the fixtures of rows 1, 5, 7, 9 and
`parse-entities-nonlatin` score layout 1.000 (row 9's text 0.889 is the
ellipsis rectangle below). Rows 3, 4, 6, 10 and 11 were
open (`docs/KNOWN.md`); their fixtures all score 1.000 now (checked in L2). Row 8: floats are wired, but m11 still scores layout
0.774 / text 0.273, so it has not been re-triaged. m03 is 1.000 / 1.000 now.
Rows keep their original text below; the first column of the table says which
are fixed.

Where the mails that still score far from 1 in fixed mode go wrong. Each root
cause is reduced to a micro-fixture that fails today. The Chrome and
lazywebview values below come from those fixtures, not from the mails. Mails
are named `m01`..`m14` only (`private/` stays private).

Baseline, fixed mode, layout / text at 800 px (480 px is the same unless
noted): m03 0.180 / 0.206 (480: 1.000 / 0.941), m11 0.774 / 0.273,
m06 0.792 / 0.772 (style 0.976), m01 0.880 / 0.767, m14 0.915 / 1.000.

Shares are rough. A miss that only moved because of an earlier miss is
counted against that earlier cause, by the size of the shift it inherits
(+24 px in m03, +147 in m11, +27 in m06 at 480, +3 in m06 and +9 in m01).

## Root causes

| # | Fixture | Module | Cause | Chrome vs ours (fixture) | Mails (share of misses) | Suggested fix |
|---|---|---|---|---|---|---|
| 1 (fixed) | `inline-break-space-before-punctuation` | `layout/inline` (`breaks.rs`) | A space followed by `:` `;` `!` `?` `)` `/` `,` is not a break opportunity for us. UAX #14 forbids a break before those classes even after a space (LB13, LB16), but Chrome always allows a break after a run of spaces. | `aaaa bbbbb : dd` at 160 px: Chrome's lines are 160 + 64 (`aaaa bbbbb` / `: dd`); ours are 64 + 160. A justified paragraph comes out 80 tall in Chrome and 96 for us. | m03: about all of it at both widths. One extra line in a list item moves everything below by 24 px. | In `opportunities`, return `Allowed` at the first non-space character after a run of U+0020 (or a tab) whatever UAX #14 says. Keep NBSP as it is (`&nbsp;:` must still not break; the fixture checks this). |
| 2 (fixed) | `inline-box-around-block` | `layout/tree` (`build/anonymous.rs`), `layout/block` (`flow.rs`) | An inline (`<a>`, `<strong>`) that holds a block-level child (`<img style="display:block">`, `<div>`, `<center>`) gets only an empty strut piece. Chrome's box for that inline covers the block part. Empty inlines on the line before the block get 16 px for us; Chrome makes them zero-height. | `<a><img block 120×40></a>` in a 300 px centred div: Chrome `[8,8,300,40]`, ours `[158,8,0,16]`. An inline holding text and a div: Chrome `[8,166,300,48]`, ours `[8,166,176,48]`. Empty `<a></a>` before it: Chrome `[158,132,0,0]`, ours `[158,132,0,16]`. | m14: all of it (10 of 11 misses at 800, all 10 at 480). m06: about 20% (23 links and bolds). m01: about 17% (2 links, 4 empty links). | Treat block-in-inline as CSS 2.1 §9.2.1.1 says, and as LayoutNG does. The inline gets a box fragment that spans the anonymous block around its block children, which is the containing block's width by the blocks' height. Its line pieces that hold nothing get zero height at the top of that block, not a strut. |
| 3 | `inline-br-line-height-limited-quirks`, `inline-br-line-height-quirks` | `layout/inline` (`line_box.rs`) | In quirks and limited-quirks mode, a `<br>` that ends a line whose content all sits in child inlines (`<span>…</span> <br>`, `<a>…</a><br>`) gives its box no metrics in Chrome. Its rect is 0×0 at the baseline and it adds no strut. We always give the br's box metrics (`Kind::Break` → `ensure_metrics`), which adds 2–6 px to each such line. A br alone on its line keeps its height in Chrome. | Limited quirks: `</span> <br>` gives Chrome `[262.5,81,0,0]`, ours `[262.5,72,0,14]`. A line of 11 px text ending in a 14 px br is 11 tall in Chrome and 14 for us, so the div is 114 for Chrome and 120 for us. Quirks: the div is 75 for Chrome and 78 for us. | m01: about 80% (+9 px at the foot, every box after it). m06: about 30% (+3 px from its footer down). m14: 1 node (a br in a heading). | In `line_box.rs`, let a `Break` ensure its box's metrics under the quirk only when the line already has text directly in that box, or nothing else is on the line. When the line's content all sits in child inlines, leave the box without metrics, so its fragment is zero-height at the baseline. The two fixtures pin both modes. |
| 4 | `inline-rtl-inline-blocks` | `layout/inline` (`placer.rs`) and `style` (no `direction`) | `dir="rtl"` on a cell or div holding `dir="ltr"` inline-blocks (the "reverse the columns on desktop" trick) is ignored. Chrome lays the line out right to left, so the first block ends up on the right. PLAN.md used to say there is no rtl in the corpus; m06 has this. | 2×200 px inline-blocks in a 400 px `dir=rtl` div: Chrome puts the first at x=208 and the second at x=8; ours are the other way round. Spaced inline-blocks start from the right edge in Chrome (348, 272, 196) and from the left for us. | m06: about 30% at 800 (two 380 px columns and everything in them swap sides). | Compute `direction` (property and `dir` attribute). On an RTL line, place atomic inlines and LTR runs in reverse visual order and resolve `start` to the right. Reordering whole items is enough here; full bidi can stay in "Later". |
| 5 (fixed) | `inline-atomic-nbsp-breaks` | `layout/inline` (`breaks.rs` / `wrap.rs`) | Between an atomic inline (inline-block, image) and an adjacent NBSP, Chrome has a break opportunity and we have none. So `link&nbsp;\|&nbsp;link` rows break after `\|` instead (leaving the NBSP on the next line), or overflow. | 200 px centred row of inline-blocks: Chrome keeps `&nbsp;\|&nbsp;` together on line 1 (`[116,8,48,16]`); ours splits it into `[124,8,32,16]` + `[12,24,16,16]`, so the first line is 8 px off-centre. A 190 px image followed by `&nbsp;bb`: Chrome wraps (div 35 tall), ours overflows (19). | m06: about 8% at 800 and about 45% at 480 (one extra 27 px line moves the footer). | Give atomic inlines a break opportunity on both sides even next to NBSP (Blink breaks around U+FFFC this way), while keeping NBSP between two text runs unbreakable. |
| 6 | `css-img-align-values` | `style` (`hints.rs`, `convert.rs`, `computed.rs`), `layout/inline` (`line_box.rs`) | `<img align=center>` and `<img align=middle>` compute to `-webkit-baseline-middle` in Chrome. We map `center` to `middle`, and `convert.rs` folds `-webkit-baseline-middle` into `middle`. The geometry differs too: baseline-middle centres the image on the baseline, not on baseline + x-height/2. | Style: `vertical-align` is `-webkit-baseline-middle` in Chrome and `middle` for us (2 of 8 divs). Layout: a 70 px image with text, `Lorem` at y=30 in Chrome, 36.41 for us. | m06: all 15 style misses and about 8% of layout (a row of 9 icon links 6.41 px low). | Map `center` to `WebkitBaselineMiddle` too (`hints.rs` already maps `middle`), add a `VerticalAlign::BaselineMiddle` computed value that the dump reports as `-webkit-baseline-middle`, and align the box's vertical midpoint with the parent baseline in `line_box.rs`. |
| 7 (fixed) | `inline-combining-marks` | **harness**: `crates/lwv` fixed-mode measurer (`zero_width`) | Combining marks (U+0300–036F and the other Mn/Me ranges) advance 1em for `lwv`. HarfBuzz in Chrome gives them no advance in LwFixed, whether they compose (é) or not (q́, ộ). Real mode already agrees. | `lore&#x301;m ipsu&#x308;m dolor sit` at 160 px: Chrome's lines are 80 / 80 / 144, ours 96 / 96 / 144. `loq&#x301;m …` is 2 lines in Chrome and 3 for us. | m01: 1 text node (an accented word in a heading wraps one word early). It also explains the `combining:` line of `parse-entities-nonlatin`. | Add the combining-mark ranges to `zero_width` in `crates/lwv/src/main.rs`, and say so in `docs/DUMP.md` ("every code point advances 1em except…"). The engine itself is not wrong here. |
| 8 (floats wired; recheck) | (floats; owned by the floats track) | `layout/float` | m11: four `<table align=left style="float:left">` social icons in a shrink-to-fit centred table: Chrome 256 wide in one row, ours 64 wide stacked (+147 px). | — | m11: all of it, at both widths. | Wiring floats (in progress elsewhere) should fix it; recheck m11 after that lands. |

### The four off micro-fixtures

| # | Fixture | Module | Cause | Chrome vs ours | Mails | Suggested fix |
|---|---|---|---|---|---|---|
| 9 (fixed) | `inline-long-url-word-break` | `layout/table` | `max-width` on a cell of an auto-layout table is ignored. Chrome caps the column at it. | `max-width:100px` cell: Chrome wraps the cell text into 10 lines of 48–96 px, ours 3 lines of up to 336. This is the whole layout loss (+112 px). | none (no mail puts `max-width` on a `td`) | Clamp the cell's min/max-content contribution by its `max-width` in `columns.rs`. (The second text miss, the ellipsis line, is a harness artefact: see below.) |
| 10 | `table-thead-tfoot-order` | `layout/table` | `caption-side: bottom` is ignored: the caption is laid out above the rows. | Caption at y=256 in Chrome, 194 for us. The three bodies sit 16 px low for us. | none | Place bottom captions after the row groups in `lay_out.rs`. |
| 11 | `paint-hidden-preheader-variants` | `layout/block` | `position: absolute` is laid out in flow. A `left:-9999px` preheader takes a line. | Chrome puts the text at `[-9999,0]`, ours at `[8,41]` in flow, so everything below is 16 px low. | none of the 14 (no `position:absolute`) | Take absolutely positioned boxes out of flow (static position, then `left`/`top` against the initial containing block). |
| 12 (a, b fixed) | `parse-entities-nonlatin` | mixed; **mostly harness** | (a) The whole layout loss (+64 px) is the `dir=rtl` Arabic div. Chrome draws 35 Arabic code points as one 64 px rect with 4 glyphs, so LwFixed is not 1em per code point for Arabic in Chrome (like the known emoji exception). (b) `word-break: keep-all` is ignored, which is `breaks.rs` (Chrome's first line is 128 wide, overflowing; ours is 112). (c) Bidi runs, and how the harness counts them (below). (d) The combining marks of row 7. | see the cause column | none for (a) and (c); m05 uses `keep-all` but scores ≥ 0.98 | (a) Treat Arabic like emoji in fixed mode: document it in DUMP.md, or drop it from the fixture. (b) Goes with row 1. |

## Harness and reference issues

- **Chrome's text rects are per fragment, not per line.** `probe.js` stores
  `Range.getClientRects()` as is, and `compare.py` counts each rect as a line.
  Chrome returns several rects on one line in a few cases:
  - a preserved tab or newline, which accounts for `inline-white-space-modes`
    at 0.43 and the `<pre>` miss of `inline-wrapping`;
  - each bidi run (`parse-entities-nonlatin`);
  - the hidden part of a `text-overflow: ellipsis` line
    (`inline-long-url-word-break`).

  lazywebview merges fragments per line, as DUMP.md specifies, so these text
  misses cannot be fixed in the engine. Merge rects that share a line in
  `probe.js`, or in `compare.py` on both sides. Either way it changes recorded
  references and scores, so it needs a decision; it was not changed here.
- **Arabic in fixed mode** does not follow "1em per code point" in Chrome (row
  12a): fixed by keeping such text in real-only fixtures (`docs/DUMP.md`).
- **Combining marks**: fixed (row 7); the measurer's table now comes from Chrome
  (`tools/zero_width.py`).
- `lw.py diff` lists only the misses whose parent box is right. A pure
  vertical shift fails `html` first, so on a mail like m03 `diff` shows the
  root and nothing else under `layout`. The `text` section is where the
  cause shows. That is not a bug, but it is worth knowing when reading a
  mail's diff.

## Proposed tickets (parallel, disjoint files)

1. **Line breaking**: `layout/inline/breaks.rs` (and `wrap.rs` if the
   atomic-inline opportunity is decided there). Rows 1, 5, 12b. Fixes m03,
   m06's 480 px row, and part of `parse-entities-nonlatin`.
2. **Line box in quirks mode, and baseline-middle**:
   `layout/inline/line_box.rs`, `style/hints.rs`, `style/convert.rs`,
   `style/computed.rs`, `dump/style.rs`. Rows 3 and 6. Fixes m01 and most of
   m06's style and vertical misses.
3. **Block-in-inline**: `layout/tree/build/anonymous.rs` (and `build.rs`),
   `layout/block/flow.rs`, `layout/inline/emit.rs` for the empty pieces.
   Row 2. Fixes m14, and about 20% of m06 and m01.
4. **Harness and tables**: `crates/lwv/src/main.rs`, `docs/DUMP.md`,
   `tools/probe.js` / `tools/compare.py` (after the decision above),
   `layout/table/columns.rs`, `layout/table/lay_out.rs`. Rows 7, 9, 10, 12a
   and the rect merging. These are small and independent, but they need one owner
   because the reference and scoreboard changes must land together.

After ticket 2 has landed (both touch `style/computed.rs`): **rtl
inline-blocks** (row 4, `layout/inline/placer.rs` plus the `direction`
property), and **absolute positioning** (row 11, `layout/block`), which no
mail needs yet. m11 waits for the floats track.

## Narrow pane, 320 px (J1)

esMail's reading pane is often about 320 px wide, so the harness now takes
`--widths 320` (opt-in: see `lw.py`'s help). Scored here, fixed mode, against
references captured at 320 px:

- `m01`..`m14`: every mail is 1.000 on every layer except m02 (layout 0.999,
  text 0.990: emoji, `KNOWN.md`; its extra zero-size rectangles are gone,
  K1), m11 (text 0.909 before,
  1.000 after) and m14 (layout 0.992, text 0.962 before, 1.000 / 1.000 after).
- `e01`, a marketing mail among esMail's test fixtures, kept out of this
  repository, in two forms: as the mail has it, and as esMail's
  `render_message` sanitises it. Both forms score alike. With the
  harness's placeholder images (loaded, 1 × 1) every layer is 1.000 at 320,
  480 and 800 once the reference is right (below), except text 0.984 at 800
  before the hyphen fix. With images blocked, as in the pane, layout is 0.998
  at all three widths (one inline box, row 18), text 1.000.

Before the harness fix the same mail scored layout 0.12–0.15, text 0.06–0.08,
which was the reference's fault, not the engine's.

The empty band esMail showed at the top of e01 in a narrow pane is in
Chrome's render too, with images blocked: it is the mail's, not the
engine's. lazywebview draws the content below it where Chrome does (1 px
apart before row 15's fix, exact after).

| # | Fixture | Module | Cause | Status |
|---|---|---|---|---|
| 13 | `css-important-font-family` | harness (`tools/reference.py`) | The fixed-font rule `*{font-family:LwFixed!important}` loses to any stylesheet rule `x{font-family:y!important}` with a higher specificity, so Chrome's reference used real fonts there and lwv did not. | Fixed: the rule sits in a cascade layer, which beats every unlayered `!important`. |
| 14 | `inline-break-hyphen-digit` | `layout/inline/breaks.rs` | Chrome breaks after a hyphen before a digit when a letter or digit comes before the hyphen (`2024-2025`), and its ASCII table differs from ours in 365 of 8836 pairs (measured pair by pair): after `-` and `?` it allows a break before most punctuation, and a letter or digit never breaks before `(`. | Fixed. e01 at 800, m11 and m14 at 320. |
| 15 | `inline-images-unloaded-ratio`, `inline-images-unloaded-quirks` | `layout/replaced*` | An unloaded image keeps the box its `width` and `height` attributes' ratio give it when the page says `height:auto` (esMail's wrapper says so for every image); an inline one without that loses its `width`; in quirks mode one side copies the other. We sized from CSS only. | Fixed. e01 with images blocked: a 1 × 1 tracker was 1 × 0. |
| 16 | `inline-images-unloaded-baseline` | `layout/replaced*` | Such a ratio-sized inline image is aligned on its bottom edge for us, on its fallback content's baseline in Chrome: lines 3 px taller. | Fixed (K1): the fallback's 20 px icon box is the baseline and the minimum height; no icon under 18 px. |
| 17 | `inline-box-around-empty-block` | `dump/`, `layout/tree` | When all of an element's fragments are empty, Chrome's box is the last, ours was the union; and an inline cut by a block ends with a piece after the block, kept even when empty. | Fixed: the dump (K1, `dump-box-empty-fragments`), the piece (L2, `tree-inline-cut-by-empty-block`). |
| 18 | (e01, blocked images) | `layout/tree`, `layout/replaced*` | Row 17's case: a link around an unloaded `alt=""` block image, which is also as wide as its container in Chrome (`inline-images-unloaded-block`). Invisible. | Fixed in the fixtures (L2); e01 not re-scored here. |
