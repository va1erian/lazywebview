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
//! quote (`Arial, Helvetica Neue, sans-serif`). A generic family is written
//! in lower case, and a quoted name spelt like one keeps its quotes, so the
//! two stay apart (`monospace` is the generic, `"monospace"` a font name).

use cssparser::{CowRcStr, Parser};

use super::tokens::{PResult, invalid, keyword_of};

/// Every generic family the host maps (`win32ui-webview`'s `families.rs`).
const GENERIC: [&str; 13] = [
    "serif",
    "sans-serif",
    "monospace",
    "cursive",
    "fantasy",
    "system-ui",
    "emoji",
    "math",
    "fangsong",
    "ui-serif",
    "ui-sans-serif",
    "ui-monospace",
    "ui-rounded",
];

fn generic(name: &str) -> Option<&'static str> {
    GENERIC
        .into_iter()
        .find(|generic| name.eq_ignore_ascii_case(generic))
}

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
        if name.contains([',', '"']) || generic(&name).is_some() {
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
    let mut first: Option<CowRcStr<'_>> = None;
    while let Ok(word) = input.try_parse(|input| input.expect_ident_cloned()) {
        if words > 0 {
            if let Some(first) = first.take() {
                write(&first);
            }
            write(" ");
            write(&word);
        } else {
            first = Some(word.clone());
        }
        reserved = keyword_of(&word).is_some_and(|k| k.is_css_wide())
            || word.eq_ignore_ascii_case("default");
        words += 1;
    }
    // A lone generic keyword is written in its canonical, lower-case form.
    if let Some(first) = first {
        write(generic(&first).unwrap_or(&*first));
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
        assert_eq!(normalized("Monospace").as_deref(), Some("monospace"));
        assert_eq!(
            normalized("'monospace', Sans-Serif Neue").as_deref(),
            Some("\"monospace\", Sans-Serif Neue")
        );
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
