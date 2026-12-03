//! Small helpers shared by the value, selector and media parsers, all of
//! which read `cssparser` tokens (PLAN.md: the crate tokenises; grammar is
//! ours).

use cssparser::{ParseError, Parser, Token};

use super::value::Keyword;

/// Every grammar here fails the same way: the declaration, selector or
/// query is invalid and is dropped by the caller.
pub type PResult<T> = Result<T, ParseError<()>>;

/// The error every grammar here returns.
pub fn invalid<T>() -> PResult<T> {
    Err(ParseError::unexpected_token())
}

/// How a piece of CSS is parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ParseMode {
    /// Quirks mode (not limited quirks): unitless lengths and hashless
    /// colours are accepted where the Quirks Mode spec allows them.
    pub quirks: bool,
    /// The UA style sheet, which may use the `-internal-` keywords.
    pub user_agent: bool,
}

impl ParseMode {
    pub const STANDARDS: ParseMode = ParseMode {
        quirks: false,
        user_agent: false,
    };
}

/// What a value parser needs beside its tokens: the mode, and the whole
/// text being parsed, which [`TextRange`](super::value::TextRange)s index.
#[derive(Debug, Clone, Copy)]
pub struct Context<'i> {
    pub mode: ParseMode,
    pub source: &'i str,
}

/// Longest identifier [`lower`] handles; no keyword or property name in
/// scope is longer.
const MAX_NAME: usize = 40;

/// `text` lower-cased into `buffer`, without allocating; `None` when it is
/// too long to be any name the engine knows.
pub fn lower<'b>(text: &str, buffer: &'b mut [u8; MAX_NAME]) -> Option<&'b str> {
    let bytes = text.as_bytes();
    let target = buffer.get_mut(..bytes.len())?;
    for (out, byte) in target.iter_mut().zip(bytes) {
        *out = byte.to_ascii_lowercase();
    }
    std::str::from_utf8(target).ok()
}

/// The keyword an identifier names, case-insensitively.
pub fn keyword_of(ident: &str) -> Option<Keyword> {
    let mut buffer = [0; MAX_NAME];
    Keyword::from_name(lower(ident, &mut buffer)?)
}

/// The next token as a keyword, if it is an identifier naming one that
/// `allowed` accepts. Consumes nothing otherwise.
pub fn try_keyword(input: &mut Parser<'_>, allowed: &[Keyword]) -> Option<Keyword> {
    input
        .try_parse(|input| {
            let keyword = match input.next() {
                Ok(Token::Ident(ident)) => keyword_of(ident),
                _ => None,
            };
            match keyword {
                Some(keyword) if allowed.contains(&keyword) => Ok(keyword),
                _ => Err(()),
            }
        })
        .ok()
}

/// Like [`try_keyword`], but an error when nothing matches.
pub fn expect_keyword(input: &mut Parser<'_>, allowed: &[Keyword]) -> PResult<Keyword> {
    try_keyword(input, allowed).map_or_else(invalid, Ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lower_cases_short_names_and_refuses_long_ones() {
        let mut buffer = [0; MAX_NAME];
        assert_eq!(lower("Font-Size", &mut buffer), Some("font-size"));
        let long = "x".repeat(MAX_NAME + 1);
        assert_eq!(lower(&long, &mut buffer), None);
        assert_eq!(keyword_of("INHERIT"), Some(Keyword::Inherit));
    }

    #[test]
    fn keywords_outside_the_allowed_set_consume_nothing() {
        let mut input = Parser::new("bold left");
        assert_eq!(try_keyword(&mut input, &[Keyword::Left]), None);
        assert_eq!(
            try_keyword(&mut input, &[Keyword::Bold]),
            Some(Keyword::Bold)
        );
        assert_eq!(
            try_keyword(&mut input, &[Keyword::Left]),
            Some(Keyword::Left)
        );
        assert!(input.is_exhausted());
    }
}
