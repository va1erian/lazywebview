//! Which link clicks reach the host as a target, and what it is told about
//! the rest.
//!
//! The default set is [`url::link_target`]'s: web and mail. A host with
//! schemes of its own (an attachment link, a "reconnect" link) lists them in
//! a [`LinkSchemes`]; everything else is refused, and the click is reported
//! as refused so the host can say so instead of doing nothing.

use std::fmt;

use crate::limits::MAX_REFUSED_HREF_CHARS;
use crate::url;
use crate::widget::WebViewEvent;

/// The schemes [`url::link_target`] already decides on. Listing one changes
/// nothing: `http` and `https` keep needing their `//`, which is what
/// refuses `http:\\server\share`.
const BUILT_IN: [&str; 4] = ["http", "https", "mailto", "tel"];

/// A scheme a host asked for that is not a scheme name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidScheme(pub String);

impl fmt::Display for InvalidScheme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` is not a URL scheme name", self.0)
    }
}

impl std::error::Error for InvalidScheme {}

/// The link schemes a view hands on: the built-in ones (`http://`,
/// `https://`, `mailto:`, `tel:`) and those the host added.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkSchemes {
    extra: Vec<Box<str>>,
}

impl LinkSchemes {
    /// The built-in schemes and `extra`. Each name is written without its
    /// colon (`"esmail-attachment"`) and must be a scheme name: an ASCII
    /// letter, then letters, digits, `+`, `-` or `.`; at least two
    /// characters, because one letter and a colon is a drive path.
    /// `javascript`, `file` and `data` are refused unless listed here.
    pub fn new(extra: &[&str]) -> Result<LinkSchemes, InvalidScheme> {
        let mut schemes = LinkSchemes::default();
        for &name in extra {
            if !is_scheme_name(name) {
                return Err(InvalidScheme(name.to_owned()));
            }
            if !BUILT_IN
                .iter()
                .any(|known| known.eq_ignore_ascii_case(name))
            {
                schemes.extra.push(name.into());
            }
        }
        Ok(schemes)
    }

    /// The `href` of a link if the host may be handed it, trimmed. Schemes
    /// compare without regard to case; an `href` holding a control character
    /// is refused whatever its scheme.
    pub fn target<'a>(&self, href: &'a str) -> Option<&'a str> {
        url::link_target(href).or_else(|| {
            let href = url::trim(href);
            let (scheme, _) = href.split_once(':')?;
            (self
                .extra
                .iter()
                .any(|name| name.eq_ignore_ascii_case(scheme))
                && !href.chars().any(char::is_control))
            .then_some(href)
        })
    }

    /// What a click on a link to `href` tells the host; nothing for a link
    /// that names no target at all.
    pub(crate) fn click(&self, href: &str) -> Option<WebViewEvent> {
        if let Some(target) = self.target(href) {
            return Some(WebViewEvent::LinkClicked(target.to_owned()));
        }
        let shown = displayable(href);
        (!shown.is_empty()).then_some(WebViewEvent::LinkRefused(shown))
    }
}

fn is_scheme_name(name: &str) -> bool {
    let mut chars = name.chars();
    name.len() >= 2
        && chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

/// A refused `href` made fit to show a user: the page wrote it, so control
/// characters and the invisible ones that reorder or hide text are dropped,
/// the white space around it goes, and it is cut to
/// [`MAX_REFUSED_HREF_CHARS`] with an ellipsis.
fn displayable(href: &str) -> String {
    let mut kept = href
        .chars()
        .filter(|&c| !is_hidden(c))
        .skip_while(|c| c.is_whitespace());
    let mut shown: String = kept.by_ref().take(MAX_REFUSED_HREF_CHARS).collect();
    let cut = kept.any(|c| !c.is_whitespace());
    shown.truncate(shown.trim_end().len());
    if cut {
        shown.push('…');
    }
    shown
}

/// Control characters, and the characters that draw nothing but can break,
/// reverse or hide what is around them: line and paragraph separators; bidi
/// marks, embeddings, overrides and isolates; zero-width spaces and joiners;
/// the soft hyphen; blank fillers; annotation marks; variation selectors and
/// tags.
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{00AD}'
                | '\u{034F}'
                | '\u{061C}'
                | '\u{115F}'..='\u{1160}'
                | '\u{17B4}'..='\u{17B5}'
                | '\u{180B}'..='\u{180F}'
                | '\u{200B}'..='\u{200F}'
                | '\u{2028}'..='\u{202E}'
                | '\u{2060}'..='\u{206F}'
                | '\u{2800}'
                | '\u{3164}'
                | '\u{FE00}'..='\u{FE0F}'
                | '\u{FEFF}'
                | '\u{FFA0}'
                | '\u{FFF0}'..='\u{FFFB}'
                | '\u{1BCA0}'..='\u{1BCA3}'
                | '\u{1D173}'..='\u{1D17A}'
                | '\u{E0000}'..='\u{E0FFF}'
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schemes(extra: &[&str]) -> LinkSchemes {
        LinkSchemes::new(extra).unwrap_or_else(|error| panic!("{error}"))
    }

    fn refused(text: &str) -> Option<WebViewEvent> {
        Some(WebViewEvent::LinkRefused(text.to_owned()))
    }

    #[test]
    fn the_default_set_is_web_and_mail() {
        let default = LinkSchemes::default();
        for href in [
            "http://a.example/",
            "https://a.example/x",
            "mailto:a@b.example",
            "tel:+15550100",
        ] {
            assert_eq!(default.target(href), Some(href), "{href:?}");
        }
        for href in [
            "javascript:alert(1)",
            "file:///c",
            "data:text/html,x",
            "esmail-attachment:3",
            "C:\\Users\\me\\a.html",
            "\\\\host\\share",
            "//host/share",
            "#top",
            "a.html",
        ] {
            assert_eq!(default.target(href), None, "{href:?}");
        }
    }

    #[test]
    fn a_host_scheme_is_handed_on() {
        let links = schemes(&["esmail-attachment", "esmail-reconnect"]);
        assert_eq!(
            links.target(" esmail-attachment:3 "),
            Some("esmail-attachment:3")
        );
        assert_eq!(links.target("esmail-reconnect:"), Some("esmail-reconnect:"));
        assert_eq!(
            links.target("https://a.example/"),
            Some("https://a.example/")
        );
        assert_eq!(
            links.click("esmail-attachment:3"),
            Some(WebViewEvent::LinkClicked("esmail-attachment:3".to_owned()))
        );
    }

    #[test]
    fn a_scheme_the_host_did_not_list_stays_refused() {
        let links = schemes(&["esmail-attachment"]);
        for href in [
            "javascript:alert(1)",
            "file:///c",
            "data:text/html,x",
            "esmail-attachment-x:3",
            "esmail-attachmen:3",
            "esmail-attachment",
            "x esmail-attachment:3",
            "/esmail-attachment:3",
        ] {
            assert_eq!(links.target(href), None, "{href:?}");
        }
        assert_eq!(schemes(&["file"]).target("file:///c"), Some("file:///c"));
    }

    #[test]
    fn schemes_compare_without_case() {
        let links = schemes(&["ESmail-Attachment"]);
        assert_eq!(
            links.target("esMAIL-attachment:3"),
            Some("esMAIL-attachment:3")
        );
        assert_eq!(
            links.target("HTTPS://a.example/"),
            Some("HTTPS://a.example/")
        );
        assert_eq!(links.target("JavaScript:alert(1)"), None);
    }

    #[test]
    fn listing_a_built_in_scheme_does_not_loosen_it() {
        let links = schemes(&["http", "HTTPS", "mailto"]);
        assert_eq!(links, LinkSchemes::default());
        assert_eq!(links.target("http:\\\\server\\share"), None);
        assert_eq!(links.target("https:a.example"), None);
        assert_eq!(links.target("http://a.example/"), Some("http://a.example/"));
    }

    #[test]
    fn only_scheme_names_can_be_added() {
        for name in [
            "",
            "c",
            "esmail:",
            "esmail://",
            "1esmail",
            "-esmail",
            "es mail",
            "es\tmail",
            "esmäil",
            "es/mail",
        ] {
            assert_eq!(
                LinkSchemes::new(&["ok", name]),
                Err(InvalidScheme(name.to_owned())),
                "{name:?}"
            );
        }
        assert!(LinkSchemes::new(&["a1+b-c.d"]).is_ok());
    }

    #[test]
    fn control_characters_refuse_any_scheme() {
        let links = schemes(&["esmail-attachment"]);
        for href in [
            "esmail-attachment:3\n4",
            "esmail-attachment:\u{0}x",
            "esmail-\tattachment:3",
            "https://a.example/\r\nx",
            "esmail-attachment:3\u{85}",
        ] {
            assert_eq!(links.target(href), None, "{href:?}");
        }
        assert_eq!(
            links.click("esmail-attachment:3\n4"),
            refused("esmail-attachment:34")
        );
    }

    #[test]
    fn a_refused_click_reports_the_href_made_displayable() {
        let links = LinkSchemes::default();
        assert_eq!(
            links.click(" javascript:alert(1) "),
            refused("javascript:alert(1)")
        );
        assert_eq!(links.click("#top"), refused("#top"));
        assert_eq!(
            links.click("file:///c/\u{202E}txt.exe\u{200B}\u{7}\u{2066}"),
            refused("file:///c/txt.exe")
        );
        let hidden = "\u{AD}\u{34F}\u{61C}\u{115F}\u{1160}\u{17B4}\u{180B}\u{180E}\u{200F}\
                      \u{2028}\u{2029}\u{2060}\u{206A}\u{206F}\u{2800}\u{3164}\u{FE0F}\u{FEFF}\
                      \u{FFA0}\u{FFF9}\u{FFFB}\u{1BCA0}\u{1D173}\u{E0001}\u{E0100}\u{E0FFF}\u{85}";
        for hidden in hidden.chars() {
            assert_eq!(
                links.click(&format!("x:a{hidden}b")),
                refused("x:ab"),
                "{hidden:?}"
            );
        }
        assert_eq!(links.click("\u{202E} x: a \u{200B} "), refused("x: a"));
        assert_eq!(
            links.click("https://a.example/"),
            Some(WebViewEvent::LinkClicked("https://a.example/".to_owned()))
        );
    }

    #[test]
    fn a_link_to_nothing_reports_nothing() {
        let links = LinkSchemes::default();
        for href in [
            "",
            "  \t\n",
            "\u{0}\u{1}",
            " \u{202E}\u{200B}",
            " \u{202E} \u{200B}",
            "\u{A0}\u{3000}",
            "\u{2800}",
            "\u{34F}",
        ] {
            assert_eq!(links.click(href), None, "{href:?}");
        }
    }

    #[test]
    fn an_overlong_refused_href_is_cut_on_a_character() {
        let links = LinkSchemes::default();
        let exact = format!("x:{}", "é".repeat(MAX_REFUSED_HREF_CHARS - 2));
        assert_eq!(links.click(&exact), refused(&exact));
        let long = format!("x:{}", "é".repeat(4 * MAX_REFUSED_HREF_CHARS));
        assert_eq!(links.click(&long), refused(&format!("{exact}…")));
        let noisy = "\u{1}é".repeat(100_000);
        let Some(WebViewEvent::LinkRefused(shown)) = links.click(&noisy) else {
            panic!("a refused click reports the href");
        };
        assert_eq!(shown.chars().count(), MAX_REFUSED_HREF_CHARS + 1);
        assert!(!shown.chars().any(char::is_control));
    }

    #[test]
    fn white_space_at_the_cut_is_not_shown() {
        let links = LinkSchemes::default();
        let exact = format!("x:{}", "a".repeat(MAX_REFUSED_HREF_CHARS - 2));
        let padded = format!("{exact}{}", " ".repeat(1000));
        assert_eq!(links.click(&padded), refused(&exact));
        let spaced = format!("x:{}  b", "a ".repeat(MAX_REFUSED_HREF_CHARS / 2 - 1));
        let Some(WebViewEvent::LinkRefused(shown)) = links.click(&spaced) else {
            panic!("a refused click reports the href");
        };
        assert!(shown.ends_with("a…"), "{shown:?}");
    }

    #[test]
    fn an_overlong_allowed_href_is_handed_on_whole() {
        let long = format!("https://a.example/{}", "a".repeat(100_000));
        assert_eq!(LinkSchemes::default().target(&long), Some(long.as_str()));
    }
}
