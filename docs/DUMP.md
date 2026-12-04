# The dump

`lwv dump PAGE.html --width W [--height 800] --mode fixed|real --json OUT.json`
writes what lazywebview made of a page; `tools/probe.js` makes Chrome write the
same thing. `tools/compare.py` scores one against the other. The height
defaults to the reference viewport's (800, `tools/reference.py`).

lazywebview builds its dump inside `render` (`crates/lazywebview/src/dump/`)
from the DOM, the computed styles and the fragment tree, so no engine track
writes dump code: what a track must produce for the dump to be right is in
the doc comment of `layout/fragment.rs`.

```json
{ "version": 1,
  "viewport": [800, 800],
  "size": [800, 2884],
  "quirks": false,
  "doctype": ["html", "", ""],
  "root": { "tag": "html", "style": {…}, "box": [0, 0, 800, 2884], "kids": [ … ] } }
```

An element:

| Key | Value |
|---|---|
| `tag` | lower-case local name |
| `id`, `class` | the attributes, when present (labels only; not compared) |
| `style` | the computed values below |
| `box` | border box `[x, y, width, height]` in CSS px from the page origin: the bounding box of all the element's fragments (`getBoundingClientRect`). `null` when the element generates no box (`display: none`, everything in `<head>`). |
| `kids` | child elements and text nodes in DOM order; comments are left out |

A text node: `{ "text": "…", "lines": [[x, y, w, h], …] }` — `text` is the
node's data exactly as parsed (entities decoded, white space not collapsed);
`lines` is `Range.getClientRects()` of the node: one rectangle per text
fragment, in order, the rectangle's height being the font's ascent + descent,
not the line height. That is one per line, plus a zero-width one for each
preserved newline, one for each tab, and, under `white-space: pre-wrap`, one
each for the spaces at the start of a line and for the spaces that hang off
the end of a wrapped line (or overhang the end of the last one). Collapsed-away
white space has no rectangle. Not yet produced: the extra rectangle Chrome
reports for the visible part of a `text-overflow: ellipsis` line.

`style` — lengths are numbers in px unless the computed value is a keyword:

| Kind | Properties |
|---|---|
| keywords | `display`, `font-weight` (a number as a string, e.g. `"700"`), `font-style`, `text-align`, `white-space`, `float`, `position` |
| colours, `#rrggbbaa` | `color`, `background-color` |
| px or keyword | `font-size`, `line-height` (`"normal"`), `vertical-align` (`"baseline"`, …), `margin-*`, `padding-*`, `border-*-width` |

These are *computed* values as `getComputedStyle` resolves them, which for
margins, paddings and `line-height` means used pixel values (an `auto` margin
that centres a box is reported as the pixels it became). `text-align` on a
`<td align=center>` reads `-webkit-center`, `<center>` likewise: match the
string.

On lazywebview's side a margin or padding that computes to a length in px is
reported from the computed style, so the `style` layer does not wait for
layout; `auto` and percentages are reported as layout used them (the
element's first box fragment), or, for an element without a box, as Chrome
serialises the computed value (`auto`, `10%`, `calc(10% + 4px)`).

`quirks` is `document.compatMode === "BackCompat"`; limited-quirks mode reads
as `false` there, so `doctype` (name, public id, system id, or `null`) is what
tells the three modes apart. Neither is scored; they are there to explain a
miss.

Elements carrying a `data-lw` attribute are the harness's own (the fixed-font
rule both engines are given) and appear in neither dump.

`size` is the scrollable size and is at least the viewport's (not compared).
Numbers are rounded to two decimals.

## Scoring

Each layer is `matching / reference nodes`:

- **dom** — walking both trees together, a node matches when it is the same
  kind at the same child index with the same tag or the same text. A mismatch
  loses its whole subtree in every layer.
- **style** — an element matches when every property above is equal (numbers
  within 0.05).
- **layout** — an element matches when its `box` is within tolerance on all
  four numbers (0.5 px fixed, 2 px real), or both are `null`.
- **text** — a text node with lines matches when it has the same number of
  lines, each within tolerance.
- **pixel** — the share of pixels within 48/255 per channel of Chrome's
  screenshot, once a backend writes `target/lw-out/<variant>.png`.

Fixed mode: both engines are given the page plus
`<style data-lw>*,*::before,*::after{font-family:LwFixed!important}</style>`
(it changes computed style: `<pre>` is 13px only while its family is
`monospace`), and every code point advances 1em except controls and
default-ignorables (soft hyphen, ZWJ/ZWNJ, variation selectors, BOM…), which
advance 0; ascent 0.8em, descent 0.2em, no line gap, so `line-height: normal`
is 1em. Known exception: Chrome takes emoji from the system emoji font
regardless, so lines containing emoji do not match.
