# Known misses

Every deviation from Chrome that is understood and not yet fixed, one line
each: what, why, and the fixture that shows it. PLAN.md's P2 bar asks for this
list; when a miss is fixed, delete its line in the same PR, and when a new one
is found and left, add it. [TRIAGE.md](TRIAGE.md) has the reduced fixtures and
suggested fixes of the first round; [WIN32UI-NEEDS.md](WIN32UI-NEEDS.md) has
the host's side. Scores are fixed mode, 800 px (`lw.py list`).

## Engine

**Text**

- Thai, Lao, Khmer, Burmese and other scripts written without spaces never
  break inside a word: line breaking has no dictionary, only UAX #14 classes
  (a break needs a space, a hyphen or an ideograph). No fixture yet.
- No full bidi algorithm: `layout/inline/bidi.rs` reorders the whole pieces
  of a right-to-left line (`inline-rtl-inline-blocks`, `inline-rtl-text` are
  exact), but not the characters inside a piece, nor right-to-left text in a
  left-to-right container, nor embeddings. `unicode-bidi` would cost 42.5 KiB
  (DECISIONS.md). `parse-entities-bidi` (real mode only).
- List bullets (`disc`, `circle`, `square`) are drawn as the symbol's glyph,
  centred where Chrome draws its shape. The dump has no marker box: it shows
  only an inside marker's advance, through the text after it
  (`block-lists-markers` is exact). Read from that fixture's fixed-mode
  reference PNG, Chrome's bullet is a `⌊(o + 1)/2⌋` px square, 1 px into
  the marker box and `⌊3(a − o)/2⌋` px below the line's top, inside and
  outside, as `layout/list/marker.rs` places it (it names `a` and `o`);
  our glyph is centred on that square horizontally. Its size and height
  follow the font, which only real-mode pixels can judge.

**Boxes and layout**

- Right-to-left tables with collapsed borders: layout mirrors the columns
  but resolves the collapsed edges by column index as if column 0 were
  leftmost (`collapse/parts.rs` takes the left cell's right side), while
  paint resolves them from physical positions, so cells are off by half a
  border. `table-collapse-rtl` (layout 0.15).
- An `absolute` box in inline content is laid out as a block: it cuts the
  inline boxes around it and the line it is on (Chrome keeps the line and
  takes the static position on it), and its containing block is the next
  positioned block up, a positioned inline being none (the block containers
  right inside it stand in for it). Chrome places it against the inline's
  first and last boxes. Fixing it needs an out-of-flow item in
  `layout/inline/` that leaves an anchor on the line, and a containing
  block resolved from the inline's fragments.
  `block-absolute-in-relative-inline` (layout 0.04). No mail has one.
- An `overflow` clip between an absolute box and its containing block clips
  the box, which is linked where it was met in flow; Chrome does not clip
  it (paint takes the clip from the fragment tree). No fixture: only
  real-mode pixels can see it.
- `position: relative` is applied when the fragment tree is read (paint and
  dump), not in layout: nothing reads the shifted box from the fragments
  (`page_size`, a host's own hit test). `block-relative-offsets` is exact.
- `text-overflow: ellipsis` is laid out left to right only: an rtl line is
  clipped without an ellipsis. Text past the ellipsis is kept as empty text
  fragments, so a host's copy of a cut line loses the hidden part and gets
  the `…`. An atomic inline past the edge (or after the cut) is drawn where
  Chrome hides it; one straddling the edge leaves no `…`. A tab cut by the
  edge is measured as one character
  (`inline-text-overflow-ellipsis`, pixels only).
- A held float can be clipped by an `overflow: clip` sibling. No fixture:
  only real-mode pixels can see it.
- Under `white-space: pre-wrap` with `text-align: justify`, when the spaces
  hanging through a box start before the line's end
  (`aa bb cc <span> </span>`), Chrome keeps the last word's spaces in its
  text rectangle; we cut them into one of their own, as where they reach
  the end (`dump/text_rects.rs` only sees the last text past the line's
  edge, which justification put there). Layout is right.
  `inline-pre-wrap-hanging-spaces` (text 0.98). On a right-to-left line the
  separators that justification widens are counted in logical order but
  taken in visual order, so hanging spaces there can be widened instead.
  No fixture.

**Style**

- `font: caption` and the other system fonts, and the system colours
  (`Canvas`, `CanvasText`, `LinkText`...), are not resolved against a dark
  `color-scheme`: they keep their light values. No fixture.

**Parser**

- The contents of `<template>` are dropped by the parser, not kept as an inert
  fragment. They never draw, so only a consumer of the DOM would notice. No
  fixture.

## Host and drawing

- Chrome draws greyscale text; the host draws ClearType, so glyph edges
  differ in every `pixel` and `ink` comparison.
- Headless rendering (`lwv --png`, real mode) needs a desktop that is
  drawing: on a locked session or behind a screen saver the capture is black
  and is reported as an error. It also cuts a page wider than the screen,
  since Windows paints only what is visible (WIN32UI-NEEDS.md, item 1).
- Mixed corner radii draw flat arcs in win32ui until its `rounded_path` is
  fixed; `paint/geometry.rs` works around it for cards (WIN32UI-NEEDS.md, item
  11).

## Harness

- Chrome's text rectangles are per fragment, not per line, and `probe.js` keeps
  them as they are: a preserved tab or newline and each bidi run are extra
  rectangles that the engine (which merges per line, as DUMP.md says) never
  produces. `inline-white-space-modes`, the `pre` text of `inline-wrapping`,
  `parse-entities-bidi`. Fixing it
  changes recorded references, so it needs a decision (TRIAGE.md).
- Fixed mode cannot match Chrome where Chrome shapes: emoji come from the
  system emoji font whatever the font-family, so lines with emoji differ
  (`parse-entities-nonlatin` 480 px, text 0.83; every remaining miss of m02,
  layout 0.996 / 0.999, text 0.977 / 0.981); Arabic collapses into fewer
  glyphs, so Arabic text lives in real-only fixtures (`lw-modes`, DUMP.md).
  Combining marks and default ignorables are matched from a table measured in
  Chrome; Indic marks that join their base keep an advance in Chrome and are
  not in it.
- Chrome's fixed-font rule sits in a cascade layer (`tools/reference.py`), so
  a stylesheet's `font-family: x !important` no longer beats it
  (`css-important-font-family`). A `style` attribute's `!important` still
  does; no fixture or mail has one.
- Real mode is scored only on Windows with an awake desktop. `ink` has no
  recorded entries yet, and `parse-entities-bidi` has none at all; the real
  entries of `parse-entities-nonlatin` predate the split of its Arabic text, so
  a real-mode `score --check` may report its `pixel` until someone runs
  `score --update` (or lowers the entry by hand) on a drawing desktop.
