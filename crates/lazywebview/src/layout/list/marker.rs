//! Laying a marker out: its text fragment, and where it goes relative to
//! its list item's first line.
//!
//! The geometry is Chrome's (`ListMarker` in Blink's `list_marker.cc`),
//! checked against `block-lists-markers`. A text marker (`"3. "`) is as
//! wide as its text; outside, it ends at the item's content-box left edge.
//! A symbol (disc, circle, square) is sized from the font's ascent, rounded
//! to whole pixels as Chrome's font metrics are, never from its glyph: with
//! `a` that ascent, `o = ⌊2a/3⌋` and a bullet `⌊(o + 1)/2⌋` square drawn
//! 1 px into the marker box,
//! - outside, the marker box starts `o + 8` px left of the content edge;
//! - inside, it is `⌊(o + 1)/2⌋ + 2` wide with margins of −1 px and 1em,
//!   so `21 px` at 16 px in LwFixed.
//!
//! Chrome paints the bullet as a shape; the display list has no such item,
//! so the symbol's glyph is drawn instead, centred on where the bullet is.

use crate::geom::Size;
use crate::host::{FontId, FontRequest};
use crate::layout::context::LayoutContext;
use crate::layout::fragment::{Child, FragmentId, FragmentKind};
use crate::layout::tree::{BoxId, BoxKind};
use crate::limits::clamp_px;
use crate::style::{FontStyle, ListStylePosition};

/// A marker laid out: a text fragment, and where it goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LaidMarker {
    pub fragment: FragmentId,
    /// From where the marker is measured to the fragment's left edge:
    /// for an outside marker the list item's content-box left edge (so this
    /// is negative), for an inside one the start of the room it takes on
    /// its line.
    pub x: f32,
    /// The fragment's width.
    pub width: f32,
    /// The room an inside marker takes on its line, its margins included;
    /// 0 for an outside one.
    pub advance: f32,
    /// The fragment's baseline from its top: what is aligned with the
    /// line's baseline.
    pub baseline: f32,
    /// The fragment's height: the line an outside marker makes for a list
    /// item that has none of its own.
    pub height: f32,
}

/// A marker measured: everything but its fragment.
struct Measured<'t> {
    drawn: &'t str,
    font: FontId,
    font_size: f32,
    width: f32,
    x: f32,
    advance: f32,
    ascent: f32,
    height: f32,
}

/// Lays out `marker`, a [`BoxKind::Marker`] box; `None` for any other box
/// or a marker without text.
pub fn layout(cx: &mut LayoutContext<'_>, marker: BoxId) -> Option<LaidMarker> {
    let measured = measure(cx, marker)?;
    let style = cx.boxes.get(marker)?.style;
    let range = cx.fragments.push_text(measured.drawn);
    let kind = FragmentKind::Text {
        text: range,
        font: measured.font,
        font_size: measured.font_size,
        baseline: measured.ascent,
        justify: 0.0,
    };
    let size = Size {
        width: measured.width,
        height: measured.height,
    };
    let fragment = cx.fragments.push(kind, None, style, size, &[]);
    Some(LaidMarker {
        fragment,
        x: measured.x,
        width: measured.width,
        advance: measured.advance,
        baseline: measured.ascent,
        height: measured.height,
    })
}

/// The room an inside `marker` takes on its line, without laying it out:
/// what intrinsic sizing counts for it.
pub fn advance(cx: &mut LayoutContext<'_>, marker: BoxId) -> f32 {
    measure(cx, marker).map_or(0.0, |measured| measured.advance)
}

fn measure<'t>(cx: &mut LayoutContext<'t>, marker: BoxId) -> Option<Measured<'t>> {
    let boxes = cx.boxes;
    let layout_box = boxes.get(marker)?;
    let BoxKind::Marker(text) = layout_box.kind else {
        return None;
    };
    let style = cx.styles.get(layout_box.style);
    let text = boxes.marker_text(text);
    let symbol = super::is_symbol(style.inherited.list_style_type);
    // A symbol's trailing space is the marker's margin, not something drawn.
    let drawn = if symbol { text.trim_end() } else { text };
    if drawn.is_empty() {
        return None;
    }
    let request = FontRequest {
        families: cx.styles.family(style.inherited.font_family),
        weight: style.inherited.font_weight,
        italic: style.inherited.font_style != FontStyle::Normal,
    };
    let font_size = clamp_px(style.inherited.font_size).max(0.0);
    let font = cx.host.font(&request);
    let metrics = cx.host.font_metrics(font, font_size);
    // Whole pixels, as inline layout's faces (and Blink's font metrics) are.
    let whole = |value: f32| clamp_px(value).max(0.0).round();
    let ascent = whole(metrics.ascent);
    let height = clamp_px(ascent + whole(metrics.descent));
    let width = clamp_px(cx.host.text_width(font, font_size, drawn)).max(0.0);
    let inside = style.inherited.list_style_position == ListStylePosition::Inside;
    let (x, advance) = match (symbol, inside) {
        (false, false) => (-width, 0.0),
        (false, true) => (0.0, width),
        (true, _) => {
            let geometry = Symbol::new(ascent, font_size);
            let x = clamp_px(geometry.bullet_centre(inside) - width / 2.0);
            let advance = if inside {
                geometry.inside_advance()
            } else {
                0.0
            };
            (x, advance)
        }
    };
    Some(Measured {
        drawn,
        font,
        font_size,
        width,
        x,
        advance,
        ascent,
        height,
    })
}

/// Where an outside marker goes in its list item: `content_left` is the
/// item's content-box left edge and `baseline` its first line's baseline,
/// both from the item's border-box top-left.
pub fn outside(laid: &LaidMarker, content_left: f32, baseline: f32) -> Child {
    Child {
        offset: crate::geom::Point {
            x: clamp_px(content_left + laid.x),
            y: clamp_px(baseline - laid.baseline),
        },
        fragment: laid.fragment,
    }
}

/// Chrome's symbol-marker metrics, from whole-pixel quantities.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Symbol {
    /// `⌊2a/3⌋` for the rounded ascent `a`.
    two_thirds: f32,
    font_size: f32,
}

impl Symbol {
    fn new(ascent: f32, font_size: f32) -> Self {
        // Exact for whole pixels: the floor only drops the remainder.
        let ascent = ascent.round();
        Symbol {
            two_thirds: (ascent * 2.0 / 3.0).floor(),
            font_size,
        }
    }

    fn bullet(self) -> f32 {
        ((self.two_thirds + 1.0) / 2.0).floor()
    }

    /// Where the bullet's centre is, from the content-box left edge for an
    /// outside marker, from the start of its room for an inside one.
    fn bullet_centre(self, inside: bool) -> f32 {
        // The marker box's start: its −1 px inline-start margin inside.
        let start = if inside {
            -1.0
        } else {
            -(self.two_thirds + 8.0)
        };
        clamp_px(start + 1.0 + self.bullet() / 2.0)
    }

    /// The marker box (the bullet and 2 px) and its margins, −1 px and 1em.
    fn inside_advance(self) -> f32 {
        if self.font_size <= 0.0 {
            return 0.0;
        }
        clamp_px(self.bullet() + 2.0 - 1.0 + self.font_size).max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `block-lists-markers`: the text after an inside disc starts 21, 26,
    /// 39, 15 and 10 px in at 16, 20, 30, 11 and 7 px (LwFixed's ascent is
    /// 0.8em).
    #[test]
    fn inside_symbols_take_chromes_room() {
        let cases = [
            (16.0, 21.0),
            (20.0, 26.0),
            (30.0, 39.0),
            (11.0, 15.0),
            (7.0, 10.0),
        ];
        for (font_size, room) in cases {
            let symbol = Symbol::new(font_size * 0.8, font_size);
            assert_eq!(symbol.inside_advance(), room, "{font_size}px");
        }
    }

    /// The bullet's ink in Chrome's PNG: x 33..36 at 16 px and 25..32 at
    /// 30 px outside a content edge at 48; x 8..11 inside from 8.
    #[test]
    fn bullets_sit_where_chrome_paints_them() {
        let symbol = Symbol::new(12.8, 16.0);
        assert_eq!(symbol.bullet(), 4.0);
        assert_eq!(48.0 + symbol.bullet_centre(false), 35.0);
        assert_eq!(8.0 + symbol.bullet_centre(true), 10.0);
        let big = Symbol::new(24.0, 30.0);
        assert_eq!(big.bullet(), 8.0);
        assert_eq!(48.0 + big.bullet_centre(false), 29.0);
    }

    #[test]
    fn hostile_metrics_stay_finite() {
        for value in [f32::NAN, f32::INFINITY, -1e30, 1e30, 0.0, -3.0] {
            let symbol = Symbol::new(clamp_px(value).max(0.0), clamp_px(value).max(0.0));
            assert!(symbol.inside_advance().is_finite() && symbol.inside_advance() >= 0.0);
            assert!(symbol.bullet_centre(false).is_finite());
        }
    }
}
