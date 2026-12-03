//! Mutations of a byte string: what bit rot, a bad encoder and a hostile
//! sender do to a mail.

use super::dict::{ATTRIBUTES, CSS, ENTITIES, TAGS};
use super::rng::Rng;

/// Inputs never grow past this, so one case stays cheap whatever the
/// generators and duplications do.
const MAX_BYTES: usize = 4 << 20;

/// `base` with `1..=max_ops` random mutations applied.
pub fn mutate(rng: &mut Rng, base: &str, max_ops: usize) -> String {
    let mut bytes = base.as_bytes().to_vec();
    for _ in 0..rng.between(1, max_ops) {
        match rng.below(8) {
            0 => flip_bits(rng, &mut bytes),
            1 => insert_byte(rng, &mut bytes),
            2 => delete_range(rng, &mut bytes),
            3 => duplicate_range(rng, &mut bytes),
            4 => swap_ranges(rng, &mut bytes),
            5 => truncate(rng, &mut bytes),
            _ => splice_token(rng, &mut bytes),
        }
        bytes.truncate(MAX_BYTES);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// `base` with `count` dictionary tokens spliced in at random places.
pub fn splice(rng: &mut Rng, base: &str, count: usize) -> String {
    let mut bytes = base.as_bytes().to_vec();
    for _ in 0..count {
        splice_token(rng, &mut bytes);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// `base` cut to its first `len` bytes (at most; a cut inside a character
/// leaves a replacement character, as a truncated download does).
pub fn truncated(base: &str, len: usize) -> String {
    String::from_utf8_lossy(base.as_bytes().get(..len).unwrap_or(base.as_bytes())).into_owned()
}

fn flip_bits(rng: &mut Rng, bytes: &mut [u8]) {
    for _ in 0..rng.between(1, 8) {
        let at = rng.below(bytes.len());
        if let Some(byte) = bytes.get_mut(at) {
            *byte ^= 1 << rng.below(8);
        }
    }
}

fn insert_byte(rng: &mut Rng, bytes: &mut Vec<u8>) {
    let at = rng.below(bytes.len() + 1);
    const PUNCTUATION: &[u8] = b"<>&\"'=/ \0\r\n;:{}()!-\\";
    let byte = if rng.one_in(2) {
        *rng.pick(PUNCTUATION)
    } else {
        rng.next() as u8
    };
    bytes.insert(at, byte);
}

fn delete_range(rng: &mut Rng, bytes: &mut Vec<u8>) {
    let start = rng.below(bytes.len());
    let end = (start + rng.between(1, 32)).min(bytes.len());
    bytes.drain(start..end);
}

/// Repeats a short range many times: the cheapest way to nest and widen.
fn duplicate_range(rng: &mut Rng, bytes: &mut Vec<u8>) {
    let start = rng.below(bytes.len());
    let end = (start + rng.between(1, 48)).min(bytes.len());
    let piece = bytes[start..end].to_vec();
    let times = *rng.pick(&[2, 3, 8, 50, 300, 1000]);
    let at = rng.below(bytes.len() + 1);
    bytes.splice(at..at, piece.repeat(times));
}

fn swap_ranges(rng: &mut Rng, bytes: &mut [u8]) {
    let len = bytes.len();
    let (a, b) = (rng.below(len), rng.below(len));
    let n = rng
        .between(1, 16)
        .min(len - a.max(b))
        .min(a.abs_diff(b).max(1));
    for i in 0..n {
        bytes.swap(a + i, b + i);
    }
}

fn truncate(rng: &mut Rng, bytes: &mut Vec<u8>) {
    let len = rng.below(bytes.len() + 1);
    bytes.truncate(len);
}

fn splice_token(rng: &mut Rng, bytes: &mut Vec<u8>) {
    let pool = *rng.pick(&[TAGS, TAGS, ATTRIBUTES, ENTITIES, CSS]);
    let token = rng.pick(pool);
    let at = rng.below(bytes.len() + 1);
    bytes.splice(at..at, token.bytes());
}
