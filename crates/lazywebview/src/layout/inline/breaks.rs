//! Line-break opportunities (UAX #14), the seam P0-1's decision plugs into:
//! the `unicode-linebreak` crate yields exactly `(byte offset, mandatory or
//! allowed)`, and a hand-written subset would too. Everything else in
//! `inline/` sees only [`opportunities`].
//!
//! For now: a break is allowed after a run of spaces, tabs or a zero-width
//! space, and mandatory after a newline and at the end of the text, which is
//! what Latin mail text needs most. Track C2 replaces the body.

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
    let mut chars = text.char_indices().peekable();
    // The end of the text is an opportunity unless a newline ending the
    // text already was.
    let mut end_pending = true;
    std::iter::from_fn(move || {
        while let Some((index, c)) = chars.next() {
            let next = index + c.len_utf8();
            if c == '\n' {
                end_pending = next < text.len();
                return Some((next, Break::Mandatory));
            }
            let breaks_after = matches!(c, ' ' | '\t' | '\u{200B}');
            let run_continues = chars
                .peek()
                .is_some_and(|&(_, n)| matches!(n, ' ' | '\t' | '\u{200B}'));
            if breaks_after && !run_continues && next < text.len() {
                return Some((next, Break::Allowed));
            }
        }
        if !end_pending {
            return None;
        }
        end_pending = false;
        Some((text.len(), Break::Mandatory))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(text: &str) -> Vec<(usize, Break)> {
        opportunities(text).collect()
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
        let text = "\u{e9}t\u{e9} \u{e0}";
        for (offset, _) in opportunities(text) {
            assert!(text.is_char_boundary(offset));
        }
        assert_eq!(all(""), [(0, Break::Mandatory)]);
    }
}
