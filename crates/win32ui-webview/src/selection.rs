//! Text selection: finding the position under the pointer, and where a
//! selected part of a run lies, with the same font the run is drawn in.

use lazywebview::{DisplayList, Item, Point, Rect, TextPosition};
use win32ui::d2d::Font;

use crate::fonts::Fonts;

/// A selection: where the drag started and where it is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub anchor: TextPosition,
    pub focus: TextPosition,
}

impl Selection {
    /// The ordered ends.
    pub fn ordered(&self) -> (TextPosition, TextPosition) {
        if self.anchor <= self.focus {
            (self.anchor, self.focus)
        } else {
            (self.focus, self.anchor)
        }
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.focus
    }
}

/// The parts of an [`Item::Text`] a selection needs.
#[derive(Clone, Copy)]
pub(crate) struct RunStyle {
    pub rect: Rect,
    pub font: lazywebview::FontId,
    pub size: f32,
    pub letter_spacing: f32,
    pub word_spacing: f32,
}

/// The text item of reading-order run `run`, with its string.
pub(crate) fn run(list: &DisplayList, run: u32) -> Option<(RunStyle, &str)> {
    let item = list.reading_order().get(run as usize)?.item;
    match list.items().get(item as usize)? {
        Item::Text {
            rect,
            font,
            size,
            letter_spacing,
            word_spacing,
            ..
        } => Some((
            RunStyle {
                rect: *rect,
                font: *font,
                size: *size,
                letter_spacing: *letter_spacing,
                word_spacing: *word_spacing,
            },
            list.run_text(run),
        )),
        _ => None,
    }
}

/// The advance of `text` in `font`, spacing included: how far the pen
/// moves while drawing it.
pub(crate) fn advance(font: &Font, text: &str, style: &RunStyle) -> f32 {
    let spaces = text.bytes().filter(|&b| b == b' ').count() as f32;
    font.width(text)
        + style.letter_spacing * text.chars().count() as f32
        + style.word_spacing * spaces
}

/// The byte offset in `text` nearest to `x` px from the run's left edge.
fn offset_at(font: &Font, text: &str, style: &RunStyle, x: f32) -> usize {
    if x <= 0.0 {
        return 0;
    }
    let boundaries: Vec<usize> = text
        .char_indices()
        .map(|(at, _)| at)
        .chain(std::iter::once(text.len()))
        .collect();
    // The advance grows with the prefix, so the nearest boundary is found by
    // bisection instead of measuring every prefix.
    let (mut low, mut high) = (0, boundaries.len() - 1);
    while low < high {
        let middle = (low + high) / 2;
        let at = boundaries.get(middle).copied().unwrap_or(0);
        if advance(font, text.get(..at).unwrap_or(""), style) < x {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    let at = |index: usize| boundaries.get(index).copied().unwrap_or(text.len());
    let reach = |index: usize| advance(font, text.get(..at(index)).unwrap_or(""), style);
    match low.checked_sub(1) {
        Some(before) if x - reach(before) < reach(low) - x => at(before),
        _ => at(low),
    }
}

/// How far `rect` is from `point`: vertical distance first (a point beside
/// a line belongs to that line), then horizontal.
fn distance(rect: Rect, point: Point) -> (f32, f32) {
    let outside = |value: f32, start: f32, extent: f32| {
        (start - value).max(value - (start + extent)).max(0.0)
    };
    (
        outside(point.y, rect.y, rect.height),
        outside(point.x, rect.x, rect.width),
    )
}

/// The text position nearest to `point` (page px): the run whose rectangle
/// is closest, and the character boundary within it. `None` for a page
/// without text.
pub fn position_at(list: &DisplayList, fonts: &Fonts, point: Point) -> Option<TextPosition> {
    let (index, (style, text)) = (0..list.reading_order().len() as u32)
        .filter_map(|index| Some((index, run(list, index)?)))
        .min_by(|(_, (a, _)), (_, (b, _))| {
            distance(a.rect, point)
                .partial_cmp(&distance(b.rect, point))
                .unwrap_or(std::cmp::Ordering::Equal)
        })?;
    let offset = match fonts.font(style.font, style.size) {
        Some(font) => offset_at(&font, text, &style, point.x - style.rect.x),
        None => 0,
    };
    Some(TextPosition {
        run: index,
        offset: u32::try_from(offset).unwrap_or(u32::MAX),
    })
}

/// Whether `point` (page px) is over a text run.
pub fn text_at(list: &DisplayList, point: Point) -> bool {
    (0..list.reading_order().len() as u32)
        .filter_map(|index| run(list, index))
        .any(|(style, _)| distance(style.rect, point) == (0.0, 0.0))
}

/// The first and last positions of the whole page.
pub fn whole_page(list: &DisplayList) -> Option<Selection> {
    let last = u32::try_from(list.reading_order().len().checked_sub(1)?).ok()?;
    Some(Selection {
        anchor: TextPosition { run: 0, offset: 0 },
        focus: TextPosition {
            run: last,
            offset: u32::try_from(list.run_text(last).len()).unwrap_or(u32::MAX),
        },
    })
}

/// The horizontal extent, in page px, of the part of run `index` that the
/// selection covers, or `None` if it covers none of it.
pub(crate) fn highlight(
    selection: &Selection,
    index: u32,
    style: &RunStyle,
    text: &str,
    font: &Font,
) -> Option<(f32, f32)> {
    let (start, end) = selection.ordered();
    if index < start.run || index > end.run {
        return None;
    }
    let from = if index == start.run {
        (start.offset as usize).min(text.len())
    } else {
        0
    };
    let to = if index == end.run {
        (end.offset as usize).min(text.len())
    } else {
        text.len()
    };
    let boundary = |mut at: usize| {
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        at
    };
    let (from, to) = (boundary(from), boundary(to));
    (to > from).then(|| {
        let before = advance(font, text.get(..from).unwrap_or(""), style);
        let through = advance(font, text.get(..to).unwrap_or(""), style);
        (style.rect.x + before, style.rect.x + through)
    })
}

#[cfg(test)]
mod tests {
    use lazywebview::{Color, DisplayListBuilder, Radii, Separator, Size};

    use super::*;

    fn list() -> DisplayList {
        let mut builder = DisplayListBuilder::new(Size {
            width: 400.0,
            height: 200.0,
        });
        for (n, text) in ["alpha beta", "gamma"].iter().enumerate() {
            let range = builder.push_str(text);
            let item = builder.push(Item::Text {
                rect: Rect {
                    x: 10.0,
                    y: 20.0 + 30.0 * n as f32,
                    width: 100.0,
                    height: 16.0,
                },
                baseline: 32.0 + 30.0 * n as f32,
                font: lazywebview::FontId(0),
                size: 16.0,
                color: Color {
                    r: 0,
                    g: 0,
                    b: 0,
                    a: 255,
                },
                letter_spacing: 0.0,
                word_spacing: 0.0,
                text: range,
            });
            builder.text_run(
                item,
                if n == 0 {
                    Separator::None
                } else {
                    Separator::Newline
                },
            );
        }
        let _ = Radii::default();
        builder.build()
    }

    #[test]
    fn the_whole_page_selection_copies_everything() {
        let list = list();
        let Some(all) = whole_page(&list) else {
            panic!("text")
        };
        assert_eq!(
            list.selected_text(all.anchor, all.focus),
            "alpha beta\ngamma"
        );
        assert!(!all.is_empty());
    }

    #[test]
    fn a_page_without_text_has_no_selection() {
        let empty = DisplayListBuilder::new(Size {
            width: 1.0,
            height: 1.0,
        })
        .build();
        assert!(whole_page(&empty).is_none());
    }

    #[test]
    fn the_nearest_run_wins_by_line_first() {
        let list = list();
        let Ok(fonts) = Fonts::new() else { return };
        let below = position_at(&list, &fonts, Point { x: 500.0, y: 900.0 });
        assert_eq!(below.map(|p| p.run), Some(1));
        assert_eq!(below.map(|p| p.offset), Some(5));
        let left = position_at(&list, &fonts, Point { x: -50.0, y: 25.0 });
        assert_eq!(left, Some(TextPosition { run: 0, offset: 0 }));
    }

    #[test]
    fn a_selection_in_either_direction_highlights_the_same_span() {
        let list = list();
        let Ok(fonts) = Fonts::new() else { return };
        let Some((style, text)) = run(&list, 0) else {
            panic!("run")
        };
        let Some(font) = fonts.font(style.font, style.size) else {
            return;
        };
        let forward = Selection {
            anchor: TextPosition { run: 0, offset: 2 },
            focus: TextPosition { run: 0, offset: 5 },
        };
        let backward = Selection {
            anchor: forward.focus,
            focus: forward.anchor,
        };
        let a = highlight(&forward, 0, &style, text, &font);
        assert_eq!(a, highlight(&backward, 0, &style, text, &font));
        let Some((x0, x1)) = a else { panic!("span") };
        assert!(x0 > 10.0 && x1 > x0);
        assert!(highlight(&forward, 1, &style, text, &font).is_none());
    }

    #[test]
    fn offsets_land_on_character_boundaries() {
        let Ok(fonts) = Fonts::new() else { return };
        let Some(font) = fonts.font(lazywebview::FontId(0), 16.0) else {
            return;
        };
        let style = RunStyle {
            rect: Rect {
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 16.0,
            },
            font: lazywebview::FontId(0),
            size: 16.0,
            letter_spacing: 0.0,
            word_spacing: 0.0,
        };
        let text = "héllo wörld";
        for step in 0..120 {
            let at = offset_at(&font, text, &style, step as f32);
            assert!(text.is_char_boundary(at));
        }
        assert_eq!(offset_at(&font, text, &style, 0.0), 0);
        assert_eq!(offset_at(&font, text, &style, 9999.0), text.len());
    }
}
