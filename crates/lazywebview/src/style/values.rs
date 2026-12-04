//! One property's computed value from its specified value.

use std::collections::HashMap;

use crate::css::PropertyId;
use crate::css::value::{Keyword as K, LengthOrAuto, SpecifiedLength, Value};
use crate::geom::{Color, Edges};
use crate::limits::clamp_px;

use super::compute::{Context, Tables};
use super::computed::{
    BackgroundId, BackgroundSize, LengthAuto, LengthPercentage, LineHeight, MaxSize, VerticalAlign,
};
use super::keywords::*;
use super::{BackgroundImage, ComputedStyle, convert};

use PropertyId as P;

/// Interned `background-image`s: URLs by text, gradients by the value
/// they come from, so a rule applied to many elements adds one image.
#[derive(Default)]
pub struct Backgrounds {
    urls: HashMap<Box<str>, BackgroundId>,
    gradients: HashMap<usize, BackgroundId>,
}

/// A `<length-percentage>` with `em`, `rem` and viewport units resolved.
pub fn resolve(
    length: SpecifiedLength,
    style: &ComputedStyle,
    context: &Context<'_>,
) -> LengthPercentage {
    let [width, height] = context.size.viewport;
    // The root's own font size is known by now; only its `font-size` (in
    // `font::size`) resolves `rem` against the initial one.
    let root_font_size = if context.is_root {
        style.inherited.font_size
    } else {
        context.size.root_font_size
    };
    let px = length.px
        + length.em * style.inherited.font_size
        + length.rem * root_font_size
        + length.vw * width / 100.0
        + length.vh * height / 100.0;
    LengthPercentage {
        px: clamp_px(px),
        percent: clamp_px(length.percent),
    }
}

fn color(value: &Value, style: &ComputedStyle, context: &Context<'_>) -> Option<Color> {
    match value {
        Value::Color(color) => Some(*color),
        Value::Keyword(K::Currentcolor) => Some(style.inherited.color),
        Value::Keyword(K::WebkitLink) => Some(context.colors.link),
        Value::Keyword(K::InternalQuirkInherit) => Some(context.colors.text),
        _ => None,
    }
}

/// One side of `edges`, 0 (top) to 3 (left).
pub fn side_of<T: Copy>(edges: &Edges<T>, side: usize) -> T {
    match side {
        0 => edges.top,
        1 => edges.right,
        2 => edges.bottom,
        _ => edges.left,
    }
}

pub fn side_mut<T>(edges: &mut Edges<T>, side: usize) -> &mut T {
    match side {
        0 => &mut edges.top,
        1 => &mut edges.right,
        2 => &mut edges.bottom,
        _ => &mut edges.left,
    }
}

/// Which side a four-sided longhand sets, 0 (top) to 3 (left).
fn side(property: PropertyId) -> usize {
    match property {
        P::MarginTop | P::PaddingTop | P::BorderTopStyle | P::BorderTopColor | P::Top => 0,
        P::MarginRight | P::PaddingRight | P::BorderRightStyle | P::BorderRightColor | P::Right => {
            1
        }
        P::MarginBottom
        | P::PaddingBottom
        | P::BorderBottomStyle
        | P::BorderBottomColor
        | P::Bottom => 2,
        _ => 3,
    }
}

pub fn computed_value(
    property: PropertyId,
    value: &Value,
    source: &str,
    style: &mut ComputedStyle,
    context: &Context<'_>,
    tables: &mut Tables<'_>,
) {
    let keyword = match value {
        Value::Keyword(keyword) => Some(*keyword),
        _ => None,
    };
    let length = match value {
        Value::Length(length) => Some(resolve(*length, style, context)),
        _ => None,
    };
    // Only `calc()` lets a negative value through to these properties.
    let size = length.map(non_negative);
    let auto = |length: Option<LengthPercentage>| match (keyword, length) {
        (_, Some(length)) => Some(LengthAuto::Length(length)),
        (Some(K::Auto), _) => Some(LengthAuto::Auto),
        _ => None,
    };
    let inherited = &mut style.inherited;
    match property {
        P::Display => set(&mut style.display, keyword.and_then(convert::display)),
        P::Position => set(&mut style.position, keyword.and_then(convert::position)),
        P::Float => set(&mut style.float, keyword.and_then(convert::float)),
        P::Clear => set(&mut style.clear, keyword.and_then(convert::clear)),
        P::Visibility => set(
            &mut inherited.visibility,
            keyword.and_then(convert::visibility),
        ),
        P::OverflowX => set(&mut style.overflow_x, keyword.and_then(convert::overflow)),
        P::OverflowY => set(&mut style.overflow_y, keyword.and_then(convert::overflow)),
        P::BoxSizing => set(&mut style.box_sizing, keyword.and_then(convert::box_sizing)),
        P::Width => set(&mut style.width, auto(size)),
        P::Height => set(&mut style.height, auto(size)),
        P::MinWidth => set(&mut style.min_width, auto(size)),
        P::MinHeight => set(&mut style.min_height, auto(size)),
        P::MaxWidth => set(
            &mut style.max_width,
            size.map(MaxSize::Length).or(keyword.map(|_| MaxSize::None)),
        ),
        P::MaxHeight => set(
            &mut style.max_height,
            size.map(MaxSize::Length).or(keyword.map(|_| MaxSize::None)),
        ),
        P::MarginTop | P::MarginRight | P::MarginBottom | P::MarginLeft => {
            set(side_mut(&mut style.margin, side(property)), auto(length));
        }
        P::PaddingTop | P::PaddingRight | P::PaddingBottom | P::PaddingLeft => {
            set(side_mut(&mut style.padding, side(property)), size);
        }
        P::BorderTopStyle | P::BorderRightStyle | P::BorderBottomStyle | P::BorderLeftStyle => {
            set(
                side_mut(&mut style.border_style, side(property)),
                keyword.and_then(convert::line_style),
            );
        }
        P::BorderTopColor | P::BorderRightColor | P::BorderBottomColor | P::BorderLeftColor => {
            let resolved = color(value, style, context);
            set(side_mut(&mut style.border_color, side(property)), resolved);
        }
        P::BorderTopLeftRadius
        | P::BorderTopRightRadius
        | P::BorderBottomRightRadius
        | P::BorderBottomLeftRadius => {
            let corner = match property {
                P::BorderTopLeftRadius => 0,
                P::BorderTopRightRadius => 1,
                P::BorderBottomRightRadius => 2,
                _ => 3,
            };
            if let Value::Pair([LengthOrAuto::Length(h), LengthOrAuto::Length(v)]) = value {
                let radii = [h, v].map(|l| non_negative(resolve(*l, style, context)));
                if let Some(slot) = style.border_radius.get_mut(corner) {
                    *slot = radii;
                }
            }
        }
        P::BorderCollapse => set(
            &mut inherited.border_collapse,
            keyword.and_then(convert::border_collapse),
        ),
        P::CaptionSide => set(
            &mut inherited.caption_side,
            keyword.and_then(convert::caption_side),
        ),
        P::BorderSpacing => {
            let spacing = match value {
                Value::Pair([LengthOrAuto::Length(h), LengthOrAuto::Length(v)]) => {
                    Some([h, v].map(|l| non_negative(resolve(*l, style, context)).px))
                }
                Value::Length(_) => size.map(|l| [l.px, l.px]),
                _ => None,
            };
            set(&mut style.inherited.border_spacing, spacing);
        }
        P::TableLayout => set(
            &mut style.table_layout,
            keyword.and_then(convert::table_layout),
        ),
        P::VerticalAlign => {
            let aligned = match (keyword, length) {
                (Some(keyword), _) => convert::vertical_align(keyword),
                (None, Some(length)) => {
                    let line = style.line_height_px(style.inherited.font_size * 1.2);
                    Some(VerticalAlign::Px(clamp_px(
                        length.px + length.percent * line / 100.0,
                    )))
                }
                _ => None,
            };
            set(&mut style.vertical_align, aligned);
        }
        P::Color => {
            // `currentcolor` on `color` itself is `inherit`.
            let parent = context.parent.inherited.color;
            let resolved = match value {
                Value::Keyword(K::Currentcolor) => Some(parent),
                _ => color(value, style, context),
            };
            set(&mut style.inherited.color, resolved);
        }
        P::BackgroundColor => {
            let resolved = color(value, style, context);
            set(&mut style.background_color, resolved);
        }
        P::BackgroundImage => style.background_image = background_image(value, source, tables),
        P::BackgroundPositionX => set(&mut style.background_position[0], length),
        P::BackgroundPositionY => set(&mut style.background_position[1], length),
        P::BackgroundSize => {
            let size = match value {
                Value::Keyword(K::Cover) => Some(BackgroundSize::Cover),
                Value::Keyword(K::Contain) => Some(BackgroundSize::Contain),
                Value::Keyword(K::Auto) => Some(BackgroundSize::Auto),
                Value::Pair([width, height]) => {
                    let axis = |part: &LengthOrAuto| match part {
                        LengthOrAuto::Auto => LengthAuto::Auto,
                        LengthOrAuto::Length(l) => {
                            LengthAuto::Length(non_negative(resolve(*l, style, context)))
                        }
                    };
                    Some(BackgroundSize::Explicit(axis(width), axis(height)))
                }
                _ => None,
            };
            set(&mut style.background_size, size);
        }
        P::BackgroundRepeat => {
            let repeat = match keyword {
                Some(K::Repeat) => Some([true, true]),
                Some(K::RepeatX) => Some([true, false]),
                Some(K::RepeatY) => Some([false, true]),
                Some(K::NoRepeat) => Some([false, false]),
                _ => None,
            };
            set(&mut style.background_repeat, repeat);
        }
        P::Opacity => {
            if let Value::Number(opacity) = value {
                style.opacity = if opacity.is_nan() {
                    1.0
                } else {
                    opacity.clamp(0.0, 1.0)
                };
            }
        }
        P::FontStyle => set(
            &mut inherited.font_style,
            keyword.and_then(convert::font_style),
        ),
        P::LineHeight => {
            let height = match value {
                Value::Keyword(K::Normal) => Some(LineHeight::Normal),
                Value::Number(factor) => Some(LineHeight::Number(clamp_px(*factor))),
                _ => length.map(|l| {
                    let px = l.px + l.percent * inherited.font_size / 100.0;
                    LineHeight::Px(clamp_px(px.max(0.0)))
                }),
            };
            set(&mut style.inherited.line_height, height);
        }
        P::Direction => set(
            &mut inherited.direction,
            keyword.and_then(convert::direction),
        ),
        P::TextAlign => {
            let parent = context.parent.inherited.text_align;
            let align = match keyword {
                Some(K::MatchParent) => Some(parent),
                Some(K::InternalCenter) if parent == TextAlign::Start => Some(TextAlign::Center),
                Some(K::InternalCenter) => Some(parent),
                Some(keyword) => convert::text_align(keyword),
                None => None,
            };
            set(&mut inherited.text_align, align);
        }
        P::TextIndent => set(&mut inherited.text_indent, length),
        P::TextDecorationLine => {
            if let Value::Decoration(lines) = value {
                style.text_decoration_line = TextDecorationLine {
                    underline: lines.underline,
                    overline: lines.overline,
                    line_through: lines.line_through,
                };
            }
        }
        P::TextTransform => set(
            &mut inherited.text_transform,
            keyword.and_then(convert::text_transform),
        ),
        P::LetterSpacing => set(&mut inherited.letter_spacing, length.map(|l| l.px)),
        P::WordSpacing => set(&mut inherited.word_spacing, length.map(|l| l.px)),
        P::WhiteSpace => set(
            &mut inherited.white_space,
            keyword.and_then(convert::white_space),
        ),
        P::WordBreak => set(
            &mut inherited.word_break,
            keyword.and_then(convert::word_break),
        ),
        P::OverflowWrap => set(
            &mut inherited.overflow_wrap,
            keyword.and_then(convert::overflow_wrap),
        ),
        P::ListStyleType => set(
            &mut inherited.list_style_type,
            keyword.and_then(convert::list_style_type),
        ),
        P::ListStylePosition => {
            set(
                &mut inherited.list_style_position,
                keyword.and_then(convert::list_style_position),
            );
        }
        P::ObjectFit => set(&mut style.object_fit, keyword.and_then(convert::object_fit)),
        P::Top | P::Right | P::Bottom | P::Left => {
            set(side_mut(&mut style.inset, side(property)), auto(length));
        }
        P::ZIndex => match (keyword, value) {
            (Some(K::Auto), _) => style.z_index = None,
            (_, Value::Number(z)) => style.z_index = Some(z.clamp(-1e9, 1e9) as i32),
            _ => {}
        },
        P::TextOverflow => set(
            &mut style.text_overflow,
            keyword.and_then(convert::text_overflow),
        ),
        P::EmptyCells => set(
            &mut inherited.empty_cells,
            keyword.and_then(convert::empty_cells),
        ),
        P::FontFamily | P::FontSize | P::FontWeight => {}
        P::BorderTopWidth | P::BorderRightWidth | P::BorderBottomWidth | P::BorderLeftWidth => {}
    }
}

/// A length clamped at 0 where its sign is known without layout: a mix of
/// px and % is left for layout to clamp.
fn non_negative(length: LengthPercentage) -> LengthPercentage {
    if length.percent == 0.0 {
        LengthPercentage {
            px: length.px.max(0.0),
            ..length
        }
    } else if length.px == 0.0 {
        LengthPercentage {
            percent: length.percent.max(0.0),
            ..length
        }
    } else {
        length
    }
}

fn set<T>(slot: &mut T, value: Option<T>) {
    if let Some(value) = value {
        *slot = value;
    }
}

fn background_image(value: &Value, source: &str, tables: &mut Tables<'_>) -> Option<BackgroundId> {
    let styles = &mut *tables.styles;
    let backgrounds = &mut *tables.backgrounds;
    let next = BackgroundId(u32::try_from(styles.backgrounds.len()).ok()?);
    match value {
        Value::Url(range) => {
            let url = range.of(source);
            if let Some(&id) = backgrounds.urls.get(url) {
                return Some(id);
            }
            styles.backgrounds.push(BackgroundImage::Url(url.into()));
            backgrounds.urls.insert(url.into(), next);
            Some(next)
        }
        Value::LinearGradient(gradient) => {
            // The address only finds a candidate: a `style=` value is freed
            // after its element, and its address reused by the next one's.
            let key = std::ptr::from_ref::<crate::css::value::Gradient>(gradient) as usize;
            if let Some(&id) = backgrounds.gradients.get(&key) {
                let same = matches!(
                    styles.backgrounds.get(id.0 as usize),
                    Some(BackgroundImage::LinearGradient(known)) if known == &**gradient
                );
                if same {
                    return Some(id);
                }
            }
            styles
                .backgrounds
                .push(BackgroundImage::LinearGradient((**gradient).clone()));
            backgrounds.gradients.insert(key, next);
            Some(next)
        }
        _ => None,
    }
}
