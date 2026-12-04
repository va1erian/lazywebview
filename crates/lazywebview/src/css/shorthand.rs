//! Shorthand properties, expanded into their longhands at parse time so
//! the cascade only sees longhands.
//!
//! A shorthand sets every longhand it covers: what it does not name goes
//! back to its initial value (`border: 1px solid` makes the colour
//! `currentcolor`), as CSS requires.

use cssparser::Parser;

use super::Declaration;
use super::color::parse_color;
use super::font::font;
use super::image::{PositionItem, parse_image, position_item, resolve_position};
use super::length::{LengthRules, parse_length};
use super::longhand::{LINE_STYLES, line_width, list_style_type};
use super::property::PropertyId;
use super::tokens::{Context, PResult, expect_keyword, invalid, lower, try_keyword};
use super::value::{Keyword, LengthOrAuto, SpecifiedLength, Value};

use Keyword as K;
use PropertyId as P;

/// A shorthand the parser expands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shorthand {
    Margin,
    Padding,
    MarginInline,
    MarginBlock,
    PaddingInline,
    PaddingBlock,
    BorderWidth,
    BorderStyle,
    BorderColor,
    Border,
    BorderTop,
    BorderRight,
    BorderBottom,
    BorderLeft,
    BorderRadius,
    Background,
    BackgroundPosition,
    Font,
    ListStyle,
    TextDecoration,
    Overflow,
    /// `white-space-collapse`, folded into `white-space` on the assumption
    /// that `text-wrap-mode` keeps its initial `wrap`.
    WhiteSpaceCollapse,
}

const MARGINS: [PropertyId; 4] = [P::MarginTop, P::MarginRight, P::MarginBottom, P::MarginLeft];
const PADDINGS: [PropertyId; 4] = [
    P::PaddingTop,
    P::PaddingRight,
    P::PaddingBottom,
    P::PaddingLeft,
];
const WIDTHS: [PropertyId; 4] = [
    P::BorderTopWidth,
    P::BorderRightWidth,
    P::BorderBottomWidth,
    P::BorderLeftWidth,
];
const STYLES: [PropertyId; 4] = [
    P::BorderTopStyle,
    P::BorderRightStyle,
    P::BorderBottomStyle,
    P::BorderLeftStyle,
];
const COLORS: [PropertyId; 4] = [
    P::BorderTopColor,
    P::BorderRightColor,
    P::BorderBottomColor,
    P::BorderLeftColor,
];
const RADII: [PropertyId; 4] = [
    P::BorderTopLeftRadius,
    P::BorderTopRightRadius,
    P::BorderBottomRightRadius,
    P::BorderBottomLeftRadius,
];
const BORDER: [PropertyId; 12] = [
    P::BorderTopWidth,
    P::BorderRightWidth,
    P::BorderBottomWidth,
    P::BorderLeftWidth,
    P::BorderTopStyle,
    P::BorderRightStyle,
    P::BorderBottomStyle,
    P::BorderLeftStyle,
    P::BorderTopColor,
    P::BorderRightColor,
    P::BorderBottomColor,
    P::BorderLeftColor,
];
const BACKGROUND: [PropertyId; 6] = [
    P::BackgroundColor,
    P::BackgroundImage,
    P::BackgroundPositionX,
    P::BackgroundPositionY,
    P::BackgroundSize,
    P::BackgroundRepeat,
];
const FONT: [PropertyId; 5] = [
    P::FontStyle,
    P::FontWeight,
    P::FontSize,
    P::LineHeight,
    P::FontFamily,
];

impl Shorthand {
    /// The shorthand a lower-cased name names, prefixed aliases included.
    pub fn from_name(name: &str) -> Option<Shorthand> {
        use Shorthand as S;
        Some(match name {
            "margin" => S::Margin,
            "padding" => S::Padding,
            "margin-inline" => S::MarginInline,
            "margin-block" => S::MarginBlock,
            "padding-inline" => S::PaddingInline,
            "padding-block" => S::PaddingBlock,
            "border-width" => S::BorderWidth,
            "border-style" => S::BorderStyle,
            "border-color" => S::BorderColor,
            "border" => S::Border,
            "border-top" => S::BorderTop,
            "border-right" => S::BorderRight,
            "border-bottom" => S::BorderBottom,
            "border-left" => S::BorderLeft,
            "border-radius" | "-webkit-border-radius" | "-moz-border-radius" => S::BorderRadius,
            "background" => S::Background,
            "background-position" => S::BackgroundPosition,
            "font" => S::Font,
            "list-style" => S::ListStyle,
            "text-decoration" | "-webkit-text-decoration" => S::TextDecoration,
            "overflow" => S::Overflow,
            "white-space-collapse" => S::WhiteSpaceCollapse,
            _ => return None,
        })
    }

    /// Every longhand it sets.
    pub fn longhands(self) -> &'static [PropertyId] {
        use Shorthand as S;
        match self {
            S::Margin => &MARGINS,
            S::Padding => &PADDINGS,
            S::MarginInline => &[P::MarginLeft, P::MarginRight],
            S::MarginBlock => &[P::MarginTop, P::MarginBottom],
            S::PaddingInline => &[P::PaddingLeft, P::PaddingRight],
            S::PaddingBlock => &[P::PaddingTop, P::PaddingBottom],
            S::BorderWidth => &WIDTHS,
            S::BorderStyle => &STYLES,
            S::BorderColor => &COLORS,
            S::Border => &BORDER,
            S::BorderTop => &[P::BorderTopWidth, P::BorderTopStyle, P::BorderTopColor],
            S::BorderRight => &[
                P::BorderRightWidth,
                P::BorderRightStyle,
                P::BorderRightColor,
            ],
            S::BorderBottom => &[
                P::BorderBottomWidth,
                P::BorderBottomStyle,
                P::BorderBottomColor,
            ],
            S::BorderLeft => &[P::BorderLeftWidth, P::BorderLeftStyle, P::BorderLeftColor],
            S::BorderRadius => &RADII,
            S::Background => &BACKGROUND,
            S::BackgroundPosition => &[P::BackgroundPositionX, P::BackgroundPositionY],
            S::Font => &FONT,
            S::ListStyle => &[P::ListStyleType, P::ListStylePosition],
            S::TextDecoration => &[P::TextDecorationLine],
            S::Overflow => &[P::OverflowX, P::OverflowY],
            S::WhiteSpaceCollapse => &[P::WhiteSpace],
        }
    }

    /// Parses the shorthand's value, appending its longhands to `out`.
    pub fn parse(
        self,
        input: &mut Parser<'_>,
        context: Context<'_>,
        out: &mut Vec<Declaration>,
    ) -> PResult<()> {
        use Shorthand as S;
        let quirks = context.mode.quirks;
        let margin = |i: &mut Parser<'_>| -> PResult<Value> {
            if try_keyword(i, &[K::Auto]).is_some() {
                return Ok(Value::Keyword(K::Auto));
            }
            parse_length(i, LengthRules::ANY.quirky(quirks)).map(Value::Length)
        };
        let padding = |i: &mut Parser<'_>| {
            parse_length(i, LengthRules::NON_NEGATIVE.quirky(quirks)).map(Value::Length)
        };
        let mut emit = |property, value| out.push(Declaration::new(property, value));
        match self {
            S::Margin => four_sides(input, &MARGINS, margin, &mut emit),
            S::Padding => four_sides(input, &PADDINGS, padding, &mut emit),
            S::MarginInline | S::MarginBlock => {
                two_sides(input, self.longhands(), margin, &mut emit)
            }
            S::PaddingInline | S::PaddingBlock => {
                two_sides(input, self.longhands(), padding, &mut emit)
            }
            S::BorderWidth => four_sides(input, &WIDTHS, |i| line_width(i, quirks), &mut emit),
            S::BorderStyle => four_sides(input, &STYLES, style, &mut emit),
            S::BorderColor => four_sides(input, &COLORS, |i| parse_color(i, context), &mut emit),
            S::Border => border(input, context, &[0, 1, 2, 3], &mut emit),
            S::BorderTop => border(input, context, &[0], &mut emit),
            S::BorderRight => border(input, context, &[1], &mut emit),
            S::BorderBottom => border(input, context, &[2], &mut emit),
            S::BorderLeft => border(input, context, &[3], &mut emit),
            S::BorderRadius => border_radius(input, &mut emit),
            S::Background => super::background::background(input, context, &mut emit),
            S::BackgroundPosition => {
                let (x, y) = position(input, quirks)?;
                emit(P::BackgroundPositionX, Value::Length(x));
                emit(P::BackgroundPositionY, Value::Length(y));
                Ok(())
            }
            S::Font => font(input, context, &mut emit),
            S::ListStyle => list_style(input, context, &mut emit),
            S::TextDecoration => text_decoration(input, context, &mut emit),
            S::Overflow => {
                let x = super::longhand::parse_longhand(P::OverflowX, input, context)?;
                let y = match input
                    .try_parse(|i| super::longhand::parse_longhand(P::OverflowY, i, context))
                {
                    Ok(y) => y,
                    Err(_) => x.clone(),
                };
                emit(P::OverflowX, x);
                emit(P::OverflowY, y);
                Ok(())
            }
            S::WhiteSpaceCollapse => {
                let ident = input.expect_ident_cloned()?;
                let mut buffer = [0; 40];
                let white_space = match lower(&ident, &mut buffer).unwrap_or("") {
                    "collapse" => K::Normal,
                    "preserve" | "preserve-spaces" => K::PreWrap,
                    "preserve-breaks" => K::PreLine,
                    "break-spaces" => K::BreakSpaces,
                    _ => return invalid(),
                };
                emit(P::WhiteSpace, Value::Keyword(white_space));
                Ok(())
            }
        }
    }
}

type Emit<'a> = dyn FnMut(PropertyId, Value) + 'a;

fn style(input: &mut Parser<'_>) -> PResult<Value> {
    expect_keyword(input, LINE_STYLES).map(Value::Keyword)
}

/// One to four values for top, right, bottom, left (CSS box-side
/// shorthand rules).
fn four_sides(
    input: &mut Parser<'_>,
    sides: &[PropertyId; 4],
    mut parse: impl FnMut(&mut Parser<'_>) -> PResult<Value>,
    emit: &mut Emit<'_>,
) -> PResult<()> {
    let top = parse(input)?;
    let right = input.try_parse(&mut parse).ok();
    let bottom = right
        .as_ref()
        .and_then(|_| input.try_parse(&mut parse).ok());
    let left = bottom
        .as_ref()
        .and_then(|_| input.try_parse(&mut parse).ok());
    let right = right.unwrap_or_else(|| top.clone());
    let bottom = bottom.unwrap_or_else(|| top.clone());
    let left = left.unwrap_or_else(|| right.clone());
    for (&side, value) in sides.iter().zip([top, right, bottom, left]) {
        emit(side, value);
    }
    Ok(())
}

/// One or two values for a logical pair (`margin-inline`: start, end).
fn two_sides(
    input: &mut Parser<'_>,
    sides: &[PropertyId],
    mut parse: impl FnMut(&mut Parser<'_>) -> PResult<Value>,
    emit: &mut Emit<'_>,
) -> PResult<()> {
    let first = parse(input)?;
    let second = input
        .try_parse(&mut parse)
        .unwrap_or_else(|_| first.clone());
    for (&side, value) in sides.iter().zip([first, second]) {
        emit(side, value);
    }
    Ok(())
}

/// `border` and `border-<side>`: `<width> || <style> || <color>`, each at
/// most once, for the sides given (0 top … 3 left).
fn border(
    input: &mut Parser<'_>,
    context: Context<'_>,
    sides: &[usize],
    emit: &mut Emit<'_>,
) -> PResult<()> {
    let mut width = None;
    let mut line = None;
    let mut color = None;
    loop {
        if width.is_none()
            && let Ok(value) = input.try_parse(|i| line_width(i, context.mode.quirks))
        {
            width = Some(value);
        } else if line.is_none()
            && let Ok(value) = input.try_parse(style)
        {
            line = Some(value);
        } else if color.is_none()
            && let Ok(value) = input.try_parse(|i| parse_color(i, context))
        {
            color = Some(value);
        } else {
            break;
        }
    }
    if width.is_none() && line.is_none() && color.is_none() {
        return invalid();
    }
    let width = width.unwrap_or(Value::Keyword(K::Medium));
    let line = line.unwrap_or(Value::Keyword(K::None));
    let color = color.unwrap_or(Value::Keyword(K::Currentcolor));
    for &side in sides {
        let (Some(&w), Some(&s), Some(&c)) = (WIDTHS.get(side), STYLES.get(side), COLORS.get(side))
        else {
            continue;
        };
        emit(w, width.clone());
        emit(s, line.clone());
        emit(c, color.clone());
    }
    Ok(())
}

/// `border-radius: h{1,4} [/ v{1,4}]`.
fn border_radius(input: &mut Parser<'_>, emit: &mut Emit<'_>) -> PResult<()> {
    let horizontal = radii(input)?;
    let vertical = if input.try_parse(|i| i.expect_delim('/')).is_ok() {
        radii(input)?
    } else {
        horizontal
    };
    for ((&corner, h), v) in RADII.iter().zip(horizontal).zip(vertical) {
        emit(
            corner,
            Value::Pair([LengthOrAuto::Length(h), LengthOrAuto::Length(v)]),
        );
    }
    Ok(())
}

/// One to four radii in corner order: top-left, top-right, bottom-right,
/// bottom-left.
fn radii(input: &mut Parser<'_>) -> PResult<[SpecifiedLength; 4]> {
    let parse = |i: &mut Parser<'_>| parse_length(i, LengthRules::NON_NEGATIVE);
    let a = parse(input)?;
    let b = input.try_parse(parse).ok();
    let c = b.and_then(|_| input.try_parse(parse).ok());
    let d = c.and_then(|_| input.try_parse(parse).ok());
    let b = b.unwrap_or(a);
    let c = c.unwrap_or(a);
    let d = d.unwrap_or(b);
    Ok([a, b, c, d])
}

/// A `background-position`: one to four items.
pub fn position(
    input: &mut Parser<'_>,
    quirks: bool,
) -> PResult<(SpecifiedLength, SpecifiedLength)> {
    let mut items = [PositionItem::Keyword(K::Center); 4];
    let mut count = 0;
    for slot in &mut items {
        let Some(item) = position_item(input, quirks) else {
            break;
        };
        *slot = item;
        count += 1;
    }
    items
        .get(..count)
        .and_then(resolve_position)
        .map_or_else(invalid, Ok)
}

/// `list-style: <type> || <position> || <image>`; `none` sets the type.
fn list_style(input: &mut Parser<'_>, context: Context<'_>, emit: &mut Emit<'_>) -> PResult<()> {
    let mut kind = None;
    let mut position = None;
    let mut image = None;
    let mut nones = 0;
    loop {
        if input.try_parse(|i| i.expect_ident_matching("none")).is_ok() {
            nones += 1;
        } else if position.is_none()
            && let Some(keyword) = try_keyword(input, &[K::Inside, K::Outside])
        {
            position = Some(keyword);
        } else if image.is_none()
            && let Ok(value) = input.try_parse(|i| parse_image(i, context))
        {
            image = Some(value);
        } else if kind.is_none()
            && let Ok(value) = input.try_parse(list_style_type)
        {
            kind = Some(value);
        } else {
            break;
        }
    }
    if nones > 2 || (nones == 0 && kind.is_none() && position.is_none() && image.is_none()) {
        return invalid();
    }
    let kind = match (kind, nones) {
        (Some(_), 2) => return invalid(),
        (Some(kind), _) => kind,
        (None, 0) => Value::Keyword(K::Disc),
        (None, _) => Value::Keyword(K::None),
    };
    emit(P::ListStyleType, kind);
    emit(
        P::ListStylePosition,
        Value::Keyword(position.unwrap_or(K::Outside)),
    );
    Ok(())
}

/// `text-decoration: <line> || <style> || <color> || <thickness>`; only
/// the line is kept (paint draws solid lines in the text colour).
fn text_decoration(
    input: &mut Parser<'_>,
    context: Context<'_>,
    emit: &mut Emit<'_>,
) -> PResult<()> {
    let mut line = None;
    let mut decoration_style = false;
    let mut color = false;
    let mut thickness = false;
    loop {
        if line.is_none()
            && let Ok(value) = input
                .try_parse(|i| super::longhand::parse_longhand(P::TextDecorationLine, i, context))
        {
            line = Some(value);
        } else if !decoration_style
            && input
                .try_parse(|i| {
                    let ident = i.expect_ident_cloned()?;
                    let styles = ["solid", "double", "dotted", "dashed", "wavy"];
                    if styles.iter().any(|s| ident.eq_ignore_ascii_case(s)) {
                        Ok(())
                    } else {
                        invalid()
                    }
                })
                .is_ok()
        {
            decoration_style = true;
        } else if !color && input.try_parse(|i| parse_color(i, context)).is_ok() {
            color = true;
        } else if !thickness
            && input
                .try_parse(|i| {
                    if i.try_parse(|i| i.expect_ident_matching("from-font"))
                        .is_ok()
                    {
                        return Ok(());
                    }
                    parse_length(i, LengthRules::NON_NEGATIVE).map(|_| ())
                })
                .is_ok()
        {
            thickness = true;
        } else {
            break;
        }
    }
    if line.is_none() && !decoration_style && !color && !thickness {
        return invalid();
    }
    let none = Value::Decoration(super::value::DecorationLines::default());
    emit(P::TextDecorationLine, line.unwrap_or(none));
    Ok(())
}
