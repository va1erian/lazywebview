# What win32ui lacks for `win32ui-webview`

Nothing here blocks the host: each item has a workaround in
`crates/win32ui-webview`. They are listed by how much the workaround costs,
largest first. Signatures are proposals, not a demand for the exact shape.

## 1. An offscreen Direct2D target

```rust
impl D2dCanvas {
    pub fn offscreen(width_px: u32, height_px: u32) -> Result<OffscreenCanvas>;
}
impl OffscreenCanvas {
    pub fn canvas(&mut self) -> &mut D2dCanvas;
    pub fn read_rgba(&self) -> Result<RgbaImage>;
}
```

Why: headless rendering (`lwv --png`, the screenshot gate) must paint the same
display list the window paints, with no window the user can see. `DcCanvas`
has no text or image calls, so it cannot serve.

Workaround: `headless.rs` opens a borderless, no-activate tool window on a
thread made DPI-unaware (so the scale is exactly 1.0), shows it at (0,0)
(off-screen windows capture black), waits 120 ms and reads it with
`Window::capture`. Windows paints only what is on the screen, so a page
taller than the screen is painted and read one screen-high band at a time
and the bands are joined (a tall page costs one settle delay per band).
Cost: a window flashes on the desktop, and it needs a desktop that is
drawing: on a locked session or behind a running screen saver the capture is
black, which `render_to_image` reports as an error (the tests skip). The
height is capped at `MAX_HEADLESS_HEIGHT` (16000 px), not by memory.

## 2. Text colour with alpha on a plain layout

```rust
impl Font {
    pub fn layout_colored(&self, text: &str, max_width: f32, color: Rgba) -> Layout;
}
// or: D2dCanvas::draw_layout_rgba(&Layout, origin, Rgba)
```

Why: CSS `rgba()` and `opacity` text is common in mail. `draw_layout` takes
the theme colour only.

Workaround: a one-span `rich_layout` per translucent run. Cost: a second
layout type in the cache and a branch per text item.

## 3. Drawing a layout by baseline origin

```rust
D2dCanvas::draw_layout_at_baseline(&Layout, x: f32, baseline_y: f32, ...)
```

Why: the display list positions text by baseline; `draw_layout` positions by
top-left.

Workaround: read `Layout::lines()[0].baseline` and subtract. Cost: one lookup
per cached layout; none per frame.

## 4. Letter and word spacing

```rust
Font::layout_spaced(&self, text: &str, letter: f32, word: f32) -> Layout;
```

Why: CSS `letter-spacing` and `word-spacing` appear in newsletter templates.

Workaround: split the run into segments (per character, or per word) and draw
each at an accumulated advance. Cost: N layouts per spaced item instead of 1,
cached per (item, segment); spaced text is rare, so the cache stays small.

## 5. Tiled image with origin, tile size and per-axis repeat

```rust
D2dCanvas::fill_image_tiled_ex(&Image, dest: RectF, origin: PointF, tile: SizeF, repeat: (bool, bool))
```

Why: `background-image` with `background-position`, `-size` and `-repeat`.
`fill_image_tiled` tiles at natural size from the rectangle's corner.

Workaround: draw each visible tile with `draw_image` inside a clip
(`paint/images.rs`), bounded to the visible band and `MAX_TILES`. Cost: one
draw call per tile instead of one brush fill.

## 6. Forcing the scale of a `D2dSurface`

`begin_draw` re-reads the window DPI every frame, so a surface cannot be
told "render at 1.0". Needed for deterministic screenshots on scaled
displays. Workaround: the DPI-unaware thread in item 1.

## 7. A cheap single-run text draw

```rust
D2dCanvas::draw_text_run(&str, &Font, origin: PointF, Rgba)
```

Why: layouts are built per item and kept in `TextCache` (bounded, evicted by
frame age) because `Font::layout` allocates. A draw-text path that caches
inside win32ui would remove that cache and the pointer-arithmetic item
index it needs.

## 8. Image cache control

`D2dCanvas::image()` keeps a 64 MiB LRU, clones the pixels, and evicts
silently. The host tracks its own byte budget (`Uploads`) and calls
`forget_image`, which needs a way to drop one entry:

```rust
D2dCanvas::evict_image(&ImageHandle);
D2dCanvas::image_cache_bytes(&self) -> usize;
```

## 9. Font eviction in `TextSystem`

`TextSystem` keeps every font it was asked for. The host bounds the number
of faces (`MAX_FACES`) and sizes (`MAX_FONTS`) itself and starts a new
`TextSystem` per document. A `TextSystem::clear_fonts()` would let one
system be reused.

## 10. A WIC helper

`win32ui::Error` already has an `Imaging` variant, so the crate links WIC.
`decode.rs` here (decode to RGBA with clamped size, encode PNG) is about
200 lines that other hosts would repeat; a `win32ui::imaging` module with
`decode_rgba(&[u8], max_pixels) -> Result<RgbaImage>` and
`encode_png(&RgbaImage) -> Result<Vec<u8>>` would remove it.

## 11. Per-corner radii draw flat arcs (a bug)

`Target::fill_rounded` and `stroke_rounded` and `push_clip_rounded`, when the
four radii differ, build `rounded_path` (`sys/d2d/geometry.rs`). Its
`add_arc` puts `D2D1_ARC_SEGMENT.size` to `radius * 2`, but Direct2D's `size`
is the radii, not the diameters, while the arc's end points are `radius`
from the corner. The corner is an arc of a circle twice as big through the
same two points: flatter than asked (a 20 px corner measured as if it were
about 24 px, and flat on the diagonal). Uniform corners use
`CreateRoundedRectangleGeometry` and are exact. Fix: pass `radius_x` and
`radius_y` as they are.

Workaround: `paint/geometry.rs` draws mixed corners from its own cubic
outline and clips them one corner at a time (see item 12); delete both when
this is fixed.

## 12. Clipping to a path, and filling one with a gradient

```rust
D2dCanvas::push_clip_path(&Path) -> Result<()>;
D2dCanvas::fill_path_linear(&Path, &LinearGradient);
```

Why: `overflow: hidden` with different corner radii (`border-radius: 8px 8px
0 0` on a card) needs a clip with that outline, and the gradient of a rounded
box is a gradient inside one.

Workaround: up to four `push_clip_rounded` layers, one per rounded corner,
each a uniform-radius rectangle that reaches past the box on the other
corners' sides (`clip_rounded`). Cost: a layer per rounded corner instead of
one.
