//! Which URLs the host will act on. Mail is written by strangers: a page
//! must not make the host read a local file or reach a UNC share, so only an
//! allow-list gets through and everything else (`file:`, `//server/share`,
//! `\\server`, drive paths, relative paths, `cid:`, unknown schemes) is
//! refused.

use crate::limits::MAX_ENCODED_BYTES;

/// Where an image's bytes come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageSource<'a> {
    /// A `data:` URL: decoded in place.
    Data(&'a str),
    /// An `http(s)` URL: fetched only through the host's `ImageFetcher`.
    Remote(&'a str),
}

/// What to do with an image URL, or `None` to refuse it.
pub fn image_source(url: &str) -> Option<ImageSource<'_>> {
    let url = trim(url);
    if has_scheme(url, "data:") {
        Some(ImageSource::Data(url))
    } else if has_scheme(url, "http://") || has_scheme(url, "https://") {
        Some(ImageSource::Remote(url))
    } else {
        None
    }
}

/// The `href` of a clicked link if the host may hand it on, trimmed;
/// `None` for `javascript:`, `file:`, UNC and every scheme that is not web
/// or mail. A view adds its host's own schemes on top
/// ([`LinkSchemes`](crate::links::LinkSchemes)).
pub fn link_target(href: &str) -> Option<&str> {
    let href = trim(href);
    (!href.chars().any(char::is_control)
        && ["http://", "https://", "mailto:", "tel:"]
            .iter()
            .any(|scheme| has_scheme(href, scheme)))
    .then_some(href)
}

/// Browsers ignore leading and trailing control characters and spaces in a
/// URL, so `" file:///c"` is a file URL; trimming first keeps the prefix
/// test honest. Tabs and newlines inside the scheme make it fail the prefix
/// test, which refuses it.
pub(crate) fn trim(url: &str) -> &str {
    url.trim_matches(|c: char| c <= ' ')
}

fn has_scheme(url: &str, scheme: &str) -> bool {
    url.get(..scheme.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(scheme))
}

/// The bytes a `data:` URL carries (base64 or percent-encoded), or `None`
/// when it is malformed or larger than [`MAX_ENCODED_BYTES`].
pub fn decode_data_url(url: &str) -> Option<Vec<u8>> {
    let body = trim(url).get("data:".len()..)?;
    let (header, payload) = body.split_once(',')?;
    // The payload must fit in MAX_ENCODED_BYTES once decoded; base64 and
    // percent-encoding never shrink it by more than a third.
    if payload.len() / 3 * 2 > MAX_ENCODED_BYTES {
        return None;
    }
    let base64 = header
        .rsplit(';')
        .next()
        .is_some_and(|last| last.trim().eq_ignore_ascii_case("base64"));
    let bytes = if base64 {
        base64_decode(payload)?
    } else {
        percent_decode(payload)
    };
    (bytes.len() <= MAX_ENCODED_BYTES).then_some(bytes)
}

fn base64_value(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' | b'-' => Some(62),
        b'/' | b'_' => Some(63),
        _ => None,
    }
}

/// Standard and URL-safe base64, white space ignored, padding optional.
fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut buffer, mut bits) = (0u32, 0u32);
    for byte in text.bytes() {
        if byte == b'=' || byte.is_ascii_whitespace() {
            continue;
        }
        buffer = (buffer << 6) | u32::from(base64_value(byte)?);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Some(out)
}

fn percent_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let escaped = (byte == b'%')
            .then(|| bytes.get(at + 1..at + 3))
            .flatten()
            .filter(|pair| pair.iter().all(u8::is_ascii_hexdigit))
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match escaped {
            Some(value) => {
                out.push(value);
                at += 3;
            }
            None => {
                out.push(byte);
                at += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_data_and_web_images_are_allowed() {
        assert!(matches!(
            image_source("data:image/gif;base64,AAAA"),
            Some(ImageSource::Data(_))
        ));
        assert!(matches!(
            image_source("HTTPS://example.com/a.png"),
            Some(ImageSource::Remote(_))
        ));
        assert!(matches!(
            image_source("  http://example.com/a.png\n"),
            Some(ImageSource::Remote("http://example.com/a.png"))
        ));
    }

    #[test]
    fn local_and_unknown_schemes_are_refused() {
        for url in [
            "file:///C:/Windows/win.ini",
            " FILE:///etc/passwd",
            "fi\nle:///etc/passwd",
            "//server/share/a.png",
            "\\\\server\\share\\a.png",
            "http:\\\\server\\a.png",
            "C:\\Users\\me\\a.png",
            "C:/Users/me/a.png",
            "/etc/passwd",
            "a.png",
            "cid:logo@example.com",
            "ftp://example.com/a.png",
            "javascript:alert(1)",
            "blob:https://example.com/x",
            "",
        ] {
            assert_eq!(image_source(url), None, "{url:?}");
        }
    }

    #[test]
    fn links_are_vetted_the_same_way() {
        assert_eq!(
            link_target(" https://a.example/x "),
            Some("https://a.example/x")
        );
        assert_eq!(link_target("mailto:a@b.c"), Some("mailto:a@b.c"));
        for href in [
            "javascript:alert(1)",
            "file:///c",
            "\\\\host\\x",
            "#top",
            "data:text/html,x",
            "",
        ] {
            assert_eq!(link_target(href), None, "{href:?}");
        }
    }

    #[test]
    fn decodes_base64_data_urls() {
        assert_eq!(
            decode_data_url("data:text/plain;base64,aGk="),
            Some(b"hi".to_vec())
        );
        assert_eq!(decode_data_url("data:;base64,aGk"), Some(b"hi".to_vec()));
        assert_eq!(
            decode_data_url("data:;base64,a G\nk="),
            Some(b"hi".to_vec())
        );
        assert_eq!(decode_data_url("data:;base64,a$k="), None);
    }

    #[test]
    fn decodes_percent_encoded_data_urls() {
        assert_eq!(
            decode_data_url("data:,a%20b%zz%"),
            Some(b"a b%zz%".to_vec())
        );
        assert_eq!(decode_data_url("data:no comma"), None);
        assert_eq!(decode_data_url("data:,%+f"), Some(b"%+f".to_vec()));
    }

    #[test]
    fn links_with_control_characters_are_refused() {
        assert_eq!(
            link_target(
                "https://example.com/a
b"
            ),
            None
        );
        assert_eq!(
            link_target(" https://example.com/ "),
            Some("https://example.com/")
        );
    }

    #[test]
    fn refuses_an_oversized_payload_without_decoding_it() {
        let huge = format!("data:;base64,{}", "A".repeat(MAX_ENCODED_BYTES * 2));
        assert_eq!(decode_data_url(&huge), None);
    }
}
