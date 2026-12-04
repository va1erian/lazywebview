//! The font longhands' values and the `font` shorthand.

use cssparser::{Parser, Token};

use super::font_family;
use super::length::{LengthRules, parse_length, parse_number};
use super::longhand::FONT_SIZES;
use super::property::PropertyId;
use super::tokens::{Context, PResult, expect_keyword, invalid, try_keyword};
use super::value::{Keyword, SpecifiedLength, TextRange, Value};

use Keyword as K;
use PropertyId as P;

/// `font-family`, kept as the range of text it spans: the cascade
/// normalises it once per distinct family list.
pub fn font_family_value(input: &mut Parser<'_>, context: Context<'_>) -> PResult<Value> {
    let start = input.position().byte_index();
    font_family::validate(input)?;
    let end = input.position().byte_index();
    let text = context.source.get(start..end).unwrap_or("").trim();
    TextRange::within(context.source, text).map_or_else(invalid, |r| Ok(Value::FontFamily(r)))
}

pub fn font_weight(input: &mut Parser<'_>) -> PResult<Value> {
    if let Some(keyword) = try_keyword(input, &[K::Normal, K::Bold, K::Bolder, K::Lighter]) {
        return Ok(Value::Keyword(keyword));
    }
    match parse_number(input)? {
        weight if (1.0..=1000.0).contains(&weight) => Ok(Value::Number(weight)),
        _ => invalid(),
    }
}

pub fn font_style(input: &mut Parser<'_>) -> PResult<Value> {
    let style = expect_keyword(input, &[K::Normal, K::Italic, K::Oblique])?;
    if style == K::Oblique {
        // `oblique 10deg`: the angle is not drawn differently from italic.
        let _ = input.try_parse(|i| match i.next()? {
            Token::Dimension { .. } => Ok(()),
            _ => invalid(),
        });
    }
    Ok(Value::Keyword(style))
}

pub fn line_height(input: &mut Parser<'_>) -> PResult<Value> {
    if let Some(normal) = try_keyword(input, &[K::Normal]) {
        return Ok(Value::Keyword(normal));
    }
    if let Ok(number) = input.try_parse(parse_number) {
        return if number >= 0.0 {
            Ok(Value::Number(number))
        } else {
            invalid()
        };
    }
    parse_length(input, LengthRules::NON_NEGATIVE).map(Value::Length)
}

/// `font: [style || variant || weight || stretch]? size [/ line-height]?
/// family`, or a system font keyword.
pub fn font(
    input: &mut Parser<'_>,
    context: Context<'_>,
    emit: &mut dyn FnMut(PropertyId, Value),
) -> PResult<()> {
    if let Ok(()) = input.try_parse(system_font) {
        emit(P::FontStyle, Value::Keyword(K::Normal));
        emit(P::FontWeight, Value::Keyword(K::Normal));
        // Chrome's form-control font on Windows: 13.333px.
        emit(P::FontSize, Value::Length(SpecifiedLength::px(40.0 / 3.0)));
        emit(P::LineHeight, Value::Keyword(K::Normal));
        return Ok(());
    }
    let mut style = None;
    let mut weight = None;
    for _ in 0..4 {
        // `normal` may stand for any of the four; it changes nothing.
        if input
            .try_parse(|i| i.expect_ident_matching("normal"))
            .is_ok()
        {
            continue;
        }
        if style.is_none()
            && let Some(keyword) = try_keyword(input, &[K::Italic, K::Oblique])
        {
            style = Some(keyword);
            continue;
        }
        if weight.is_none()
            && let Ok(value) = input.try_parse(font_weight)
        {
            weight = Some(value);
            continue;
        }
        if input.try_parse(variant_or_stretch).is_ok() {
            continue;
        }
        break;
    }
    let size = match try_keyword(input, FONT_SIZES) {
        Some(keyword) => Value::Keyword(keyword),
        None => Value::Length(parse_length(
            input,
            LengthRules::NON_NEGATIVE.quirky(context.mode.quirks),
        )?),
    };
    let height = if input.try_parse(|i| i.expect_delim('/')).is_ok() {
        line_height(input)?
    } else {
        Value::Keyword(K::Normal)
    };
    let family = font_family_value(input, context)?;
    emit(P::FontStyle, Value::Keyword(style.unwrap_or(K::Normal)));
    emit(P::FontWeight, weight.unwrap_or(Value::Keyword(K::Normal)));
    emit(P::FontSize, size);
    emit(P::LineHeight, height);
    emit(P::FontFamily, family);
    Ok(())
}

fn system_font(input: &mut Parser<'_>) -> PResult<()> {
    let ident = input.expect_ident_cloned()?;
    let fonts = [
        "caption",
        "icon",
        "menu",
        "message-box",
        "small-caption",
        "status-bar",
        "-webkit-small-control",
        "-webkit-control",
        "-webkit-mini-control",
    ];
    if fonts.iter().any(|f| ident.eq_ignore_ascii_case(f)) && input.is_exhausted() {
        Ok(())
    } else {
        invalid()
    }
}

/// `small-caps` and the `font-stretch` keywords: valid in `font`, not
/// drawn by the engine.
fn variant_or_stretch(input: &mut Parser<'_>) -> PResult<()> {
    let ident = input.expect_ident_cloned()?;
    let known = [
        "small-caps",
        "ultra-condensed",
        "extra-condensed",
        "condensed",
        "semi-condensed",
        "semi-expanded",
        "expanded",
        "extra-expanded",
        "ultra-expanded",
    ];
    if known.iter().any(|k| ident.eq_ignore_ascii_case(k)) {
        Ok(())
    } else {
        invalid()
    }
}
