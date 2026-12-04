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

On top of that shape, `win32ui-webview` gives a host:

- `set_link_schemes(&["esmail-attachment", ..]) -> Result<(), InvalidScheme>`:
  the host's own link schemes, handed on with `LinkClicked` besides the
  built-in `http://`, `https://`, `mailto:` and `tel:`. Names come without
  the colon, compare without regard to case, and must be scheme names of two
  characters or more (one letter and a colon is a drive path); listing a
  built-in one changes nothing. `javascript:`, `file:` and `data:` stay
  refused unless the host lists them, and an `href` holding a control
  character is refused whatever its scheme.
- `LinkRefused(String)`: a click on any other link (another scheme, a local or
  relative path, a `#fragment`), so the host can say that a link was blocked.
  The text is for showing, never for opening: control and invisible
  formatting characters are dropped, the white space around it is removed and
  it is cut to `limits::MAX_REFUSED_HREF_CHARS` with an ellipsis. A link whose
  `href` is blank once that is done raises nothing. Newsletters link to their own
  `#anchors`, so a host may want to stay quiet about those.
- `RenderFailed(String)`: the render thread could not be started, so the view
  will stay blank; raised once, through `on_event`, while the view is being
  created (`new` still succeeds). The text says why.
- `ColorScheme`, re-exported, for `set_color_scheme`.

## What the frozen contract gives a host (P0-3)

How each need of a mail view maps onto `lazywebview`'s public API. PLAN.md,
"The public contract", says why each piece is there.

- **Rendering**: `render(html, &mut host, &RenderOptions::new(width, height))`
  on a worker thread with `RENDER_STACK_BYTES` of stack. Set
  `color_scheme = ColorScheme::Dark` for a dark theme
  (`@media (prefers-color-scheme: dark)`). Re-render on a width change.
- **Scrolling**: replay `list.visible(top - 4.0, bottom + 4.0)`, widened a few
  px for glyph overhang. It is an iterator in paint order whose clip pushes
  and pops are balanced, so a painter can map `PushClip`/`PopClip` straight
  onto `push_clip(_rounded)`/`pop_clip` without a stack of its own.
- **Text**: draw `Item::Text` with its origin at `(rect.x, baseline)`, in
  `color` (alpha included), with `letter_spacing` after every character and
  `word_spacing` after every U+0020. win32ui needs the PRs listed above for
  alpha, baseline origin and spacing. xui's `TextShaper` has no spacing
  either, so its host splits the run at spaces when `word_spacing` is not 0.
- **Images**: `list.images()` lists every image URL the page laid out. Fetch
  each through the `ImageFetcher` (never `file:` or UNC). When one arrives,
  re-render if `affects_layout`, otherwise just invalidate.
  `Item::Image::image` and `Item::Tiles::image` index the same list.
- **Links**: `list.link_at(point)` gives the `href` under the pointer, for
  the hand cursor and `LinkClicked`. The host vets the URL scheme, and
  tells the user when it refuses one.
- **Selection and copy**: hit-test `Item::Text::rect` for the runs in
  `list.reading_order()`, and find the byte offset by measuring prefixes of
  `list.run_text(run)` with the same font. Highlight from the run rects, and
  copy `list.selected_text(anchor, focus)`, which inserts the space, newline
  or tab between runs that Chrome's copy would.
- **Tests without the engine**: build lists by hand with
  `DisplayListBuilder`, which balances clips and builds the culling index
  just as paint's lists do.

## What `win32ui-webview` does about panics

Nothing: it has no `catch_unwind`. The shipped profile is `panic = "abort"`,
so a guard around the render worker or the image fetcher would never run in
the build that matters, and in a debug build it would hide a bug the engine's
own rule forbids ("never panic on any input", PLAN.md, "Hostile input"). The
protection is that rule, enforced by the seeded fuzz tests. An `ImageFetcher`
is an embedder's closure and is held to the same rule.
