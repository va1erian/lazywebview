//! `<color>`: hex, named and system colours, `rgb[a]()`, `hsl[a]()`,
//! `transparent`, `currentcolor`, and quirks mode's hashless hex.

use cssparser::{Parser, Token};

use super::length::{parse_number, parse_number_or_percentage};
use super::named_colors::named_color;
use super::tokens::{Context, PResult, invalid, lower};
use super::value::{Keyword, Value};
use crate::geom::Color;

/// A colour value: [`Value::Color`], or the keywords the cascade resolves
/// (`currentcolor`, `-webkit-link`, and in the UA sheet
/// `-internal-quirk-inherit`).
pub fn parse_color(input: &mut Parser<'_>, context: Context<'_>) -> PResult<Value> {
    let start = input.state();
    let token = input.next()?.clone();
    let parsed = match &token {
        Token::Hash(hex) | Token::IDHash(hex) => hex_color(hex).map(Value::Color),
        Token::Ident(ident) => ident_color(ident, context),
        Token::Function(name) => {
            let name = name.clone();
            return input.parse_nested_block(|input| color_function(&name, input));
        }
        _ => None,
    };
    if let Some(value) = parsed {
        return Ok(value);
    }
    if context.mode.quirks {
        input.reset(&start);
        return quirky_hex(input).map(Value::Color);
    }
    invalid()
}

fn rgb(packed: u32) -> Color {
    let [_, r, g, b] = packed.to_be_bytes();
    Color { r, g, b, a: 255 }
}

/// `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`.
pub fn hex_color(hex: &str) -> Option<Color> {
    let digit = |c: u8| (c as char).to_digit(16).and_then(|d| u8::try_from(d).ok());
    let digits: Option<Vec<u8>> = hex.bytes().map(digit).collect();
    let digits = digits?;
    let pair = |hi: u8, lo: u8| hi * 16 + lo;
    let (r, g, b, a) = match digits.as_slice() {
        [r, g, b] => (r * 17, g * 17, b * 17, 255),
        [r, g, b, a] => (r * 17, g * 17, b * 17, a * 17),
        [r1, r2, g1, g2, b1, b2] => (pair(*r1, *r2), pair(*g1, *g2), pair(*b1, *b2), 255),
        [r1, r2, g1, g2, b1, b2, a1, a2] => (
            pair(*r1, *r2),
            pair(*g1, *g2),
            pair(*b1, *b2),
            pair(*a1, *a2),
        ),
        _ => return None,
    };
    Some(Color { r, g, b, a })
}

fn ident_color(ident: &str, context: Context<'_>) -> Option<Value> {
    let mut buffer = [0; 40];
    let name = lower(ident, &mut buffer)?;
    if let Some(packed) = named_color(name) {
        return Some(Value::Color(rgb(packed)));
    }
    let keyword = match name {
        "transparent" => {
            return Some(Value::Color(Color {
                r: 0,
                g: 0,
                b: 0,
                a: 0,
            }));
        }
        "currentcolor" => Keyword::Currentcolor,
        "-webkit-link" => Keyword::WebkitLink,
        "-internal-quirk-inherit" if context.mode.user_agent => Keyword::InternalQuirkInherit,
        _ => return system_color(name).map(|packed| Value::Color(rgb(packed))),
    };
    Some(Value::Keyword(keyword))
}

/// CSS Color 4 system colours, as Chrome draws them in a light scheme.
fn system_color(name: &str) -> Option<u32> {
    Some(match name {
        "canvas" | "window" | "field" => 0xffffff,
        "canvastext" | "windowtext" | "fieldtext" | "buttontext" | "marktext" | "highlighttext" => {
            0x000000
        }
        "linktext" => 0x0000ee,
        "visitedtext" => 0x551a8b,
        "activetext" => 0xff0000,
        "buttonface" => 0xefefef,
        "buttonborder" => 0x767676,
        "threedface" => 0xf0f0f0,
        "graytext" => 0x808080,
        "mark" => 0xffff00,
        "highlight" => 0xb5d5ff,
        _ => return None,
    })
}

/// A quirks-mode colour without its `#`: `color: ff0000`, `color: 333`
/// (Chrome pads a number token to six digits first, so that is
/// `#000333`).
fn quirky_hex(input: &mut Parser<'_>) -> PResult<Color> {
    let mut digits = String::new();
    match input.next()?.clone() {
        Token::Ident(ident) => digits.push_str(&ident),
        Token::Number {
            int_value: Some(value),
            ..
        } if (0..1_000_000).contains(&value) => digits = pad_to_six(value.to_string()),
        Token::Dimension {
            int_value: Some(value),
            unit,
            ..
        } if (0..1_000_000).contains(&value) => digits = pad_to_six(format!("{value}{unit}")),
        _ => return invalid(),
    }
    match digits.len() {
        3 | 6 => hex_color(&digits).map_or_else(invalid, Ok),
        _ => invalid(),
    }
}

fn pad_to_six(digits: String) -> String {
    format!("{digits:0>6}")
}

/// `rgb()`, `rgba()`, `hsl()`, `hsla()`: legacy comma syntax or the modern
/// space-separated one with `/ alpha`.
fn color_function(name: &str, input: &mut Parser<'_>) -> PResult<Value> {
    let is = |candidate: &str| name.eq_ignore_ascii_case(candidate);
    let hsl = if is("rgb") || is("rgba") {
        false
    } else if is("hsl") || is("hsla") {
        true
    } else {
        return invalid();
    };
    let first = if hsl { hue(input)? } else { channel(input)? };
    let legacy = input.try_parse(|input| input.expect_comma()).is_ok();
    let next = |input: &mut Parser<'_>, index: usize| -> PResult<f32> {
        if legacy && index > 0 {
            input.expect_comma()?;
        }
        if hsl {
            saturation_or_lightness(input)
        } else {
            channel(input)
        }
    };
    let second = next(input, 0)?;
    let third = next(input, 1)?;
    let alpha = if input.is_exhausted() {
        1.0
    } else {
        if legacy {
            input.expect_comma()?;
        } else {
            input.expect_delim('/')?;
        }
        parse_number_or_percentage(input)?
    };
    let [r, g, b] = if hsl {
        hsl_to_rgb(first, second, third)
    } else {
        [first, second, third]
    };
    Ok(Value::Color(Color {
        r: to_byte(r),
        g: to_byte(g),
        b: to_byte(b),
        a: to_byte(alpha * 255.0),
    }))
}

/// A saturation or lightness as a fraction: a percentage, or in the modern
/// syntax a number out of 100.
fn saturation_or_lightness(input: &mut Parser<'_>) -> PResult<f32> {
    if let Ok(fraction) = input.try_parse(|input| input.expect_percentage()) {
        return Ok(fraction);
    }
    parse_number(input).map(|number| number / 100.0)
}

/// An `rgb()` channel on the 0–255 scale.
fn channel(input: &mut Parser<'_>) -> PResult<f32> {
    if let Ok(fraction) = input.try_parse(|input| input.expect_percentage()) {
        return Ok(fraction * 255.0);
    }
    if input
        .try_parse(|input| input.expect_ident_matching("none"))
        .is_ok()
    {
        return Ok(0.0);
    }
    parse_number(input)
}

/// A hue in degrees: a number or an angle.
fn hue(input: &mut Parser<'_>) -> PResult<f32> {
    match input.next()?.clone() {
        Token::Number { value, .. } => Ok(value),
        Token::Dimension { value, unit, .. } => {
            let mut buffer = [0; 40];
            match lower(&unit, &mut buffer) {
                Some("deg") => Ok(value),
                Some("rad") => Ok(value.to_degrees()),
                Some("grad") => Ok(value * 0.9),
                Some("turn") => Ok(value * 360.0),
                _ => invalid(),
            }
        }
        _ => invalid(),
    }
}

/// CSS Color 4 §7.1, on 0–255 channels.
fn hsl_to_rgb(hue: f32, saturation: f32, lightness: f32) -> [f32; 3] {
    let (s, l) = (saturation.clamp(0.0, 1.0), lightness.clamp(0.0, 1.0));
    let h = hue.rem_euclid(360.0);
    let f = |n: f32| {
        let k = (n + h / 30.0) % 12.0;
        let a = s * l.min(1.0 - l);
        l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    [f(0.0) * 255.0, f(8.0) * 255.0, f(4.0) * 255.0]
}

/// A channel rounded and clamped to a byte; NaN becomes 0.
fn to_byte(value: f32) -> u8 {
    if value.is_nan() {
        return 0;
    }
    value.round().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::css::tokens::ParseMode;

    fn color_in(css: &str, mode: ParseMode) -> Option<Value> {
        let context = Context { mode, source: css };
        let mut input = Parser::new(css);
        input.parse_entirely(|i| parse_color(i, context)).ok()
    }

    fn color(css: &str) -> Option<Color> {
        match color_in(css, ParseMode::STANDARDS) {
            Some(Value::Color(color)) => Some(color),
            _ => None,
        }
    }

    const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
        Color { r, g, b, a }
    }

    #[test]
    fn hex_forms() {
        assert_eq!(color("#f00"), Some(rgba(255, 0, 0, 255)));
        assert_eq!(color("#F008"), Some(rgba(255, 0, 0, 0x88)));
        assert_eq!(color("#123456"), Some(rgba(0x12, 0x34, 0x56, 255)));
        assert_eq!(color("#12345680"), Some(rgba(0x12, 0x34, 0x56, 0x80)));
        assert_eq!(color("#12345"), None);
        assert_eq!(color("#ggg"), None);
    }

    #[test]
    fn names_and_keywords() {
        assert_eq!(color("Red"), Some(rgba(255, 0, 0, 255)));
        assert_eq!(color("transparent"), Some(rgba(0, 0, 0, 0)));
        assert_eq!(color("CanvasText"), Some(rgba(0, 0, 0, 255)));
        assert_eq!(
            color_in("currentColor", ParseMode::STANDARDS),
            Some(Value::Keyword(Keyword::Currentcolor))
        );
        assert_eq!(
            color_in("-internal-quirk-inherit", ParseMode::STANDARDS),
            None
        );
        let ua = ParseMode {
            user_agent: true,
            ..ParseMode::STANDARDS
        };
        assert_eq!(
            color_in("-internal-quirk-inherit", ua),
            Some(Value::Keyword(Keyword::InternalQuirkInherit))
        );
    }

    #[test]
    fn functions() {
        assert_eq!(color("rgb(255, 0, 0)"), Some(rgba(255, 0, 0, 255)));
        assert_eq!(color("rgba(0,0,0,0.5)"), Some(rgba(0, 0, 0, 128)));
        assert_eq!(color("rgb(0 0 0 / 30%)"), Some(rgba(0, 0, 0, 77)));
        assert_eq!(color("rgb(100%, 50%, 0%)"), Some(rgba(255, 128, 0, 255)));
        assert_eq!(color("rgb(300, -5, 127.5)"), Some(rgba(255, 0, 128, 255)));
        assert_eq!(color("hsl(120, 100%, 50%)"), Some(rgba(0, 255, 0, 255)));
        assert_eq!(
            color("hsla(0, 0%, 50%, .5)"),
            Some(rgba(128, 128, 128, 128))
        );
        assert_eq!(color("hsl(0.5turn 100% 25%)"), Some(rgba(0, 128, 128, 255)));
        assert_eq!(color("rgb(1, 2)"), None);
        assert_eq!(color("rgb(1, 2, 3, 4, 5)"), None);
        assert_eq!(color("lab(50 0 0)"), None);
    }

    #[test]
    fn hashless_hex_only_in_quirks_mode() {
        let quirks = ParseMode {
            quirks: true,
            ..ParseMode::STANDARDS
        };
        let quirky = |css| match color_in(css, quirks) {
            Some(Value::Color(color)) => Some(color),
            _ => None,
        };
        assert_eq!(color("ff0000"), None);
        assert_eq!(quirky("ff0000"), Some(rgba(255, 0, 0, 255)));
        assert_eq!(quirky("abc"), Some(rgba(0xaa, 0xbb, 0xcc, 255)));
        assert_eq!(quirky("333"), Some(rgba(0, 3, 0x33, 255)));
        assert_eq!(quirky("336699"), Some(rgba(0x33, 0x66, 0x99, 255)));
        assert_eq!(quirky("0000ff"), Some(rgba(0, 0, 255, 255)));
        assert_eq!(quirky("00ffcc"), Some(rgba(0, 255, 0xcc, 255)));
        assert_eq!(quirky("redish"), None);
    }
}
