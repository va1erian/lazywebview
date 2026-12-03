//! The compatibility mode a doctype selects (HTML spec, "the initial
//! insertion mode"). Chrome follows these tables, so a mail without a
//! doctype, or with an old one, lays out in quirks mode.

use super::token::DoctypeToken;
use crate::dom::QuirksMode;

/// Public identifiers that select quirks mode when they are the whole
/// identifier (compared without regard to case).
const QUIRKY_PUBLIC_IDS: &[&str] = &[
    "-//W3O//DTD W3 HTML Strict 3.0//EN//",
    "-/W3C/DTD HTML 4.0 Transitional/EN",
    "HTML",
];

const QUIRKY_SYSTEM_ID: &str = "http://www.ibm.com/data/dtd/v11/ibmxhtml1-transitional.dtd";

/// Public identifier prefixes that select quirks mode.
const QUIRKY_PUBLIC_PREFIXES: &[&str] = &[
    "+//Silmaril//dtd html Pro v0r11 19970101//",
    "-//AS//DTD HTML 3.0 asWedit + extensions//",
    "-//AdvaSoft Ltd//DTD HTML 3.0 asWedit + extensions//",
    "-//IETF//DTD HTML 2.0 Level 1//",
    "-//IETF//DTD HTML 2.0 Level 2//",
    "-//IETF//DTD HTML 2.0 Strict Level 1//",
    "-//IETF//DTD HTML 2.0 Strict Level 2//",
    "-//IETF//DTD HTML 2.0 Strict//",
    "-//IETF//DTD HTML 2.0//",
    "-//IETF//DTD HTML 2.1E//",
    "-//IETF//DTD HTML 3.0//",
    "-//IETF//DTD HTML 3.2 Final//",
    "-//IETF//DTD HTML 3.2//",
    "-//IETF//DTD HTML 3//",
    "-//IETF//DTD HTML Level 0//",
    "-//IETF//DTD HTML Level 1//",
    "-//IETF//DTD HTML Level 2//",
    "-//IETF//DTD HTML Level 3//",
    "-//IETF//DTD HTML Strict Level 0//",
    "-//IETF//DTD HTML Strict Level 1//",
    "-//IETF//DTD HTML Strict Level 2//",
    "-//IETF//DTD HTML Strict Level 3//",
    "-//IETF//DTD HTML Strict//",
    "-//IETF//DTD HTML//",
    "-//Metrius//DTD Metrius Presentational//",
    "-//Microsoft//DTD Internet Explorer 2.0 HTML Strict//",
    "-//Microsoft//DTD Internet Explorer 2.0 HTML//",
    "-//Microsoft//DTD Internet Explorer 2.0 Tables//",
    "-//Microsoft//DTD Internet Explorer 3.0 HTML Strict//",
    "-//Microsoft//DTD Internet Explorer 3.0 HTML//",
    "-//Microsoft//DTD Internet Explorer 3.0 Tables//",
    "-//Netscape Comm. Corp.//DTD HTML//",
    "-//Netscape Comm. Corp.//DTD Strict HTML//",
    "-//O'Reilly and Associates//DTD HTML 2.0//",
    "-//O'Reilly and Associates//DTD HTML Extended 1.0//",
    "-//O'Reilly and Associates//DTD HTML Extended Relaxed 1.0//",
    "-//SQ//DTD HTML 2.0 HoTMetaL + extensions//",
    "-//SoftQuad Software//DTD HoTMetaL PRO 6.0::19990601::extensions to HTML 4.0//",
    "-//SoftQuad//DTD HoTMetaL PRO 4.0::19971010::extensions to HTML 4.0//",
    "-//Spyglass//DTD HTML 2.0 Extended//",
    "-//Sun Microsystems Corp.//DTD HotJava HTML//",
    "-//Sun Microsystems Corp.//DTD HotJava Strict HTML//",
    "-//W3C//DTD HTML 3 1995-03-24//",
    "-//W3C//DTD HTML 3.2 Draft//",
    "-//W3C//DTD HTML 3.2 Final//",
    "-//W3C//DTD HTML 3.2//",
    "-//W3C//DTD HTML 3.2S Draft//",
    "-//W3C//DTD HTML 4.0 Frameset//",
    "-//W3C//DTD HTML 4.0 Transitional//",
    "-//W3C//DTD HTML Experimental 19960712//",
    "-//W3C//DTD HTML Experimental 970421//",
    "-//W3C//DTD W3 HTML//",
    "-//W3O//DTD W3 HTML 3.0//",
    "-//WebTechs//DTD Mozilla HTML 2.0//",
    "-//WebTechs//DTD Mozilla HTML//",
];

/// Prefixes that select quirks mode only without a system identifier, and
/// limited-quirks mode with one.
const HTML4_FRAMESET_OR_TRANSITIONAL: &[&str] = &[
    "-//W3C//DTD HTML 4.01 Frameset//",
    "-//W3C//DTD HTML 4.01 Transitional//",
];

/// Prefixes that select limited-quirks mode.
const LIMITED_QUIRKS_PREFIXES: &[&str] = &[
    "-//W3C//DTD XHTML 1.0 Frameset//",
    "-//W3C//DTD XHTML 1.0 Transitional//",
];

fn starts_with_ignore_case(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

fn has_prefix(text: &str, prefixes: &[&str]) -> bool {
    prefixes
        .iter()
        .any(|prefix| starts_with_ignore_case(text, prefix))
}

/// The mode `doctype` selects.
pub(super) fn mode(doctype: &DoctypeToken) -> QuirksMode {
    let public_id = doctype.public_id.as_deref();
    let system_id = doctype.system_id.as_deref();
    let public = public_id.unwrap_or("");
    let is_quirks = doctype.force_quirks
        || doctype.name.as_deref() != Some("html")
        || QUIRKY_PUBLIC_IDS
            .iter()
            .any(|id| public.eq_ignore_ascii_case(id))
        || system_id.is_some_and(|id| id.eq_ignore_ascii_case(QUIRKY_SYSTEM_ID))
        || has_prefix(public, QUIRKY_PUBLIC_PREFIXES)
        || (system_id.is_none() && has_prefix(public, HTML4_FRAMESET_OR_TRANSITIONAL));
    if is_quirks {
        QuirksMode::Quirks
    } else if has_prefix(public, LIMITED_QUIRKS_PREFIXES)
        || (system_id.is_some() && has_prefix(public, HTML4_FRAMESET_OR_TRANSITIONAL))
    {
        QuirksMode::LimitedQuirks
    } else {
        QuirksMode::NoQuirks
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::parse;

    fn doctype(public_id: Option<&str>, system_id: Option<&str>) -> DoctypeToken {
        DoctypeToken {
            name: Some("html".into()),
            public_id: public_id.map(Into::into),
            system_id: system_id.map(Into::into),
            force_quirks: false,
        }
    }

    #[test]
    fn a_plain_doctype_is_standards_mode() {
        assert_eq!(mode(&doctype(None, None)), QuirksMode::NoQuirks);
        let strict = doctype(
            Some("-//W3C//DTD HTML 4.01//EN"),
            Some("http://www.w3.org/TR/html4/strict.dtd"),
        );
        assert_eq!(mode(&strict), QuirksMode::NoQuirks);
        let xhtml_strict = doctype(Some("-//W3C//DTD XHTML 1.0 Strict//EN"), Some("x"));
        assert_eq!(mode(&xhtml_strict), QuirksMode::NoQuirks);
    }

    #[test]
    fn xhtml_transitional_and_frameset_are_limited_quirks() {
        for id in [
            "-//W3C//DTD XHTML 1.0 Transitional//EN",
            "-//W3C//DTD XHTML 1.0 Frameset//EN",
        ] {
            let system = Some("http://www.w3.org/TR/xhtml1/DTD/xhtml1-transitional.dtd");
            assert_eq!(mode(&doctype(Some(id), system)), QuirksMode::LimitedQuirks);
            assert_eq!(mode(&doctype(Some(id), None)), QuirksMode::LimitedQuirks);
        }
    }

    #[test]
    fn html_4_01_transitional_depends_on_the_system_identifier() {
        let id = Some("-//W3C//DTD HTML 4.01 Transitional//EN");
        assert_eq!(mode(&doctype(id, None)), QuirksMode::Quirks);
        let url = Some("http://www.w3.org/TR/html4/loose.dtd");
        assert_eq!(mode(&doctype(id, url)), QuirksMode::LimitedQuirks);
    }

    #[test]
    fn every_listed_public_identifier_is_quirks_mode() {
        for &prefix in QUIRKY_PUBLIC_PREFIXES {
            let lower = prefix.to_ascii_lowercase();
            for id in [prefix.to_owned(), format!("{prefix}x"), lower] {
                let system = Some("http://example.test/x.dtd");
                assert_eq!(
                    mode(&doctype(Some(&id), system)),
                    QuirksMode::Quirks,
                    "{id}"
                );
            }
        }
        for &id in QUIRKY_PUBLIC_IDS {
            assert_eq!(mode(&doctype(Some(id), None)), QuirksMode::Quirks, "{id}");
        }
        assert_eq!(
            mode(&doctype(
                Some("-//W3O//DTD W3 HTML Strict 3.0//EN//x"),
                None
            )),
            QuirksMode::NoQuirks
        );
    }

    #[test]
    fn the_ibm_system_identifier_is_quirks_mode() {
        let system = Some("HTTP://www.ibm.com/data/dtd/v11/ibmxhtml1-transitional.dtd");
        assert_eq!(mode(&doctype(None, system)), QuirksMode::Quirks);
    }

    #[test]
    fn a_missing_or_other_name_forces_quirks_mode() {
        let mut token = doctype(None, None);
        token.name = None;
        assert_eq!(mode(&token), QuirksMode::Quirks);
        token.name = Some("foo".into());
        assert_eq!(mode(&token), QuirksMode::Quirks);
    }

    #[test]
    fn the_parser_stores_the_mode_and_the_doctype_as_written() {
        let document = parse(
            "<!DOCTYPE HTML PUBLIC \"-//W3C//DTD XHTML 1.0 Transitional//EN\" 'http://x/y.dtd'><p>",
        );
        assert_eq!(document.quirks_mode, QuirksMode::LimitedQuirks);
        let doctype = document.doctype.unwrap_or_default();
        assert_eq!(doctype.name, "html");
        assert_eq!(doctype.public_id, "-//W3C//DTD XHTML 1.0 Transitional//EN");
        assert_eq!(doctype.system_id, "http://x/y.dtd");
    }

    #[test]
    fn no_doctype_is_quirks_mode_and_a_late_one_is_ignored() {
        for html in ["<p>x", "", "<p><!DOCTYPE html>", "<!-- c --><p>"] {
            let document = parse(html);
            assert_eq!(document.quirks_mode, QuirksMode::Quirks, "{html}");
            assert!(document.doctype.is_none(), "{html}");
        }
        assert_eq!(parse("<!DOCTYPE html>").quirks_mode, QuirksMode::NoQuirks);
    }

    #[test]
    fn a_broken_doctype_forces_quirks_mode() {
        for html in [
            "<!DOCTYPE html",
            "<!DOCTYPE html bogus>",
            "<!DOCTYPE>",
            "<!DOCTYPE html PUBLIC>",
        ] {
            assert_eq!(parse(html).quirks_mode, QuirksMode::Quirks, "{html}");
        }
    }
}
