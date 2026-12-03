//! Character references (HTML spec, "Character reference state" and the
//! states after it), decoded where the `&` is met.
//!
//! The named table is the spec's complete one (2,125 names, about 25 KiB in
//! the binary, 1.2% of the 2 MiB budget): a mail that writes `&check;` or
//! `&rarr;` must get the same text Chrome does, and a subset would turn the
//! rest into literal text. Lookup is by first letter, then a scan of that
//! letter's names; references are rare enough that nothing finer is needed.

use super::Tokenizer;
use super::entities::{ENTITIES, ENTRY_END, LEGACY, NAME_END};

/// The longest name in the table, `CounterClockwiseContourIntegral`.
const LONGEST_NAME: usize = 31;
const REPLACEMENT: char = '\u{fffd}';

/// Offsets into [`ENTITIES`] where the names starting with each ASCII byte
/// begin; the entry after a byte's is where its names end.
const BUCKETS: [u32; 129] = bucket_offsets(ENTITIES.as_bytes());

const fn bucket_offsets(table: &[u8]) -> [u32; 129] {
    let mut starts = [u32::MAX; 129];
    let mut at_start = true;
    let mut i = 0;
    while i < table.len() {
        if at_start && starts[table[i] as usize] == u32::MAX {
            starts[table[i] as usize] = i as u32;
        }
        at_start = table[i] == ENTRY_END as u8;
        i += 1;
    }
    starts[128] = table.len() as u32;
    let mut byte = 128;
    while byte > 0 {
        byte -= 1;
        if starts[byte] == u32::MAX {
            starts[byte] = starts[byte + 1];
        }
    }
    starts
}

/// The text a named reference stands for.
fn lookup(name: &str) -> Option<&'static str> {
    let first = usize::from(*name.as_bytes().first()?);
    let start = *BUCKETS.get(first)? as usize;
    let end = *BUCKETS.get(first + 1)? as usize;
    ENTITIES
        .get(start..end)?
        .split(ENTRY_END)
        .find_map(|entry| {
            let (entry_name, value) = entry.split_once(NAME_END)?;
            (entry_name == name).then_some(value)
        })
}

/// What `&#128;`..`&#159;` mean: the Windows-1252 characters browsers have
/// always substituted. Zero marks the five code points that stay controls.
const WINDOWS_1252: [u16; 32] = [
    0x20AC, 0, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
    0x0152, 0, 0x017D, 0, 0, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC,
    0x2122, 0x0161, 0x203A, 0x0153, 0, 0x017E, 0x0178,
];

fn numeric_replacement(value: u32) -> char {
    let mapped = value
        .checked_sub(0x80)
        .and_then(|offset| WINDOWS_1252.get(offset as usize))
        .copied()
        .filter(|&code| code != 0);
    match mapped {
        Some(code) => char::from_u32(u32::from(code)).unwrap_or(REPLACEMENT),
        // Zero, surrogates and beyond U+10FFFF are not characters.
        None => char::from_u32(value)
            .filter(|&c| c != '\0')
            .unwrap_or(REPLACEMENT),
    }
}

impl Tokenizer<'_> {
    /// Appends what the reference after a just-consumed `&` stands for to the
    /// text run, or to the attribute value; an `&` that starts no reference
    /// is appended as itself.
    pub(super) fn push_reference(&mut self, in_attribute: bool) {
        let mut decoded = [0u8; 4];
        let text: &str = match self.reference(in_attribute) {
            Some(Decoded::Named(text)) => text,
            Some(Decoded::Numeric(c)) => c.encode_utf8(&mut decoded),
            None => "&",
        };
        if in_attribute {
            self.tag.attribute_value.push_str(text);
        } else {
            self.text.push_str(text);
        }
    }

    fn reference(&mut self, in_attribute: bool) -> Option<Decoded> {
        match self.rest().as_bytes().first()? {
            b'#' => self.numeric_reference().map(Decoded::Numeric),
            byte if byte.is_ascii_alphanumeric() => {
                self.named_reference(in_attribute).map(Decoded::Named)
            }
            _ => None,
        }
    }

    /// `&#65;`, `&#x41;`; nothing is consumed when no digit follows.
    fn numeric_reference(&mut self) -> Option<char> {
        let bytes = self.rest().as_bytes();
        let (first_digit, radix) = match bytes.get(1)? {
            b'x' | b'X' => (2, 16),
            _ => (1, 10),
        };
        let mut value: u32 = 0;
        let mut digits = 0;
        for &byte in bytes.iter().skip(first_digit) {
            let Some(digit) = char::from(byte).to_digit(radix) else {
                break;
            };
            // Past U+10FFFF every value is the same error; stopping there
            // keeps a long run of digits from overflowing.
            value = value
                .saturating_mul(radix)
                .saturating_add(digit)
                .min(0x11_0000);
            digits += 1;
        }
        if digits == 0 {
            return None;
        }
        let semicolon = usize::from(bytes.get(first_digit + digits) == Some(&b';'));
        self.pos += first_digit + digits + semicolon;
        Some(numeric_replacement(value))
    }

    /// `&amp;`, and the legacy names without their `;` (`&copy`), where the
    /// longest name wins. In an attribute value a legacy name followed by `=`
    /// or a letter or digit is left alone, so URLs like `?a=1&copy=2` survive.
    fn named_reference(&mut self, in_attribute: bool) -> Option<&'static str> {
        let rest = self.rest();
        let bytes = rest.as_bytes();
        let run_length = bytes
            .iter()
            .take(LONGEST_NAME + 1)
            .take_while(|byte| byte.is_ascii_alphanumeric())
            .count();
        let run = rest.get(..run_length)?;
        if bytes.get(run_length) == Some(&b';')
            && let Some(value) = lookup(run)
        {
            self.pos += run_length + 1;
            return Some(value);
        }
        for length in (2..=run_length).rev() {
            let name = run.get(..length)?;
            if LEGACY.binary_search(&name).is_err() {
                continue;
            }
            let follower = bytes.get(length).copied();
            if in_attribute
                && follower.is_some_and(|byte| byte == b'=' || byte.is_ascii_alphanumeric())
            {
                return None;
            }
            self.pos += length;
            return lookup(name);
        }
        None
    }
}

enum Decoded {
    Named(&'static str),
    Numeric(char),
}
