//! Line-break opportunities (UAX #14), the seam P0-1's decision plugs into:
//! the `unicode-linebreak` crate (`docs/DECISIONS.md`) yields
//! `(byte offset, mandatory or allowed)`, tailored here to what Chrome
//! does. Everything else in `inline/` sees only [`opportunities`] and
//! [`breaks_between_letters`].
//!
//! The tailoring: between two printable ASCII characters Chrome does not
//! ask ICU but reads its own table (Blink's `kAsciiLineBreakTable`), which
//! allows a break only after `-` and `?` and before an opening bracket.
//! So a URL breaks after `with-` and `segments?` but never after `/`, where
//! UAX #14 would (`inline-long-url-word-break`).

use unicode_linebreak::{BreakClass, BreakOpportunity, break_property, linebreaks};

/// Whether a line may or must break at an opportunity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Break {
    Allowed,
    Mandatory,
}

/// The break opportunities in `text`, in order: each is the byte offset
/// the next line would start at. The last is always at `text.len()` and
/// mandatory, as UAX #14 puts one at the end of text (once, even when the
/// text ends in a newline).
pub fn opportunities(text: &str) -> impl Iterator<Item = (usize, Break)> + '_ {
    let mut uax14 = linebreaks(text).peekable();
    let mut chars = text.char_indices();
    let mut previous: Option<char> = None;
    let mut done = false;
    std::iter::from_fn(move || {
        for (offset, c) in chars.by_ref() {
            let before = previous.replace(c);
            while uax14.next_if(|&(at, _)| at < offset).is_some() {}
            let found = uax14.next_if(|&(at, _)| at == offset).map(|(_, kind)| kind);
            let Some(before) = before else {
                continue;
            };
            let kind = match (ascii_printable(before), ascii_printable(c)) {
                (Some(before), Some(after)) => {
                    ascii_allows(before, after).then_some(BreakOpportunity::Allowed)
                }
                _ => found,
            };
            match kind {
                Some(BreakOpportunity::Allowed) => return Some((offset, Break::Allowed)),
                Some(BreakOpportunity::Mandatory) => return Some((offset, Break::Mandatory)),
                None => {}
            }
        }
        if done {
            return None;
        }
        done = true;
        Some((text.len(), Break::Mandatory))
    })
}

/// Whether `word-break: break-all` adds a break between `before` and
/// `after`: it treats letters and digits as ideographs (CSS Text 3 §5.2),
/// so any two of them may be split, while the rules about punctuation
/// still hold (no line starts with `/` or `.`).
pub fn breaks_between_letters(before: char, after: char) -> bool {
    is_letter(before) && is_letter(after)
}

fn is_letter(c: char) -> bool {
    matches!(
        break_property(u32::from(c)),
        BreakClass::Alphabetic
            | BreakClass::HebrewLetter
            | BreakClass::Numeric
            | BreakClass::ComplexContext
            | BreakClass::Ambiguous
            | BreakClass::Ideographic
            | BreakClass::HangulLvSyllable
            | BreakClass::HangulLvtSyllable
            | BreakClass::HangulLJamo
            | BreakClass::HangulVJamo
            | BreakClass::HangulTJamo
    )
}

/// `c` as a byte if it is printable ASCII other than the space, the range
/// Blink's table covers.
fn ascii_printable(c: char) -> Option<u8> {
    u8::try_from(c).ok().filter(|b| (0x21..=0x7e).contains(b))
}

/// Blink's ASCII table, reduced to the breaks it allows: after a hyphen
/// before a letter, after a question mark before a letter or digit, and
/// before an opening bracket after a letter or digit.
fn ascii_allows(before: u8, after: u8) -> bool {
    match before {
        b'-' => after.is_ascii_alphabetic(),
        b'?' => after.is_ascii_alphanumeric(),
        _ => before.is_ascii_alphanumeric() && matches!(after, b'(' | b'[' | b'{' | b'<'),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(text: &str) -> Vec<(usize, Break)> {
        opportunities(text).collect()
    }

    fn allowed(text: &str) -> Vec<usize> {
        opportunities(text)
            .filter(|&(_, kind)| kind == Break::Allowed)
            .map(|(offset, _)| offset)
            .collect()
    }

    #[test]
    fn breaks_after_space_runs_and_at_the_end() {
        assert_eq!(
            all("ab  cd e"),
            [
                (4, Break::Allowed),
                (7, Break::Allowed),
                (8, Break::Mandatory)
            ]
        );
    }

    #[test]
    fn newlines_are_mandatory() {
        assert_eq!(all("a\nb"), [(2, Break::Mandatory), (3, Break::Mandatory)]);
        assert_eq!(all("a\n"), [(2, Break::Mandatory)]);
    }

    #[test]
    fn offsets_are_byte_offsets_on_char_boundaries() {
        let text = "\u{e9}t\u{e9} \u{e0} \u{4e00}\u{4e00}";
        for (offset, _) in opportunities(text) {
            assert!(text.is_char_boundary(offset));
        }
        assert_eq!(all(""), [(0, Break::Mandatory)]);
    }

    #[test]
    fn urls_break_like_chrome() {
        // `inline-long-url-word-break`: after `with-`, `many-` and
        // `segments?`, never after a slash or a dot.
        let url = "https://example.com/a/very/long/path/with-many-segments?query=string";
        assert_eq!(allowed(url), [42, 47, 56]);
        assert_eq!(allowed("a/slash/path, x"), [14]);
        assert_eq!(allowed("12-34 a-b"), [6, 8]);
        assert_eq!(allowed("f(x) [y]"), [1, 5]);
    }

    #[test]
    fn non_breaking_spaces_glue_and_ideographs_break() {
        assert_eq!(allowed("and\u{a0}no\u{a0}break here."), [15]);
        assert_eq!(allowed("\u{4e00}\u{4e00}\u{4e00}"), [3, 6]);
        // An atomic inline stands in as U+FFFC: breaks on both sides.
        assert_eq!(allowed("x\u{fffc}\u{fffc}y"), [1, 4, 7]);
    }

    #[test]
    fn break_all_splits_letters_but_not_before_punctuation() {
        assert!(breaks_between_letters('a', 'b'));
        assert!(breaks_between_letters('1', 'x'));
        assert!(!breaks_between_letters('h', '/'));
        assert!(!breaks_between_letters('e', '.'));
        assert!(!breaks_between_letters(' ', 'a'));
    }
}
