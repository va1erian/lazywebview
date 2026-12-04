//! The `text-decoration` shorthand.

use cssparser::Parser;

use super::color::parse_color;
use super::length::{LengthRules, parse_length};
use super::property::PropertyId;
use super::shorthand::Emit;
use super::tokens::{Context, PResult, invalid};
use super::value::Value;

use PropertyId as P;

/// `text-decoration: <line> || <style> || <color> || <thickness>`; only
/// the line is kept (paint draws solid lines in the text colour).
pub(super) fn text_decoration(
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
