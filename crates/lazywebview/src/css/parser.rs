//! Style sheets: rules and at-rules, through `cssparser`'s rule-list
//! parsing, which applies the CSS Syntax error recovery (an invalid rule
//! or at-rule is skipped up to its end, unbalanced blocks included).
//!
//! Style rules keep their declarations; `@media` blocks give their rules a
//! [`MediaId`]; `@supports` blocks whose condition holds and `@layer`
//! blocks are flattened into the sheet; `@import`, `@charset`,
//! `@font-face`, `@keyframes`, `@page` and unknown at-rules are dropped.
//! At most [`MAX_RULES`] rules are kept.

use cssparser::{
    AtRuleParser, CowRcStr, ParseError, Parser, ParserState, QualifiedRuleParser, StyleSheetParser,
};

use super::declaration::parse_block;
use super::media::parse_media_query_list;
use super::selector::Selector;
use super::selector_parse::parse_selector_list;
use super::supports;
use super::tokens::{Context, PResult, lower};
use super::{MediaBlock, MediaId, StyleRule, Stylesheet};
use crate::limits::{MAX_CSS_NESTING, MAX_RULES};

/// Parses `context.source` into `sheet`.
pub fn parse_into(sheet: &mut Stylesheet, context: Context<'_>) {
    let mut input = Parser::new(context.source);
    input.set_nested_block_limit(u8::try_from(MAX_CSS_NESTING).unwrap_or(u8::MAX));
    let mut parser = SheetParser {
        context,
        sheet,
        media: None,
    };
    parse_rules(&mut input, &mut parser);
}

fn parse_rules(input: &mut Parser<'_>, parser: &mut SheetParser<'_, '_>) {
    for result in StyleSheetParser::new(input, parser) {
        // An invalid rule is dropped; parsing resumes after it.
        let _ = result;
    }
}

struct SheetParser<'c, 's> {
    context: Context<'c>,
    sheet: &'s mut Stylesheet,
    /// The `@media` block being parsed, if any.
    media: Option<MediaId>,
}

impl SheetParser<'_, '_> {
    fn full(&self) -> bool {
        self.sheet.rules.len() >= MAX_RULES
    }

    /// Parses a nested rule list (an `@media` body) with `media`.
    fn nested(&mut self, input: &mut Parser<'_>, media: Option<MediaId>) {
        let mut parser = SheetParser {
            context: self.context,
            sheet: &mut *self.sheet,
            media,
        };
        parse_rules(input, &mut parser);
    }
}

/// What an at-rule's prelude said.
enum AtRule {
    Media(super::media::MediaQueryList),
    /// `@supports` whose condition holds, or an `@layer` block.
    Flatten,
    /// Everything else: parsed and dropped.
    Skip,
}

impl<'i> QualifiedRuleParser<'i> for SheetParser<'_, '_> {
    type Prelude = Vec<Selector>;
    type QualifiedRule = ();
    type Error = ();

    fn parse_prelude(&mut self, input: &mut Parser<'i>) -> PResult<Vec<Selector>> {
        parse_selector_list(input)
    }

    fn parse_block(
        &mut self,
        selectors: Vec<Selector>,
        _start: &ParserState,
        input: &mut Parser<'i>,
    ) -> PResult<()> {
        if self.full() {
            return Ok(());
        }
        let mut declarations = Vec::new();
        parse_block(input, self.context, &mut declarations);
        if !declarations.is_empty() {
            self.sheet.rules.push(StyleRule {
                selectors,
                declarations,
                media: self.media,
            });
        }
        Ok(())
    }
}

impl<'i> AtRuleParser<'i> for SheetParser<'_, '_> {
    type Prelude = AtRule;
    type AtRule = ();
    type Error = ();

    fn parse_prelude(&mut self, name: CowRcStr<'i>, input: &mut Parser<'i>) -> PResult<AtRule> {
        let mut buffer = [0; 40];
        let prelude = match lower(&name, &mut buffer).unwrap_or("") {
            "media" => AtRule::Media(parse_media_query_list(input)),
            "supports" if supports::evaluate(input, self.context) => AtRule::Flatten,
            "layer" => AtRule::Flatten,
            _ => AtRule::Skip,
        };
        while input.next().is_ok() {}
        Ok(prelude)
    }

    fn rule_without_block(&mut self, _prelude: AtRule, _start: &ParserState) -> Result<(), ()> {
        Ok(())
    }

    fn parse_block(
        &mut self,
        prelude: AtRule,
        _start: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<(), ParseError<()>> {
        match prelude {
            AtRule::Media(queries) => {
                let id = MediaId(u32::try_from(self.sheet.media.len()).unwrap_or(u32::MAX));
                self.sheet.media.push(MediaBlock {
                    queries,
                    parent: self.media,
                });
                self.nested(input, Some(id));
            }
            AtRule::Flatten => self.nested(input, self.media),
            AtRule::Skip => while input.next().is_ok() {},
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "parser_tests.rs"]
mod tests;
