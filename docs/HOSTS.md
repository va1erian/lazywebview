# What the hosts offer

Survey of win32ui and xui as of 2026-12-03, for whoever freezes the display
list (P0-3) and writes the hosts (track W, later xui).

## win32ui (`E:\repos\win32ui`)

- **Widget**: `CustomWidget` with `renderer() -> Renderer::Direct2D` and
  `paint_d2d(&self, &mut D2dCanvas, bounds: RectF, &Theme)`; `input(Input,
  &mut WidgetCx)` for mouse, wheel, keys, `Tick`, `Frame`; `WidgetCx::emit`
  raises events; `Ui::proxy()` wakes the UI from a worker. Methods take
  `&self`: state lives in `Cell`/`RefCell`.
- **Canvas**: solid and rgba rects, rounded rects with per-corner radii
  (`fill_rounded`, `stroke_rounded`), paths (`PathBuilder`), linear/radial
  gradients, axis-aligned `push_clip` and rounded `push_clip_rounded` (a
  layer), `set_translation`, images from straight RGBA
  (`image(&RgbaImage) -> ImageId`, 64 MB LRU), `draw_image(id, dest, src,
  opacity, interpolation)`, `fill_image_tiled`.
- **Text**: `TextSystem` (`Clone + Send + Sync`), `FontSpec::new(family,
  size).weight().italic()`, `Font::metrics()` (ascent, descent, line gap,
  x-height, cap height), `Font::width(&str)` with a string cache,
  `Font::layout`, `canvas.draw_text(&Layout, origin, Color)`. Colour emoji and
  system fallback are on.
- **Missing, needed by track W** (small PRs to win32ui):
  - text colour with alpha (`draw_text` takes an opaque `Color`);
  - drawing at a baseline origin (today: layout top-left; workable with
    `metrics().ascent`, but fallback fonts shift it);
  - letter-spacing and word-spacing;
  - an offscreen render target (WIC bitmap) so a page can be rendered to PNG
    without a window; today only `Ui::capture()` of a real window exists;
  - a per-string `Layout` cache or a cheaper single-run draw: the litehtml
    view rebuilds a layout for every run on every paint.
- **No opacity layers**; images take an opacity.
- **Scrolling**: `Custom::with_vscroll()` gives a native scrollbar with the
  canvas pre-translated; the existing HTML views scroll themselves.

## xui (`E:\repos\xui`)

- **Canvas** (`xui-core/src/backend/canvas.rs`), immediate mode, device
  pixels: rect / rounded rect with per-corner radii (`fill_rounded_rect_corners`,
  `stroke_rounded_rect_corners`), polygons, paths, linear and radial gradients,
  `draw_image(&Image, Rect)` (stretches), `push_clip`, `push_clip_rounded`,
  translation and uniform scale. **No opacity, no layers, no glyph runs.**
- **Text**: `TextShaper::layout(text, &FontSpec, max_width, dpi) -> Box<dyn
  TextLayout>` with `width()`, `height()`, `baseline()`, hit testing; drawn
  with `Canvas::draw_layout`. DirectWrite on xui-win32, cosmic-text on
  xui-canvas (the software backend LazyOS uses). Usable off the UI thread.
- **Images**: `xui_core::image::Image`, straight RGBA8, cached by `id()`.
- **Prior art**: `xui-litehtml` already records litehtml's draw calls into a
  neutral `Cmd` list and replays it onto `Canvas` with viewport culling
  (`src/list/mod.rs`, `src/paint.rs`). lazywebview's `Item` is deliberately
  close to it; the xui host is mostly that painter.

## What esMail's reader calls

`new(ui, html, on_frame, on_event)`, `load(String)`, `set_image_fetcher(
Option<Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>>)`,
`set_background(Color)`, `is_ready()`, `invalidate()`, `AsControl::control()`,
and the event `LinkClicked(String)`. Selection and copy happen inside the
view. `win32ui-webview::WebView` keeps this shape so the swap is one line.
