//! The HTML spec's parsers for presentational attribute values (§2.3.4,
//! §15.3): legacy colours (`bgcolor="ff0"`), dimensions (`width="50%"`),
//! integers, and `<font size>`. They never fail on garbage the way CSS
//! does; each has its own idea of what to make of it.

use crate::geom::Color;
use crate::limits::MAX_IMAGE_DIMENSION;

/// A `width`, `height` or other length attribute.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Dimension {
    Px(f32),
    Percent(f32),
}

impl Dimension {
    pub fn is_zero(self) -> bool {
        matches!(self, Dimension::Px(v) | Dimension::Percent(v) if v == 0.0)
    }
}

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0c' | '\r')
}

/// The leading digits of `text`, as a number, and what follows them.
fn digits(text: &str) -> Option<(f64, &str)> {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    let number = text.get(..end).filter(|d| !d.is_empty())?;
    Some((number.parse().ok()?, text.get(end..).unwrap_or("")))
}

/// "Rules for parsing dimension values": digits, an optional fraction, and
/// `%` for a percentage; anything after is ignored.
pub fn dimension(value: &str) -> Option<Dimension> {
    let text = value.trim_start_matches(is_space);
    let (whole, mut rest) = digits(text)?;
    let mut number = whole;
    if let Some(after_dot) = rest.strip_prefix('.')
        && let Some((_, after)) = digits(after_dot)
    {
        let fraction = after_dot.get(..after_dot.len() - after.len()).unwrap_or("");
        number += format!("0.{fraction}").parse::<f64>().unwrap_or(0.0);
        rest = after;
    }
    let number = number.min(f64::from(f32::MAX)) as f32;
    Some(if rest.starts_with('%') {
        Dimension::Percent(number)
    } else {
        Dimension::Px(number)
    })
}

/// The ratio an element's `width` and `height` attributes give it: HTML's
/// "map to the aspect-ratio property (using dimension rules)", which needs
/// both to be lengths, not percentages. Chrome lays out a zero side as if
/// there were no ratio (`inline-images-unloaded-ratio`), so that is `None`.
pub fn attribute_ratio(width: &str, height: &str) -> Option<f32> {
    match (dimension(width)?, dimension(height)?) {
        (Dimension::Px(width), Dimension::Px(height)) if width > 0.0 && height > 0.0 => {
            // Bounded like an image's own ratio, so no side follows from
            // it as an infinity; the quotient, not each side, so that large
            // proportional attributes keep their ratio.
            let bound = MAX_IMAGE_DIMENSION * MAX_IMAGE_DIMENSION;
            Some((width / height).clamp(1.0 / bound, bound))
        }
        _ => None,
    }
}

/// "Rules for parsing non-negative integers".
pub fn non_negative_integer(value: &str) -> Option<u32> {
    let text = value.trim_start_matches(is_space);
    let text = text.strip_prefix('+').unwrap_or(text);
    let (number, _) = digits(text)?;
    Some(number.min(f64::from(u32::MAX)) as u32)
}

/// "Rules for parsing integers", saturating.
pub fn integer(value: &str) -> Option<i64> {
    let text = value.trim_start_matches(is_space);
    let (negative, text) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let (number, _) = digits(text)?;
    let number = number.min(1e15) as i64;
    Some(if negative { -number } else { number })
}

/// A whole string that is an integer (Blink's `String::ToInt`): `"5px"`
/// is not one.
pub fn strict_integer(value: &str) -> Option<i64> {
    let text = value.trim_matches(is_space);
    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    integer(text)
}

/// `<font size>`: 1 to 7, absolute or relative to 3.
pub fn font_size(value: &str) -> Option<u8> {
    let text = value.trim_start_matches(is_space);
    let (sign, text) = match text.chars().next() {
        Some(c @ ('+' | '-')) => (Some(c), text.get(1..).unwrap_or("")),
        _ => (None, text),
    };
    let (number, _) = digits(text)?;
    let number = number.min(100.0) as i32;
    let size = match sign {
        Some('+') => 3 + number,
        Some(_) => 3 - number,
        None => number,
    };
    u8::try_from(size.clamp(1, 7)).ok()
}

/// "Rules for parsing a legacy colour value".
pub fn color(value: &str) -> Option<Color> {
    let text = value.trim_matches(is_space);
    if text.is_empty() || text.eq_ignore_ascii_case("transparent") {
        return None;
    }
    if text.len() <= 20 {
        let lower = text.to_ascii_lowercase();
        if let Some(named) = crate::css::named_color(&lower) {
            return Some(named);
        }
    }
    let bytes = text.as_bytes();
    if let [b'#', r, g, b] = *bytes
        && let (Some(r), Some(g), Some(b)) = (hex(r), hex(g), hex(b))
    {
        return Some(opaque(r * 17, g * 17, b * 17));
    }
    // Characters outside the BMP count as two (UTF-16 surrogates), each
    // replaced by "00"; anything else that is not hex becomes '0'.
    let mut digits: Vec<u8> = Vec::with_capacity(text.len().min(128));
    for c in text.strip_prefix('#').unwrap_or(text).chars() {
        if c.len_utf16() == 2 {
            digits.extend_from_slice(b"00");
        } else if c.is_ascii_hexdigit() {
            digits.push(c as u8);
        } else {
            digits.push(b'0');
        }
        if digits.len() >= 128 {
            break;
        }
    }
    digits.truncate(128);
    while digits.is_empty() || !digits.len().is_multiple_of(3) {
        digits.push(b'0');
    }
    let length = digits.len() / 3;
    let component = |index: usize| -> &[u8] {
        let start = index * length;
        digits.get(start..start + length).unwrap_or(&[])
    };
    let mut parts = [component(0), component(1), component(2)];
    for part in &mut parts {
        if part.len() > 8 {
            *part = part.get(part.len() - 8..).unwrap_or(&[]);
        }
    }
    while parts
        .iter()
        .all(|p| p.len() > 2 && p.first() == Some(&b'0'))
    {
        for part in &mut parts {
            *part = part.get(1..).unwrap_or(&[]);
        }
    }
    let value = |part: &[u8]| {
        part.iter().take(2).fold(0u8, |acc, &d| {
            acc.wrapping_mul(16).wrapping_add(hex(d).unwrap_or(0))
        })
    };
    let [r, g, b] = parts;
    Some(opaque(value(r), value(g), value(b)))
}

fn hex(digit: u8) -> Option<u8> {
    char::from(digit)
        .to_digit(16)
        .and_then(|d| u8::try_from(d).ok())
}

fn opaque(r: u8, g: u8, b: u8) -> Color {
    Color { r, g, b, a: 255 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_colours() {
        assert_eq!(color("#ff0000"), Some(opaque(255, 0, 0)));
        assert_eq!(color(" Red "), Some(opaque(255, 0, 0)));
        assert_eq!(color("#f00"), Some(opaque(255, 0, 0)));
        assert_eq!(color("ff0000"), Some(opaque(255, 0, 0)));
        assert_eq!(color("chucknorris"), Some(opaque(0xc0, 0, 0)));
        assert_eq!(color("#1234567"), Some(opaque(0x12, 0x45, 0x70)));
        assert_eq!(color("0"), Some(opaque(0, 0, 0)));
        assert_eq!(color("#FFFFFFF"), Some(opaque(0xff, 0xff, 0xf0)));
        assert_eq!(color("transparent"), None);
        assert_eq!(color(""), None);
        assert!(color(&"z".repeat(10_000)).is_some());
        assert!(color("\u{1F600}").is_some());
    }

    #[test]
    fn dimensions_and_integers() {
        assert_eq!(dimension("100"), Some(Dimension::Px(100.0)));
        assert_eq!(dimension(" 50%"), Some(Dimension::Percent(50.0)));
        assert_eq!(dimension("12.5px"), Some(Dimension::Px(12.5)));
        assert_eq!(dimension("3."), Some(Dimension::Px(3.0)));
        assert_eq!(dimension("px"), None);
        assert_eq!(dimension("-5"), None);
        assert!(dimension(&"9".repeat(400)).is_some());
        assert_eq!(non_negative_integer("+4x"), Some(4));
        assert_eq!(non_negative_integer("-4"), None);
        assert_eq!(integer("-4"), Some(-4));
        assert_eq!(integer(""), None);
    }

    #[test]
    fn attribute_ratios_need_two_positive_lengths() {
        assert_eq!(attribute_ratio("120", "60px"), Some(2.0));
        assert_eq!(attribute_ratio("40000", "20000"), Some(2.0));
        assert_eq!(attribute_ratio("120", "60%"), None);
        assert_eq!(attribute_ratio("0", "60"), None);
        assert_eq!(attribute_ratio("120", "0"), None);
        assert_eq!(attribute_ratio("120", ""), None);
        let huge = "9".repeat(400);
        assert_eq!(attribute_ratio(&huge, &huge), Some(1.0));
        let steep = attribute_ratio(&huge, "0.0000001").unwrap_or(f32::INFINITY);
        assert!(steep.is_finite() && steep <= MAX_IMAGE_DIMENSION * MAX_IMAGE_DIMENSION);
    }

    #[test]
    fn font_sizes() {
        assert_eq!(font_size("1"), Some(1));
        assert_eq!(font_size("+2"), Some(5));
        assert_eq!(font_size("-1"), Some(2));
        assert_eq!(font_size("9"), Some(7));
        assert_eq!(font_size("0"), Some(1));
        assert_eq!(font_size("-9"), Some(1));
        assert_eq!(font_size("big"), None);
    }
}
