//! Declaration blocks: `name: value [!important]; …`, from a style rule or
//! a `style=` attribute.
//!
//! A property name resolves to a longhand, a shorthand or an alias
//! (`word-wrap`, `-webkit-box-sizing`, the logical properties in a
//! left-to-right, horizontal document); anything else, `mso-*` and
//! other vendor properties included, is dropped like any invalid
//! declaration, without disturbing its neighbours.

use cssparser::{
    AtRuleParser, DeclarationParser, ParseError, Parser, ParserState, QualifiedRuleParser,
    RuleBodyItemParser, RuleBodyParser, parse_important,
};

use super::Declaration;
use super::longhand::parse_longhand;
use super::property::PropertyId;
use super::shorthand::Shorthand;
use super::tokens::{Context, PResult, keyword_of, lower};
use super::value::Value;

/// What a property name sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Longhand(PropertyId),
    Shorthand(Shorthand),
}

/// The longhand an alias stands for.
fn alias(name: &str) -> Option<PropertyId> {
    use PropertyId as P;
    Some(match name {
        "word-wrap" => P::OverflowWrap,
        "-webkit-box-sizing" | "-moz-box-sizing" => P::BoxSizing,
        "margin-inline-start" | "-webkit-margin-start" => P::MarginLeft,
        "margin-inline-end" | "-webkit-margin-end" => P::MarginRight,
        "margin-block-start" | "-webkit-margin-before" => P::MarginTop,
        "margin-block-end" | "-webkit-margin-after" => P::MarginBottom,
        "padding-inline-start" | "-webkit-padding-start" => P::PaddingLeft,
        "padding-inline-end" | "-webkit-padding-end" => P::PaddingRight,
        "padding-block-start" | "-webkit-padding-before" => P::PaddingTop,
        "padding-block-end" | "-webkit-padding-after" => P::PaddingBottom,
        "inline-size" => P::Width,
        "block-size" => P::Height,
        "min-inline-size" => P::MinWidth,
        "min-block-size" => P::MinHeight,
        "max-inline-size" => P::MaxWidth,
        "max-block-size" => P::MaxHeight,
        "-webkit-border-top-left-radius" => P::BorderTopLeftRadius,
        "-webkit-border-top-right-radius" => P::BorderTopRightRadius,
        "-webkit-border-bottom-right-radius" => P::BorderBottomRightRadius,
        "-webkit-border-bottom-left-radius" => P::BorderBottomLeftRadius,
        "-webkit-text-decoration-line" => P::TextDecorationLine,
        "-webkit-background-size" => P::BackgroundSize,
        _ => return None,
    })
}

fn target(name: &str) -> Option<Target> {
    let mut buffer = [0; 40];
    let name = lower(name, &mut buffer)?;
    if let Some(property) = PropertyId::from_name(name).or_else(|| alias(name)) {
        return Some(Target::Longhand(property));
    }
    Shorthand::from_name(name).map(Target::Shorthand)
}

/// Parses one declaration's value for property `name`, appending the
/// longhands it sets to `out`. On error `out` is left as it was.
pub fn parse_property(
    name: &str,
    input: &mut Parser<'_>,
    context: Context<'_>,
    out: &mut Vec<Declaration>,
) -> PResult<()> {
    let Some(target) = target(name) else {
        return Err(ParseError::unexpected_token());
    };
    let start = out.len();
    let parsed = input.parse_until_before(cssparser::Delimiter::Bang, |input| {
        value(target, input, context, out)
    });
    let important = parsed.is_ok() && input.try_parse(parse_important).is_ok();
    let result = parsed.and_then(|()| input.expect_exhausted().map_err(ParseError::from));
    if result.is_err() {
        out.truncate(start);
        return result;
    }
    for declaration in out.get_mut(start..).into_iter().flatten() {
        declaration.important = important;
    }
    Ok(())
}

fn value(
    target: Target,
    input: &mut Parser<'_>,
    context: Context<'_>,
    out: &mut Vec<Declaration>,
) -> PResult<()> {
    if let Ok(keyword) = input.try_parse(|i| {
        let keyword = keyword_of(i.expect_ident()?).filter(|k| k.is_css_wide());
        i.expect_exhausted()?;
        keyword.ok_or(ParseError::<()>::unexpected_token())
    }) {
        let single;
        let longhands = match target {
            Target::Longhand(property) => {
                single = [property];
                &single[..]
            }
            Target::Shorthand(shorthand) => shorthand.longhands(),
        };
        for &property in longhands {
            out.push(Declaration::new(property, Value::Keyword(keyword)));
        }
        return Ok(());
    }
    match target {
        Target::Longhand(property) => {
            let value = parse_longhand(property, input, context)?;
            out.push(Declaration::new(property, value));
            Ok(())
        }
        Target::Shorthand(shorthand) => shorthand.parse(input, context, out),
    }
}

/// Parses a declaration block's contents (`input` positioned inside the
/// braces, or a whole `style=` attribute), appending to `out`.
pub fn parse_block(input: &mut Parser<'_>, context: Context<'_>, out: &mut Vec<Declaration>) {
    let mut parser = BlockParser { context, out };
    let declarations = RuleBodyParser::new(input, &mut parser);
    for result in declarations {
        // An invalid declaration is dropped; the parser has already
        // skipped to the next `;`.
        let _ = result;
    }
}

struct BlockParser<'c, 'o> {
    context: Context<'c>,
    out: &'o mut Vec<Declaration>,
}

impl<'i> DeclarationParser<'i> for BlockParser<'_, '_> {
    type Declaration = ();
    type Error = ();

    fn parse_value(
        &mut self,
        name: cssparser::CowRcStr<'i>,
        input: &mut Parser<'i>,
        _start: &ParserState,
    ) -> Result<(), ParseError<()>> {
        parse_property(&name, input, self.context, self.out)
    }
}

impl AtRuleParser<'_> for BlockParser<'_, '_> {
    type Prelude = ();
    type AtRule = ();
    type Error = ();
}

impl QualifiedRuleParser<'_> for BlockParser<'_, '_> {
    type Prelude = ();
    type QualifiedRule = ();
    type Error = ();
}

impl RuleBodyItemParser<'_, (), ()> for BlockParser<'_, '_> {
    fn parse_declarations(&self) -> bool {
        true
    }

    fn parse_qualified(&self) -> bool {
        false
    }
}
