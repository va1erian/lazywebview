"""Builds tools/fonts/LwFixed.ttf from the W3C Ahem test font.

Ahem draws most of its glyphs as a 1em square (ascent 0.8em, descent 0.2em)
but only covers a few hundred code points; anything else falls back to a
system font and the widths stop being predictable. LwFixed is Ahem with its
`cmap` replaced so that *every* code point maps to the glyph of "X". In the
fixed-metrics test mode both Chrome and lazywebview's test host then agree:
each visible code point advances exactly 1em.

    python -I tools/makefont.py path/to/Ahem.ttf

The result is not committed (`tools/fonts/` is ignored): Ahem comes from
web-platform-tests (`fonts/Ahem.ttf`); check its licence before
redistributing a font derived from it. Only `lw.py ref` needs the font.
"""

import struct
import sys
from pathlib import Path

OUT = Path(__file__).parent / "fonts" / "LwFixed.ttf"


def tables(data):
    count = struct.unpack(">H", data[4:6])[0]
    found = {}
    for i in range(count):
        tag, _, offset, length = struct.unpack(">4sIII", data[12 + 16 * i : 28 + 16 * i])
        found[tag] = data[offset : offset + length]
    return found


def glyph_for(cmap, code):
    """The glyph id `code` maps to, read from the font's format 4 subtable."""
    count = struct.unpack(">H", cmap[2:4])[0]
    for i in range(count):
        offset = struct.unpack(">I", cmap[8 + 8 * i : 12 + 8 * i])[0]
        sub = cmap[offset:]
        if struct.unpack(">H", sub[:2])[0] != 4:
            continue
        segs = struct.unpack(">H", sub[6:8])[0] // 2
        ends = struct.unpack(f">{segs}H", sub[14 : 14 + 2 * segs])
        base = 16 + 2 * segs
        starts = struct.unpack(f">{segs}H", sub[base : base + 2 * segs])
        deltas = struct.unpack(f">{segs}h", sub[base + 2 * segs : base + 4 * segs])
        ranges_at = base + 4 * segs
        ranges = struct.unpack(f">{segs}H", sub[ranges_at : ranges_at + 2 * segs])
        for s in range(segs):
            if starts[s] <= code <= ends[s]:
                if ranges[s] == 0:
                    return (code + deltas[s]) & 0xFFFF
                at = ranges_at + 2 * s + ranges[s] + 2 * (code - starts[s])
                return struct.unpack(">H", sub[at : at + 2])[0]
    raise SystemExit("no format 4 cmap subtable maps that code point")


def cmap_all_to(glyph):
    """A cmap sending every code point to `glyph`: a format 4 subtable for
    the BMP (what every shaper reads) and a format 13 one for the rest."""
    # Format 4 lengths are 16-bit, so the BMP is cut into 2048-code segments
    # that all index the same 2048-entry glyph id array, then the mandatory
    # 0xFFFF terminator.
    chunk = 2048
    starts = [0x20] + list(range(chunk, 0x10000, chunk))
    ends = [s // chunk * chunk + chunk - 1 for s in starts]
    ends[-1] = 0xFFFE
    segs = len(starts) + 1
    power = 1 << (segs.bit_length() - 1)
    body = struct.pack(">4H", segs * 2, power * 2, power.bit_length() - 1, (segs - power) * 2)
    body += struct.pack(f">{segs}H", *ends, 0xFFFF) + struct.pack(">H", 0)
    body += struct.pack(f">{segs}H", *starts, 0xFFFF)
    body += struct.pack(f">{segs}h", *([0] * (segs - 1)), 1)
    # idRangeOffset is counted from its own slot to the array after the slots.
    body += struct.pack(f">{segs}H", *[2 * (segs - i) for i in range(segs - 1)], 0)
    body += struct.pack(">H", glyph) * chunk
    fmt4 = struct.pack(">3H", 4, 6 + len(body), 0) + body
    fmt13 = struct.pack(">2H3I", 13, 0, 16 + 12, 0, 1) + struct.pack(">3I", 0x20, 0x10FFFF, glyph)
    header = struct.pack(">2H", 0, 2)
    header += struct.pack(">2HI", 3, 1, 20)
    header += struct.pack(">2HI", 3, 10, 20 + len(fmt4))
    return header + fmt4 + fmt13


def checksum(blob):
    blob += b"\0" * (-len(blob) % 4)
    return sum(struct.unpack(f">{len(blob) // 4}I", blob)) & 0xFFFFFFFF


def build(found):
    head = bytearray(found[b"head"])
    head[8:12] = b"\0\0\0\0"
    found[b"head"] = bytes(head)
    tags = sorted(found)
    count = len(tags)
    power = 1 << (count.bit_length() - 1)
    out = bytearray(struct.pack(">I4H", 0x00010000, count, power * 16, power.bit_length() - 1, (count - power) * 16))
    offset = 12 + 16 * count
    bodies = bytearray()
    head_at = 0
    for tag in tags:
        blob = found[tag]
        if tag == b"head":
            head_at = offset
        out += struct.pack(">4sIII", tag, checksum(blob), offset, len(blob))
        padded = blob + b"\0" * (-len(blob) % 4)
        bodies += padded
        offset += len(padded)
    out += bodies
    adjust = (0xB1B0AFBA - checksum(bytes(out))) & 0xFFFFFFFF
    out[head_at + 8 : head_at + 12] = struct.pack(">I", adjust)
    return bytes(out)


def main():
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    found = tables(Path(sys.argv[1]).read_bytes())
    glyph = glyph_for(found[b"cmap"], ord("X"))
    found[b"cmap"] = cmap_all_to(glyph)
    OUT.parent.mkdir(exist_ok=True)
    OUT.write_bytes(build(found))
    print(f"{OUT}: every code point -> glyph {glyph}")


if __name__ == "__main__":
    main()
