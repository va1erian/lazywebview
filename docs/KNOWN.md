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
- No bidi algorithm: `dir=rtl` and `direction` set the line's direction and
  the order of atomic inlines, but a run of right-to-left text inside left-to-
  right text (or the reverse) is not reordered. `unicode-bidi` would cost
  42.5 KiB (DECISIONS.md). `inline-rtl-inline-blocks` (layout 0.53, text 0.0:
  the inline-blocks of an rtl line are placed from the left), `parse-entities-bidi`
  (real mode only).
- List bullets are drawn as glyphs of the font, not as shapes, so their size
  and position follow the font and not Chrome's disc, circle and square. No
  fixture.
- `<br>` in quirks and limited-quirks mode: Chrome gives a `<br>` ending a line
  whose content sits in child inlines no metrics and we do, so such lines are
  2-6 px too tall. `inline-br-line-height-quirks` (0.44),
  `inline-br-line-height-limited-quirks` (0.33).

**Boxes and layout**

- An inline that contains a block (`<a><img style="display:block"></a>`) gets
  a strut piece, not a box that spans the anonymous block; empty inlines before
  the block keep their strut height. `inline-box-around-block` (0.68),
  `css-attribute-selectors-hacks` and `table-empty-cells` (an empty inline is
  16 px tall, Chrome's is 0).
- Collapsed table borders (`border-collapse: collapse`: conflict resolution and
  the half-border outside the table) are in progress. Right-to-left
  tables with collapsed borders: layout mirrors the columns but resolves the
  collapsed edges by column index as if column 0 were leftmost, while paint
  resolves them from physical positions, so cells can be off by half a
  border. No fixture.
- `caption-side: bottom` is ignored: the caption is placed above the rows.
  `table-caption-side-bottom` (0.36), `table-thead-tfoot-order` (0.76).
- A positioned table cell places its absolute boxes before the table is
  done with it: against the height its content gives it, not its row's, and
  they then move with the content by its `vertical-align`
  (`block-absolute-positioned-cell`, layout 0.80). The table's re-push of
  the cell (`layout/table/place.rs`) would have to lay a positioned cell
  out at its row's height and leave the links of its out-of-flow boxes
  where block layout put them.
- Only a block container (a block, a cell, a caption) can be a containing
  block: in a positioned table or inline, the block containers right inside
  it (its cells) stand in for it. No fixture.
- An `overflow` clip between an absolute box and its containing block clips
  the box, which is linked where it was met in flow; Chrome does not clip
  it (paint takes the clip from the fragment tree). No fixture (fixed mode
  cannot see it).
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
- A held float can be clipped by an `overflow: clip` sibling. No fixture yet.
- An unloaded inline image whose box comes from its `width` and `height`
  attributes' ratio (one side `auto`, as `img{height:auto}` makes it) sits
  on its bottom edge for us. Chrome lays it out as its fallback content, an
  inline-block whose baseline is about 20 px below its content top at
  16 px, so each such line is 3 px shorter in Chrome and the text beside it
  rides higher. The cause of the exact offset is not pinned down.
  `inline-images-unloaded-baseline` (layout 0.167, text 0.0). In quirks
  mode an unloaded image with only `height="50%"` in an `auto`-high table
  cell is 10 px high for us (half the cell) and 20 px in Chrome. No fixture.
- An element whose fragments are all empty (an inline around a block that
  is 0 px tall, such as an unloaded `alt=""` image with `display:block`):
  `getBoundingClientRect` returns the first rectangle in that case, the dump
  the union of them. The fix belongs to the dump's box (`dump/`): when every
  fragment rectangle has a zero width or height, report the first.
  `inline-box-around-empty-block` (layout 0.786; its third case also needs
  the block-in-inline entry above).

**Style**

- `<img align=center>` computes to `-webkit-baseline-middle` in Chrome;
  `style/hints.rs` maps `center` to `middle` (`align=middle` is already
  right). Mapping it to `WebkitBaselineMiddle` makes `css-img-align-values`
  (style 0.947, text 0.875) and m06 (layout 0.985, text 0.973) 1.000.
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
  does; no fixture or mail has one. `docs/DUMP.md` and lwv's copy of the
  rule (`crates/lwv/src/main.rs`) still show the unlayered rule; lwv
  measures every family as LwFixed, so its copy needs no layer.
- m02 at 320 px (text 0.990): lazywebview gives a few whitespace text
  nodes after an inline-block that fills its `font-size: 0` cell a 0 × 0
  rectangle at the line's end, where Chrome gives none. Invisible, and not
  reduced to a fixture yet: a cell of the same shape scores 1.0.
- Real mode is scored only on Windows with an awake desktop. `ink` has no
  recorded entries yet, and `parse-entities-bidi` has none at all; the real
  entries of `parse-entities-nonlatin` predate the split of its Arabic text, so
  a real-mode `score --check` may report its `pixel` until someone runs
  `score --update` (or lowers the entry by hand) on a drawing desktop.
