"""Regenerates crates/lwv/src/zero_width.rs: the code points Chrome gives no
advance in LwFixed (the fixed-mode font), so that `lwv --mode fixed` measures
them the same way.

    python -I -X utf8 tools/zero_width.py && cargo fmt --all

HarfBuzz zeroes the advance of non-spacing marks and default ignorables even
in a font that draws every code point as a 1em square. Which marks it zeroes
depends on the script (Indic marks join their base into a cluster), so the
set is measured rather than derived from a Unicode category: each candidate is
measured after an `x` and, for marks, after the nearest letter before it in
the code space (a base of its own script, usually). It is zero when either
measurement is. Needs Chrome and tools/fonts/LwFixed.ttf; takes about a
minute. The page measures with `white-space: pre`, so controls are left to
`zero_width.rs`'s hand-written part.
"""

import json
import re
import sys
import tempfile
import unicodedata
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import reference  # noqa: E402
from paths import REPO  # noqa: E402

OUT = REPO / "crates" / "lwv" / "src" / "zero_width.rs"
# Unicode planes 0 to 2 and the tag block cover every script and the default ignorables.
SCAN = ((0x20, 0xD7FF), (0xE000, 0x2FFFF), (0xE0000, 0xE0FFF))

PROBE = """
document.fonts.load("100px LwFixed", "x").then(() => {
  const box = document.createElement("div");
  box.style.cssText = "font-size:100px;white-space:pre;position:absolute";
  document.body.appendChild(box);
  const width = (text) => { box.textContent = text; return box.getBoundingClientRect().width; };
  const letters = %s, zero = [], plain = width("x");
  for (const [first, last] of %s) {
    for (let c = first; c <= last; c++) {
      if (c >= 0x7F && c <= 0x9F) continue;
      const mark = String.fromCodePoint(c), base = letters[c];
      if (width("x" + mark) - plain < 0.5 || (base !== undefined &&
          width(String.fromCodePoint(base) + mark) - width(String.fromCodePoint(base)) < 0.5)) zero.push(c);
    }
  }
  const out = document.createElement("script");
  out.type = "application/json"; out.id = "lw-out"; out.textContent = JSON.stringify(zero);
  document.documentElement.appendChild(out);
});
"""


def nearest_letters():
    """Each mark's nearest preceding letter, as {mark: letter}."""
    found, letter = {}, None
    for c in range(0x20, 0x30000):
        category = unicodedata.category(chr(c))
        if category[0] == "L":
            letter = c
        elif category[0] == "M" and letter is not None and c - letter < 400:
            found[c] = letter
    return found


def measure():
    script = PROBE % (json.dumps(nearest_letters()), json.dumps(SCAN))
    html = f"<!doctype html><meta charset=utf-8><style>{reference.fixed_font_css()}</style><script>{script}</script>"
    with tempfile.TemporaryDirectory(prefix="lw-") as tmp:
        page = Path(tmp) / "zero.html"
        page.write_text(html, encoding="utf-8")
        dom = reference.chrome(["--dump-dom", "--window-size=1400,1000", page.as_uri()], Path(tmp) / "c", 600)
    found = re.search(r'id="lw-out"[^>]*>(.*?)</script>', dom, re.S)
    if not found:
        raise SystemExit("the probe left no output")
    return json.loads(found.group(1))


def ranges(points):
    merged = []
    for c in points:
        if merged and c == merged[-1][1] + 1:
            merged[-1][1] = c
        else:
            merged.append([c, c])
    return merged


def main():
    merged = ranges(measure())
    body = "".join(f"    (0x{a:X}, 0x{b:X}),\n" for a, b in merged)
    OUT.write_text(TEMPLATE % body, encoding="utf-8", newline="\n")
    print(f"{len(merged)} ranges -> {OUT}")


TEMPLATE = r"""//! Which code points advance 0 in the fixed-mode font.
//!
//! Chrome shapes LwFixed with HarfBuzz, which gives non-spacing marks and
//! default ignorables no advance even though every glyph is a 1em square.
//! `RANGES` is measured from Chrome, not derived from a Unicode category (marks
//! of Indic scripts join their base and keep an advance): regenerate it with
//! `python -I -X utf8 tools/zero_width.py && cargo fmt --all`.

/// Sorted, disjoint, inclusive ranges, generated.
const RANGES: &[(u32, u32)] = &[
%s];

/// Controls, which a measurer never sees in layout except in `pre` text where
/// they must not advance, plus the generated ranges.
pub fn is_zero_width(c: char) -> bool {
    let c = c as u32;
    if c < 0x20 || (0x7F..=0x9F).contains(&c) {
        return true;
    }
    let after = RANGES.partition_point(|&(_, last)| last < c);
    RANGES.get(after).is_some_and(|&(first, _)| first <= c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_and_ignorables_have_no_advance() {
        for c in [
            '\u{301}', '\u{308}', '\u{5b0}', '\u{64b}', '\u{ad}', '\u{200b}', '\u{200d}',
            '\u{fe0f}', '\u{feff}', '\u{e0100}', '\n',
        ] {
            assert!(is_zero_width(c), "U+{:04X}", c as u32);
        }
    }

    #[test]
    fn letters_spacing_marks_and_symbols_advance() {
        for c in [
            'a', ' ', '\u{a0}', '\u{e9}', '\u{4e2d}', '\u{903}', '\u{20dd}', '\u{1f600}', '\u{2028}',
        ] {
            assert!(!is_zero_width(c), "U+{:04X}", c as u32);
        }
    }

    #[test]
    fn ranges_are_sorted_and_disjoint() {
        assert!(RANGES.windows(2).all(|w| w[0].1 + 1 < w[1].0));
        assert!(RANGES.iter().all(|&(first, last)| first <= last));
    }
}
"""

if __name__ == "__main__":
    sys.exit(main())
