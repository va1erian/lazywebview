//! Line-break opportunities (UAX #14), the seam P0-1's decision plugs into:
//! the `unicode-linebreak` crate (`docs/DECISIONS.md`) yields
//! `(byte offset, mandatory or allowed)`, tailored here to what Chrome
//! does. Everything else in `inline/` sees only [`opportunities`] and the
//! `word-break` helpers ([`breaks_between_letters`], [`keeps_together`],
//! [`is_mark`]).
//!
//! The tailoring: between two printable ASCII characters Chrome does not
//! ask ICU but reads its own table (Blink's `kAsciiLineBreakTable`), which
//! allows a break after `-` and `?` before most characters, and before an
//! opening bracket after some punctuation. So a URL breaks after `with-`
//! and `segments?` but never after `/`, where UAX #14 would
//! (`inline-long-url-word-break`), and `2024-2025` breaks after the hyphen,
//! where UAX #14 would not (`inline-break-hyphen-digit`).
//!
//! Two more places where Chrome allows a break that UAX #14 forbids
//! (`inline-break-space-before-punctuation`, `inline-break-around-atomics`):
//! after a run of spaces or tabs, before whatever follows (Blink's
//! `kAfterSpaceRun`, against LB13–LB17: `aaaa : b` and `( b` break after
//! the space), and on both sides of an atomic inline's U+FFFC whatever its
//! neighbour (no-break space, word joiner, `,` `.` `(` `)`), except before
//! a space, tab or line break, which never start a line.

use unicode_linebreak::{BreakClass, BreakOpportunity, break_property, linebreaks};

/// What an atomic inline stands as in the text (`items.rs`).
const ATOMIC: char = '\u{fffc}';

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
    let mut before_previous: Option<char> = None;
    let mut done = false;
    std::iter::from_fn(move || {
        for (offset, c) in chars.by_ref() {
            let before = previous.replace(c);
            let two_before = std::mem::replace(&mut before_previous, before);
            while uax14.next_if(|&(at, _)| at < offset).is_some() {}
            let found = uax14.next_if(|&(at, _)| at == offset).map(|(_, kind)| kind);
            let Some(before) = before else {
                continue;
            };
            let kind = if found == Some(BreakOpportunity::Mandatory) {
                found
            } else if is_space(c) {
                None
            } else if is_space(before) {
                (!ends_line(c)).then_some(BreakOpportunity::Allowed)
            } else if beside_atomic(before, c) {
                Some(BreakOpportunity::Allowed)
            } else {
                match (ascii_printable(before), ascii_printable(c)) {
                    (Some(before), Some(after)) => {
                        ascii_allows(two_before, before, after).then_some(BreakOpportunity::Allowed)
                    }
                    _ => found,
                }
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

/// A space or tab: Blink breaks after a run of them, never before or
/// inside one.
fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t')
}

/// Whether `c` ends a line (a break before it is UAX #14's to decide).
fn ends_line(c: char) -> bool {
    matches!(
        break_property(u32::from(c)),
        BreakClass::Mandatory
            | BreakClass::CarriageReturn
            | BreakClass::LineFeed
            | BreakClass::NextLine
    )
}

/// Whether `before` and `after` are on either side of an atomic inline,
/// with `after` able to start a line: not a line break, a zero-width
/// space, a mark or a joiner.
fn beside_atomic(before: char, after: char) -> bool {
    (before == ATOMIC || after == ATOMIC)
        && !ends_line(after)
        && !matches!(
            break_property(u32::from(after)),
            BreakClass::ZeroWidthSpace | BreakClass::CombiningMark | BreakClass::ZeroWidthJoiner
        )
}

/// Whether `word-break: keep-all` forbids the break between `before` and
/// `after` (CSS Text 3 §5.2). Blink keeps two letters or digits together
/// unless one is of a script broken by dictionary (`ComplexContext`), and
/// judges a combining mark by the one character before it: the caller
/// passes that as `before`. `is_alphanumeric` stands in, approximately,
/// for the general categories L and N (it also takes a few symbols such as
/// circled letters); emoji are neither, so `語😀` still breaks
/// (`inline-break-keep-all`).
pub fn keeps_together(before: char, after: char) -> bool {
    keeps(before) && keeps(after)
}

fn keeps(c: char) -> bool {
    c.is_alphanumeric() && break_property(u32::from(c)) != BreakClass::ComplexContext
}

/// Whether `c` is, approximately, a combining mark (general category M), which
/// `word-break: keep-all` sees through: UAX #14's class CM without the
/// controls and format characters (ZWNJ, bidi controls, tags) it also holds.
pub fn is_mark(c: char) -> bool {
    break_property(u32::from(c)) == BreakClass::CombiningMark
        && !c.is_control()
        && !matches!(c, '\u{61c}' | '\u{200c}'..='\u{206f}' | '\u{e0000}'..='\u{e007f}')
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

/// Blink's ASCII table, reduced to the breaks it allows between `before`
/// and `after`, which follow `two_before`. Measured in Chrome pair by pair
/// (all 94 × 94); `inline-break-hyphen-digit` pins the hyphen's row.
fn ascii_allows(two_before: Option<char>, before: u8, after: u8) -> bool {
    match before {
        // Blink's one exception to its table: a hyphen before a digit ends
        // a line after a letter or digit (`1234-5678`, `ab-12`), but not
        // where it reads as a minus sign (` -1`, `(-1`).
        b'-' if after.is_ascii_digit() => two_before.is_some_and(|c| c.is_ascii_alphanumeric()),
        b'-' => !b"!$),./:;?]}".contains(&after),
        b'?' => !b"!\"'),./:;?]}".contains(&after),
        b'!' | b'"' | b'#' | b'%' | b'&' | b')' | b'*' | b'+' | b',' | b'.' | b':' | b';'
        | b'=' | b'>' | b'\\' | b']' | b'|' | b'}' | b'~' => b"(<[{".contains(&after),
        _ => false,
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
        assert_eq!(allowed("12-34 a-b"), [3, 6, 8]);
        assert_eq!(allowed("f(x) [y]"), [5]);
        assert_eq!(allowed("x),(y"), [3]);
    }

    #[test]
    fn a_hyphen_breaks_before_a_digit_only_after_a_letter_or_digit() {
        // `inline-break-hyphen-digit`.
        assert_eq!(allowed("2024-2025"), [5]);
        assert_eq!(allowed("ab-12"), [3]);
        assert_eq!(allowed("x -12"), [2]);
        assert_eq!(allowed("(-12"), Vec::<usize>::new());
        assert_eq!(allowed("\u{e9}-12"), Vec::<usize>::new());
        assert_eq!(allowed("-12"), Vec::<usize>::new());
        assert_eq!(allowed("1--2"), [2]);
        assert_eq!(allowed("a-.b?\"c?$"), [8]);
    }

    #[test]
    fn non_breaking_spaces_glue_and_ideographs_break() {
        assert_eq!(allowed("and\u{a0}no\u{a0}break here."), [15]);
        assert_eq!(allowed("\u{4e00}\u{4e00}\u{4e00}"), [3, 6]);
        // An atomic inline stands in as U+FFFC: breaks on both sides.
        assert_eq!(allowed("x\u{fffc}\u{fffc}y"), [1, 4, 7]);
    }

    #[test]
    fn a_space_run_allows_a_break_before_anything() {
        // `inline-break-space-before-punctuation`: UAX #14 forbids the
        // break after these spaces (LB13, LB14, LB16); Chrome breaks.
        for text in [
            "ab : c", "ab ; c", "ab ! c", "ab ? c", "ab ) c", "ab / c", "ab , c",
        ] {
            assert_eq!(allowed(text), [3, 5], "{text}");
        }
        assert_eq!(allowed("ab ( c"), [3, 5]);
        assert_eq!(allowed("ab  \t:"), [5]);
        // A no-break space is not a space run.
        assert_eq!(allowed("ab\u{a0}: c"), [6]);
        assert_eq!(all("a \nb"), [(3, Break::Mandatory), (4, Break::Mandatory)]);
    }

    #[test]
    fn an_atomic_inline_breaks_on_both_sides_whatever_its_neighbour() {
        // `inline-atomic-nbsp-breaks`, `inline-break-around-atomics`.
        assert_eq!(allowed("a\u{a0}\u{fffc}\u{a0}b"), [3, 6]);
        assert_eq!(allowed("a\u{2060}\u{fffc}\u{2060}b"), [4, 7]);
        assert_eq!(allowed("(\u{fffc}, x"), [1, 4, 6]);
        assert_eq!(allowed("\u{fffc})."), [3]);
    }

    #[test]
    fn an_atomic_inline_never_puts_a_space_or_newline_at_a_line_start() {
        assert_eq!(allowed("\u{fffc} x"), [4]);
        assert_eq!(allowed("\u{fffc}\t x"), [5]);
        assert_eq!(allowed("\u{fffc}\u{301}x"), [5]);
        assert_eq!(
            all("\u{fffc}\nx"),
            [(4, Break::Mandatory), (5, Break::Mandatory)]
        );
    }

    #[test]
    fn keep_all_keeps_letters_and_digits_together() {
        // `inline-break-keep-all`.
        assert!(keeps_together('\u{65e5}', '\u{672c}'));
        assert!(keeps_together('\u{5b57}', 'a'));
        assert!(keeps_together('c', '1'));
        assert!(keeps_together('\u{30ab}', '\u{30fc}'));
        assert!(keeps_together('\u{d55c}', '\u{ad6d}'));
        assert!(!keeps_together('\u{8a9e}', '\u{1f600}'));
        assert!(!keeps_together('\u{8a9e}', '\u{3001}'));
        assert!(!keeps_together('\u{300d}', '\u{6f22}'));
        // Thai is broken by dictionary, not kept whole.
        assert!(!keeps_together('\u{e44}', '\u{e17}'));
        assert!(is_mark('\u{301}'));
        assert!(!is_mark('a'));
        assert!(!is_mark('\u{200c}'));
        assert!(!is_mark('\u{1}'));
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
