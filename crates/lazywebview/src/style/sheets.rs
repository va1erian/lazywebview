//! The author style sheets: the text of every `<style>` element whose
//! `type` is CSS and whose `media` matches the viewport, in document order,
//! with at most [`MAX_STYLESHEET_BYTES`] parsed in all.

use crate::css::media::parse_media_query_list;
use crate::css::{MediaEnvironment, ParseMode, Stylesheet, parse_stylesheet_in};
use crate::dom::{Document, Element, Namespace, known};
use crate::limits::MAX_STYLESHEET_BYTES;

/// Parses the document's `<style>` elements.
pub fn author_sheets(
    document: &Document,
    media: &MediaEnvironment,
    mode: ParseMode,
) -> Vec<Stylesheet> {
    let mut sheets = Vec::new();
    let mut budget = MAX_STYLESHEET_BYTES;
    let mut text = String::new();
    for node in document.descendants(document.root()) {
        let Some(element) = document.element(node) else {
            continue;
        };
        if element.name != known::STYLE
            || element.namespace == Namespace::MathMl
            || !applies(element, media)
        {
            continue;
        }
        text.clear();
        for child in document.children(node) {
            text.push_str(document.text(child).unwrap_or(""));
        }
        let kept = prefix(&text, budget);
        budget -= kept.len();
        sheets.push(parse_stylesheet_in(kept, mode));
        if budget == 0 {
            break;
        }
    }
    sheets
}

/// Whether a `<style>` element's `type` names CSS and its `media` matches.
fn applies(element: &Element, media: &MediaEnvironment) -> bool {
    let css = element
        .attribute(known::TYPE)
        .is_none_or(|kind| kind.is_empty() || kind.trim().eq_ignore_ascii_case("text/css"));
    css && element.attribute(known::MEDIA).is_none_or(|queries| {
        parse_media_query_list(&mut cssparser::Parser::new(queries)).matches(media)
    })
}

/// The longest prefix of `text` of at most `bytes` bytes that ends on a
/// character boundary.
pub fn prefix(text: &str, bytes: usize) -> &str {
    let mut end = bytes.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.get(..end).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefixes_end_on_character_boundaries() {
        assert_eq!(prefix("héllo", 2), "h");
        assert_eq!(prefix("héllo", 3), "hé");
        assert_eq!(prefix("abc", 10), "abc");
        assert_eq!(prefix("", 0), "");
    }
}
