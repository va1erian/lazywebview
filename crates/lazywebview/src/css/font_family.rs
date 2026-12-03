//! `font-family` lists.
//!
//! The parser only validates a list and records where it is
//! ([`Value::FontFamily`](super::value::Value::FontFamily)); the cascade
//! normalises it with [`normalize`] into a reused buffer and interns the
//! result, so a family repeated in every `style=` attribute of a mail is
//! stored once.
//!
//! The normalised form is what [`FontRequest::families`](crate::FontRequest)
//! hands the host: names separated by `", "`, a name of several identifiers
//! joined by one space, quotes dropped unless the name holds a comma or a
//! quote (`Arial, Helvetica Neue, sans-serif`).

use cssparser::Parser;

use super::tokens::{PResult, invalid, keyword_of};

/// Writes the normalised list `input` holds to `out` (cleared first).
/// Fails, leaving `out` unspecified, if it is not a valid list.
pub fn normalize(input: &mut Parser<'_>, out: &mut String) -> PResult<()> {
    out.clear();
    list(input, &mut |text| out.push_str(text))
}

/// Checks that `input` holds a valid list, without writing it anywhere.
pub fn validate(input: &mut Parser<'_>) -> PResult<()> {
    list(input, &mut |_| {})
}

fn list(input: &mut Parser<'_>, write: &mut dyn FnMut(&str)) -> PResult<()> {
    loop {
        family(input, write)?;
        if input.is_exhausted() {
            return Ok(());
        }
        input.expect_comma()?;
        write(", ");
    }
}

/// One family: a string, or one or more identifiers.
fn family(input: &mut Parser<'_>, write: &mut dyn FnMut(&str)) -> PResult<()> {
    if let Ok(name) = input.try_parse(|input| input.expect_string_cloned()) {
        if name.contains([',', '"']) {
            write("\"");
            write(&name.replace('"', "\\\""));
            write("\"");
        } else {
            write(&name);
        }
        return Ok(());
    }
    let mut words = 0;
    let mut reserved = false;
    while let Ok(word) = input.try_parse(|input| input.expect_ident_cloned()) {
        if words > 0 {
            write(" ");
        }
        write(&word);
        reserved = keyword_of(&word).is_some_and(|k| k.is_css_wide())
            || word.eq_ignore_ascii_case("default");
        words += 1;
    }
    // A lone CSS-wide keyword (or `default`) is not a family name.
    if words == 0 || (words == 1 && reserved) {
        return invalid();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn normalized(css: &str) -> Option<String> {
        let mut out = String::new();
        let mut input = Parser::new(css);
        input
            .parse_entirely(|input| normalize(input, &mut out))
            .ok()
            .map(|()| out)
    }

    #[test]
    fn lists_normalise() {
        assert_eq!(
            normalized("Arial,  'Helvetica Neue' ,sans-serif").as_deref(),
            Some("Arial, Helvetica Neue, sans-serif")
        );
        assert_eq!(
            normalized("Segoe   UI, \"a,b\"").as_deref(),
            Some("Segoe UI, \"a,b\"")
        );
        assert_eq!(normalized("LwFixed").as_deref(), Some("LwFixed"));
    }

    #[test]
    fn invalid_lists_are_refused() {
        assert_eq!(normalized(""), None);
        assert_eq!(normalized("Arial,"), None);
        assert_eq!(normalized("inherit"), None);
        assert_eq!(normalized("Arial, 12px"), None);
        assert_eq!(normalized("Arial;"), None);
    }
}
