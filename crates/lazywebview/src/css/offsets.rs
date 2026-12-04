//! `top`, `right`, `bottom`, `left`, the `inset` shorthand and `z-index`.

use cssparser::Parser;

use super::length::{LengthRules, parse_length};
use super::property::PropertyId;
use super::tokens::{PResult, invalid, try_keyword};
use super::value::{Keyword, Value};

pub(super) const INSETS: [PropertyId; 4] = [
    PropertyId::Top,
    PropertyId::Right,
    PropertyId::Bottom,
    PropertyId::Left,
];

/// One inset: `auto` or a length or percentage, negative ones included.
pub(super) fn inset_side(input: &mut Parser<'_>, quirks: bool) -> PResult<Value> {
    if try_keyword(input, &[Keyword::Auto]).is_some() {
        return Ok(Value::Keyword(Keyword::Auto));
    }
    parse_length(input, LengthRules::ANY.quirky(quirks)).map(Value::Length)
}

/// `z-index`: `auto` or an integer.
pub(super) fn z_index(input: &mut Parser<'_>) -> PResult<Value> {
    if try_keyword(input, &[Keyword::Auto]).is_some() {
        return Ok(Value::Keyword(Keyword::Auto));
    }
    match input.try_parse(|i| i.expect_integer()) {
        Ok(integer) => Ok(Value::Number(integer as f32)),
        Err(_) => invalid(),
    }
}
