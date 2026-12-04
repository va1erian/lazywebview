//! List markers (track C4): CSS 2.1 §12.5, CSS Lists 3, CSS Counter
//! Styles 3 (the predefined styles), matched to Chrome.
//!
//! Owns: the marker string for a `list-style-type` and ordinal (counting
//! `<ol start>`, `reversed` and `<li value>`), which the box tree builder
//! (C1) stores in a [`BoxKind::Marker`](super::tree::BoxKind) box; and
//! laying a marker out ([`marker`]): beside its list item's first line
//! when it is outside, which block layout asks for when it lays out a
//! `list-item`, or as the first thing on that line when it is inside, which
//! inline layout asks for.

pub mod marker;
#[cfg(test)]
mod tests;

use std::fmt::Write;
use std::ops::RangeInclusive;

use crate::style::ListStyleType;

/// Roman numerals are defined from 1 to 3999 (CSS Counter Styles 3,
/// `lower-roman`); outside that, as alphabetic ones below 1, the marker
/// falls back to decimal.
const ROMAN_RANGE: RangeInclusive<i64> = 1..=3999;

/// Appends the marker text for item number `ordinal` of a list styled
/// `kind` to `out` (`"3. "`, `"\u{2022} "`); nothing for `none`.
pub fn marker_text(kind: ListStyleType, ordinal: i64, out: &mut String) {
    match kind {
        ListStyleType::None => {}
        ListStyleType::Disc => out.push_str("\u{2022} "),
        ListStyleType::Circle => out.push_str("\u{25E6} "),
        ListStyleType::Square => out.push_str("\u{25AA} "),
        ListStyleType::Decimal => decimal(ordinal, out),
        ListStyleType::LowerAlpha => alphabetic(ordinal, b'a', out),
        ListStyleType::UpperAlpha => alphabetic(ordinal, b'A', out),
        ListStyleType::LowerRoman => roman(ordinal, false, out),
        ListStyleType::UpperRoman => roman(ordinal, true, out),
    }
}

/// Whether markers of `kind` are a symbol rather than text: Chrome sizes
/// those from the font's ascent, not from the glyph.
pub fn is_symbol(kind: ListStyleType) -> bool {
    matches!(
        kind,
        ListStyleType::Disc | ListStyleType::Circle | ListStyleType::Square
    )
}

fn decimal(ordinal: i64, out: &mut String) {
    // Writing to a `String` cannot fail.
    let _ = write!(out, "{ordinal}. ");
}

/// `a`..`z`, then `aa`: bijective base 26 (the `alphabetic` system),
/// defined from 1.
fn alphabetic(ordinal: i64, first: u8, out: &mut String) {
    let mut rest = match u64::try_from(ordinal) {
        Ok(rest) if rest > 0 => rest,
        _ => return decimal(ordinal, out),
    };
    // 26^14 > u64::MAX: fourteen letters hold any ordinal.
    let mut letters = [0u8; 14];
    let mut used = 0;
    for slot in letters.iter_mut().rev() {
        if rest == 0 {
            break;
        }
        rest -= 1;
        *slot = first + (rest % 26) as u8;
        rest /= 26;
        used += 1;
    }
    let skip = letters.len() - used;
    out.extend(letters.iter().skip(skip).map(|&letter| char::from(letter)));
    out.push_str(". ");
}

/// Additive roman numerals.
fn roman(ordinal: i64, upper: bool, out: &mut String) {
    const NUMERALS: [(i64, &str); 13] = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    if !ROMAN_RANGE.contains(&ordinal) {
        return decimal(ordinal, out);
    }
    let mut rest = ordinal;
    for (value, numeral) in NUMERALS {
        while rest >= value {
            rest -= value;
            if upper {
                out.extend(numeral.chars().map(|c| c.to_ascii_uppercase()));
            } else {
                out.push_str(numeral);
            }
        }
    }
    out.push_str(". ");
}
