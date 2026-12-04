//! `@supports` conditions, evaluated as "would this engine keep the
//! declaration (or selector)": the honest answer for a static renderer.

use cssparser::{Parser, Token};

use super::declaration::parse_property;
use super::selector_parse::parse_selector_list;
use super::tokens::{Context, PResult, invalid};

/// Evaluates an `@supports` prelude; a malformed one is false.
pub fn evaluate(input: &mut Parser<'_>, context: Context<'_>) -> bool {
    input
        .parse_entirely(|i| condition(i, context))
        .unwrap_or(false)
}

/// `not X`, `X and Y and …`, `X or Y or …`.
fn condition(input: &mut Parser<'_>, context: Context<'_>) -> PResult<bool> {
    if input.try_parse(|i| i.expect_ident_matching("not")).is_ok() {
        return in_parens(input, context).map(|holds| !holds);
    }
    let first = in_parens(input, context)?;
    let Ok(joiner) = input.try_parse(|i| i.expect_ident_cloned()) else {
        return Ok(first);
    };
    let all = joiner.eq_ignore_ascii_case("and");
    if !all && !joiner.eq_ignore_ascii_case("or") {
        return invalid();
    }
    let mut result = first;
    loop {
        let next = in_parens(input, context)?;
        result = if all { result && next } else { result || next };
        if input
            .try_parse(|i| i.expect_ident_matching(&joiner))
            .is_err()
        {
            return Ok(result);
        }
    }
}

/// `( condition )`, `( declaration )`, `selector( … )` or another function
/// (false).
fn in_parens(input: &mut Parser<'_>, context: Context<'_>) -> PResult<bool> {
    match input.next()?.clone() {
        Token::ParenthesisBlock => input.parse_nested_block(|i| {
            if let Ok(holds) = i.try_parse(|i| condition(i, context)) {
                return Ok(holds);
            }
            Ok(declaration_holds(i, context))
        }),
        Token::Function(name) => input.parse_nested_block(|i| {
            let holds = name.eq_ignore_ascii_case("selector") && parse_selector_list(i).is_ok();
            while i.next().is_ok() {}
            Ok(holds)
        }),
        _ => invalid(),
    }
}

fn declaration_holds(input: &mut Parser<'_>, context: Context<'_>) -> bool {
    let holds = input
        .try_parse(|i| {
            let name = i.expect_ident_cloned()?;
            i.expect_colon()?;
            let mut scratch = Vec::new();
            parse_property(&name, i, context, &mut scratch)
        })
        .is_ok();
    while input.next().is_ok() {}
    holds
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::css::tokens::ParseMode;

    fn holds(css: &str) -> bool {
        let context = Context {
            mode: ParseMode::STANDARDS,
            source: css,
        };
        evaluate(&mut Parser::new(css), context)
    }

    #[test]
    fn declarations_hold_when_the_engine_keeps_them() {
        assert!(holds("(display: block)"));
        assert!(holds("(color: rgb(1 2 3 / 50%))"));
        assert!(!holds("(display: grid-lanes)"));
        assert!(!holds("(mso-line-height-rule: exactly)"));
        assert!(holds("not (display: frobnicate)"));
        assert!(holds("(display: block) and (color: red)"));
        assert!(!holds("(display: block) and (color: nope)"));
        assert!(holds("(display: nope) or ((color: red))"));
        assert!(holds("selector(a > b)"));
        assert!(!holds("selector(a:frobnicate)"));
        assert!(!holds("font-tech(color-COLRv1)"));
        assert!(!holds("(display: block) and"));
        assert!(!holds("blink-feature(AppearanceBase)"));
    }
}
