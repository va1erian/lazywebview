//! Lengths, percentages, numbers and `calc()`.
//!
//! A length parses to a [`SpecifiedLength`]: absolute units become px here,
//! relative ones stay terms for the cascade. `calc()` (and `-webkit-calc()`)
//! of sums, and of products and quotients by numbers, reduces to the same
//! sum, so it costs nothing after parsing. `min()`, `max()` and `clamp()`
//! are accepted only when every argument is absolute, the one case that
//! reduces to a sum too.

use cssparser::{Parser, Token};

use super::tokens::{PResult, invalid};
use super::value::SpecifiedLength;

/// What a property accepts besides lengths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LengthRules {
    pub percent: bool,
    pub negative: bool,
    /// A number without a unit is px: quirks mode, for the properties the
    /// Quirks Mode spec lists.
    pub unitless: bool,
}

impl LengthRules {
    pub const ANY: LengthRules = LengthRules {
        percent: true,
        negative: true,
        unitless: false,
    };
    pub const NON_NEGATIVE: LengthRules = LengthRules {
        percent: true,
        negative: false,
        unitless: false,
    };

    pub fn without_percent(self) -> Self {
        LengthRules {
            percent: false,
            ..self
        }
    }

    pub fn quirky(self, quirks: bool) -> Self {
        LengthRules {
            unitless: quirks,
            ..self
        }
    }
}

/// The px in one `unit`, or for a relative unit the term it adds to.
fn unit_length(value: f32, unit: &str) -> Option<SpecifiedLength> {
    let px = |factor: f32| Some(SpecifiedLength::px(value * factor));
    let term = |make: fn(f32) -> SpecifiedLength| Some(make(value));
    let mut buffer = [0; 40];
    match super::tokens::lower(unit, &mut buffer)? {
        "px" => px(1.0),
        "pt" => px(96.0 / 72.0),
        "pc" => px(16.0),
        "in" => px(96.0),
        "cm" => px(96.0 / 2.54),
        "mm" => px(96.0 / 25.4),
        "q" => px(96.0 / 101.6),
        "em" => term(SpecifiedLength::em),
        // The font's x-height and "0" advance are host metrics the cascade
        // does not have; Chrome's fallback without them is half an em.
        "ex" | "ch" => term(|v| SpecifiedLength::em(v / 2.0)),
        "rem" => term(|v| SpecifiedLength {
            rem: v,
            ..SpecifiedLength::default()
        }),
        "vw" => term(|v| SpecifiedLength {
            vw: v,
            ..SpecifiedLength::default()
        }),
        "vh" => term(|v| SpecifiedLength {
            vh: v,
            ..SpecifiedLength::default()
        }),
        _ => None,
    }
}

/// A length (or percentage, per `rules`).
pub fn parse_length(input: &mut Parser<'_>, rules: LengthRules) -> PResult<SpecifiedLength> {
    let length = match input.next()?.clone() {
        Token::Dimension { value, unit, .. } => unit_length(value, &unit),
        Token::Percentage { unit_value, .. } if rules.percent => {
            Some(SpecifiedLength::percent(unit_value * 100.0))
        }
        Token::Number { value, .. } if value == 0.0 || rules.unitless => {
            Some(SpecifiedLength::px(value))
        }
        Token::Function(name) => {
            return input.parse_nested_block(|input| math_function(&name, input, rules));
        }
        _ => None,
    };
    match length {
        Some(length) if rules.negative || length.is_non_negative() => Ok(length),
        _ => invalid(),
    }
}

/// A plain number, or the number a `calc()` of numbers reduces to.
pub fn parse_number(input: &mut Parser<'_>) -> PResult<f32> {
    match input.next()?.clone() {
        Token::Number { value, .. } => Ok(value),
        Token::Function(name) if is_calc(&name) => {
            input.parse_nested_block(|input| match sum(input)? {
                Calc::Number(number) => Ok(number),
                Calc::Length(_) => invalid(),
            })
        }
        _ => invalid(),
    }
}

/// A number, or a percentage as a fraction (`50%` is 0.5): `opacity`,
/// colour components.
pub fn parse_number_or_percentage(input: &mut Parser<'_>) -> PResult<f32> {
    if let Ok(percent) = input.try_parse(|input| input.expect_percentage()) {
        return Ok(percent);
    }
    parse_number(input)
}

fn is_calc(name: &str) -> bool {
    name.eq_ignore_ascii_case("calc") || name.eq_ignore_ascii_case("-webkit-calc")
}

/// The body of `calc()`, `min()`, `max()` or `clamp()`.
fn math_function(
    name: &str,
    input: &mut Parser<'_>,
    rules: LengthRules,
) -> PResult<SpecifiedLength> {
    let length = if is_calc(name) {
        match sum(input)? {
            Calc::Length(length) => length,
            Calc::Number(0.0) => SpecifiedLength::default(),
            Calc::Number(_) => return invalid(),
        }
    } else {
        absolute_comparison(name, input)?
    };
    if length.percent != 0.0 && !rules.percent {
        return invalid();
    }
    Ok(length)
}

/// `min()`, `max()` or `clamp()` of absolute lengths.
fn absolute_comparison(name: &str, input: &mut Parser<'_>) -> PResult<SpecifiedLength> {
    let arguments = input.parse_comma_separated(|input| match sum(input)? {
        Calc::Length(length) if length == SpecifiedLength::px(length.px) => Ok(length.px),
        _ => invalid(),
    })?;
    let function = ["min", "max", "clamp"]
        .into_iter()
        .find(|function| name.eq_ignore_ascii_case(function));
    let px = match (function, arguments.as_slice()) {
        (Some("min"), [first, rest @ ..]) => rest.iter().fold(*first, |a, &b| a.min(b)),
        (Some("max"), [first, rest @ ..]) => rest.iter().fold(*first, |a, &b| a.max(b)),
        (Some("clamp"), [low, value, high]) => value.min(*high).max(*low),
        _ => return invalid(),
    };
    Ok(SpecifiedLength::px(px))
}

/// A `calc()` operand or result.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Calc {
    Number(f32),
    Length(SpecifiedLength),
}

/// `product (('+' | '-') product)*`. Both operands of a sum must be of one
/// kind; `cssparser` has already required the white space around the sign
/// (`1px -2px` is two tokens, not a subtraction).
fn sum(input: &mut Parser<'_>) -> PResult<Calc> {
    let mut total = product(input)?;
    loop {
        let sign = match input.try_parse(|input| match input.next() {
            Ok(Token::Delim('+')) => Ok(1.0),
            Ok(Token::Delim('-')) => Ok(-1.0),
            _ => Err(()),
        }) {
            Ok(sign) => sign,
            Err(()) => return Ok(total),
        };
        let operand = product(input)?;
        total = match (total, operand) {
            (Calc::Number(a), Calc::Number(b)) => Calc::Number(a + sign * b),
            (Calc::Length(a), Calc::Length(b)) => Calc::Length(a.plus(b.times(sign))),
            // `0 + 1px` is a type error in CSS, but only a zero number can
            // reach here through `math_function`'s acceptance of `0`.
            _ => return invalid(),
        };
    }
}

/// `value (('*' | '/') value)*`, where one side of `*` and the right side
/// of `/` are numbers.
fn product(input: &mut Parser<'_>) -> PResult<Calc> {
    let mut total = calc_value(input)?;
    loop {
        let operator = match input.try_parse(|input| match input.next() {
            Ok(Token::Delim(operator @ ('*' | '/'))) => Ok(*operator),
            _ => Err(()),
        }) {
            Ok(operator) => operator,
            Err(()) => return Ok(total),
        };
        let operand = calc_value(input)?;
        total = match (operator, total, operand) {
            ('*', Calc::Number(a), Calc::Number(b)) => Calc::Number(a * b),
            ('*', Calc::Number(a), Calc::Length(b)) | ('*', Calc::Length(b), Calc::Number(a)) => {
                Calc::Length(b.times(a))
            }
            ('/', _, Calc::Number(b)) if b != 0.0 => match total {
                Calc::Number(a) => Calc::Number(a / b),
                Calc::Length(a) => Calc::Length(a.times(1.0 / b)),
            },
            _ => return invalid(),
        };
    }
}

/// A number, length, percentage, parenthesised sum or nested `calc()`.
fn calc_value(input: &mut Parser<'_>) -> PResult<Calc> {
    match input.next()?.clone() {
        Token::Number { value, .. } => Ok(Calc::Number(value)),
        Token::Dimension { value, unit, .. } => unit_length(value, &unit)
            .map(Calc::Length)
            .map_or_else(invalid, Ok),
        Token::Percentage { unit_value, .. } => {
            Ok(Calc::Length(SpecifiedLength::percent(unit_value * 100.0)))
        }
        Token::ParenthesisBlock => input.parse_nested_block(sum),
        Token::Function(name) if is_calc(&name) => input.parse_nested_block(sum),
        Token::Function(name) => input
            .parse_nested_block(|input| absolute_comparison(&name, input))
            .map(Calc::Length),
        _ => invalid(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn length(css: &str, rules: LengthRules) -> Option<SpecifiedLength> {
        let mut input = Parser::new(css);
        input
            .parse_entirely(|input| parse_length(input, rules))
            .ok()
    }

    #[test]
    fn absolute_units_become_px() {
        let px = |css| length(css, LengthRules::ANY).map(|l| l.px);
        assert_eq!(px("12px"), Some(12.0));
        assert_eq!(px("12PX"), Some(12.0));
        assert_eq!(px("9pt"), Some(12.0));
        assert_eq!(px("1in"), Some(96.0));
        assert_eq!(px("1pc"), Some(16.0));
        assert!((px("2.54cm").unwrap_or(0.0) - 96.0).abs() < 1e-3);
        assert!((px("25.4mm").unwrap_or(0.0) - 96.0).abs() < 1e-3);
        assert_eq!(px("0"), Some(0.0));
        assert_eq!(px("12"), None, "unitless needs quirks");
        assert_eq!(
            length("12", LengthRules::ANY.quirky(true)).map(|l| l.px),
            Some(12.0)
        );
        assert_eq!(px("12furlongs"), None);
    }

    #[test]
    fn relative_units_stay_terms() {
        assert_eq!(
            length("1.5em", LengthRules::ANY),
            Some(SpecifiedLength::em(1.5))
        );
        assert_eq!(
            length("2ex", LengthRules::ANY),
            Some(SpecifiedLength::em(1.0))
        );
        assert_eq!(length("3rem", LengthRules::ANY).map(|l| l.rem), Some(3.0));
        assert_eq!(length("50vw", LengthRules::ANY).map(|l| l.vw), Some(50.0));
        assert_eq!(length("10vh", LengthRules::ANY).map(|l| l.vh), Some(10.0));
        assert_eq!(
            length("50%", LengthRules::ANY),
            Some(SpecifiedLength::percent(50.0))
        );
        assert_eq!(length("50%", LengthRules::ANY.without_percent()), None);
    }

    #[test]
    fn negatives_obey_the_rules() {
        assert_eq!(length("-4px", LengthRules::NON_NEGATIVE), None);
        assert_eq!(length("-4px", LengthRules::ANY).map(|l| l.px), Some(-4.0));
        // A calc() result is clamped when computed, not rejected.
        assert!(length("calc(0px - 4px)", LengthRules::NON_NEGATIVE).is_some());
    }

    #[test]
    fn calc_reduces_to_a_sum() {
        let calc = length("calc(100% - 2em)", LengthRules::ANY);
        assert_eq!(
            calc,
            Some(SpecifiedLength::percent(100.0).plus(SpecifiedLength::em(-2.0)))
        );
        let nested = length("-webkit-calc((10px + 2px) * 2 / 4)", LengthRules::ANY);
        assert_eq!(nested.map(|l| l.px), Some(6.0));
        assert_eq!(
            length("calc(2 * 3px)", LengthRules::ANY).map(|l| l.px),
            Some(6.0)
        );
        assert_eq!(length("calc(1px * 2px)", LengthRules::ANY), None);
        assert_eq!(length("calc(1px / 0)", LengthRules::ANY), None);
        assert_eq!(length("calc(1px + 2)", LengthRules::ANY), None);
        assert_eq!(length("calc(1px -2px)", LengthRules::ANY), None);
        assert_eq!(
            length("calc(50%)", LengthRules::ANY.without_percent()),
            None
        );
    }

    #[test]
    fn comparisons_of_absolute_lengths() {
        let px = |css| length(css, LengthRules::ANY).map(|l| l.px);
        assert_eq!(px("min(10px, 1in)"), Some(10.0));
        assert_eq!(px("max(10px, 20px, 5px)"), Some(20.0));
        assert_eq!(px("clamp(10px, 50px, 30px)"), Some(30.0));
        assert_eq!(px("min(10px, 5em)"), None);
        assert_eq!(px("clamp(1px, 2px)"), None);
    }

    #[test]
    fn deeply_nested_calc_is_refused_not_overflowed() {
        let deep = format!("{}1px{}", "calc(".repeat(5000), ")".repeat(5000));
        let mut input = Parser::new(&deep);
        input.set_nested_block_limit(crate::limits::MAX_CSS_NESTING as u8);
        assert!(
            input
                .parse_entirely(|i| parse_length(i, LengthRules::ANY))
                .is_err()
        );
    }

    #[test]
    fn numbers_and_percentages() {
        let mut input = Parser::new("50% 0.25 calc(1 / 4)");
        assert_eq!(parse_number_or_percentage(&mut input).ok(), Some(0.5));
        assert_eq!(parse_number(&mut input).ok(), Some(0.25));
        assert_eq!(parse_number(&mut input).ok(), Some(0.25));
    }
}
