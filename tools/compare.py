"""Scores a lazywebview dump against Chrome's, one layer at a time.

    dom     the parsed tree: same node kinds, tags and text, in the same order
    style   the computed style subset of every element both trees agree on
    layout  the border box of every such element
    text    the line boxes of every text node
    pixel   the screenshot, when a backend has written one
    ink     the same, counting only pixels that are not page background in either picture

Each score is the fraction of the *reference's* nodes that match, so a
subtree the parser got wrong counts against every layer and scores only go
up when something real was fixed. A layer is only worth reading once the
one before it is close to 1.
"""

import json
from pathlib import Path

from paths import OUT, SCOREBOARD, variant

LAYERS = ("dom", "style", "layout", "text")
PICTURE_LAYERS = ("pixel", "ink")
# Fixed mode is exact arithmetic; real fonts differ by hinting and rounding.
BOX_TOLERANCE = {"fixed": 0.5, "real": 2.0}
STYLE_TOLERANCE = 0.05
PIXEL_THRESHOLD = 48
RATCHET_SLACK = 0.0005


def load(path):
    try:
        return json.loads(Path(path).read_text(encoding="utf-8"))
    except (FileNotFoundError, json.JSONDecodeError):
        return None


def is_text(node):
    return "text" in node


def count(node):
    return 1 + sum(count(k) for k in node.get("kids", ()))


def label(node, siblings):
    if is_text(node):
        return "#text"
    same = [s for s in siblings if not is_text(s) and s["tag"] == node["tag"]]
    name = node["tag"]
    if node.get("id"):
        name += "#" + node["id"]
    elif node.get("class"):
        name += "." + node["class"].split()[0]
    if len(same) > 1:
        name += f"[{next(i for i, s in enumerate(same) if s is node)}]"
    return name


def close(a, b, tolerance):
    return all(abs(x - y) <= tolerance for x, y in zip(a, b))


def style_differences(ref, out):
    wrong = []
    for key, want in ref.items():
        got = out.get(key)
        if isinstance(want, (int, float)) and isinstance(got, (int, float)):
            if abs(want - got) > STYLE_TOLERANCE:
                wrong.append((key, want, got))
        elif want != got:
            wrong.append((key, want, got))
    return wrong


class Result:
    def __init__(self, mode):
        self.tolerance = BOX_TOLERANCE[mode]
        self.total = dict.fromkeys(LAYERS, 0)
        self.good = dict.fromkeys(LAYERS, 0)
        self.misses = {layer: [] for layer in LAYERS}
        self.wrong_properties = {}

    def miss(self, layer, path, detail, origin=True):
        self.misses[layer].append((origin, path, detail))

    def walk(self, ref, out, path, parent_placed):
        """`ref` and `out` are elements with the same tag."""
        self.good["dom"] += 1
        self.total["style"] += 1
        wrong = style_differences(ref.get("style", {}), out.get("style", {}))
        if wrong:
            for key, _, _ in wrong:
                self.wrong_properties[key] = self.wrong_properties.get(key, 0) + 1
            self.miss("style", path, ", ".join(f"{k}: want {w}, got {g}" for k, w, g in wrong[:4]))
        else:
            self.good["style"] += 1

        want, got = ref.get("box"), out.get("box")
        placed = True
        if want is not None or got is not None:
            self.total["layout"] += 1
            placed = want is not None and got is not None and close(want, got, self.tolerance)
            if placed:
                self.good["layout"] += 1
            else:
                # A box whose parent is right is where a layout bug starts;
                # the ones below it mostly follow from it.
                self.miss("layout", path, f"want {want}, got {got}", origin=parent_placed)

        ref_kids, out_kids = ref.get("kids", []), out.get("kids", [])
        for index, kid in enumerate(ref_kids):
            kid_path = f"{path}>{label(kid, ref_kids)}"
            other = out_kids[index] if index < len(out_kids) else None
            if is_text(kid):
                self.text(kid, other, kid_path)
            elif other is None or is_text(other) or other["tag"] != kid["tag"]:
                got_label = "nothing" if other is None else label(other, out_kids)
                self.miss("dom", kid_path, f"got {got_label}")
                self.lost(kid)
            else:
                self.walk(kid, other, kid_path, placed)

    def text(self, ref, out, path):
        has_lines = bool(ref["lines"])
        self.total["text"] += has_lines
        if out is None or not is_text(out) or out["text"] != ref["text"]:
            got = "nothing" if out is None else (repr(out["text"][:40]) if is_text(out) else f"<{out['tag']}>")
            self.miss("dom", path, f"want {ref['text'][:40]!r}, got {got}")
            return
        self.good["dom"] += 1
        if not has_lines:
            return
        lines = out.get("lines", [])
        if len(lines) == len(ref["lines"]) and all(close(a, b, self.tolerance) for a, b in zip(ref["lines"], lines)):
            self.good["text"] += 1
        else:
            self.miss("text", path, f"{ref['text'].strip()[:30]!r}: want {len(ref['lines'])} line(s) "
                      f"{ref['lines'][:2]}, got {len(lines)} {lines[:2]}")

    def lost(self, ref):
        """A reference subtree with no counterpart fails every layer."""
        if is_text(ref):
            self.total["text"] += bool(ref["lines"])
            return
        self.total["style"] += 1
        self.total["layout"] += ref.get("box") is not None
        for kid in ref.get("kids", ()):
            self.lost(kid)

    def scores(self):
        return {layer: round(self.good[layer] / self.total[layer], 4) if self.total[layer] else 1.0
                for layer in LAYERS}


def compare(ref, out, mode):
    result = Result(mode)
    ref_root, out_root = ref["root"], (out or {}).get("root")
    result.total["dom"] = max(count(ref_root), count(out_root) if out_root else 0)
    if out_root and not is_text(out_root) and out_root.get("tag") == ref_root["tag"]:
        result.walk(ref_root, out_root, "html", True)
    else:
        result.miss("dom", "html", "no dump" if out is None else "no <html> root")
        result.lost(ref_root)
    return result


def picture_scores(ref_png, out_png):
    """`{"pixel": x, "ink": y}` for a render against Chrome's screenshot, or
    `{}` when there is no render (or no numpy and Pillow).

    `pixel` is the share of the reference's pixels within PIXEL_THRESHOLD per
    channel. White page area matches by itself, so it saturates long before
    the page is right. `ink` leaves that out: among the pixels that are not
    the page background in either picture, the share that match."""
    if not Path(out_png).exists() or not Path(ref_png).exists():
        return {}
    try:
        import numpy
        from PIL import Image
    except ImportError:
        return {}

    want = numpy.asarray(Image.open(ref_png).convert("RGB"), dtype=numpy.int16)
    got = numpy.asarray(Image.open(out_png).convert("RGB"), dtype=numpy.int16)
    return {"pixel": pixel_score(want, got), "ink": ink_score(want, got)}


def pixel_score(want, got):
    height, width = min(want.shape[0], got.shape[0]), min(want.shape[1], got.shape[1])
    same = (abs(want[:height, :width] - got[:height, :width]).max(axis=2) <= PIXEL_THRESHOLD).sum()
    return round(float(same) / (max(want.shape[0], got.shape[0]) * max(want.shape[1], got.shape[1])), 4)


def background(picture):
    """The page background: the commonest colour, judged on a sparse sample."""
    import numpy

    sample = picture[::5, ::5].reshape(-1, 3).astype(numpy.int32)
    packed = (sample[:, 0] << 16) | (sample[:, 1] << 8) | sample[:, 2]
    colours, counts = numpy.unique(packed, return_counts=True)
    best = int(colours[counts.argmax()])
    return numpy.array([best >> 16, (best >> 8) & 255, best & 255], dtype=numpy.int16)


def ink_score(want, got):
    """The share of the pixels that are ink in either picture (not the
    reference's background colour, beyond PIXEL_THRESHOLD) that match. Where
    one picture is shorter or narrower the missing part counts as background,
    so ink the other draws there is a miss."""
    import numpy

    height, width = max(want.shape[0], got.shape[0]), max(want.shape[1], got.shape[1])
    paper = background(want)
    canvases = []
    for picture in (want, got):
        canvas = numpy.empty((height, width, 3), dtype=numpy.int16)
        canvas[:] = paper
        canvas[: picture.shape[0], : picture.shape[1]] = picture
        canvases.append(canvas)
    inked = [abs(canvas - paper).max(axis=2) > PIXEL_THRESHOLD for canvas in canvases]
    either = inked[0] | inked[1]
    if not either.any():
        return 1.0
    same = (abs(canvases[0] - canvases[1]).max(axis=2) <= PIXEL_THRESHOLD) & either
    return round(float(same.sum()) / float(either.sum()), 4)


def score(fixture, width, mode):
    """`(scores, result)`, or `None` when the fixture has no reference."""
    name, _, ref_dir = fixture
    stem = variant(name, width, mode)
    ref = load(ref_dir / f"{stem}.json")
    if ref is None:
        return None
    result = compare(ref, load(OUT / f"{stem}.json"), mode)
    scores = result.scores()
    scores.update(picture_scores(ref_dir / f"{stem}.png", OUT / f"{stem}.png"))
    return scores, result


def report(fixture, width, mode, limit):
    """Prints where one fixture first goes wrong, layer by layer."""
    found = score(fixture, width, mode)
    stem = variant(fixture[0], width, mode)
    if found is None:
        raise SystemExit(f"{stem} has no reference; run `lw.py ref {fixture[0]}`")
    scores, result = found
    error = OUT / f"{stem}.error.txt"
    if error.exists() and error.read_text(encoding="utf-8"):
        print(f"lwv failed: {error.read_text(encoding='utf-8')}")
    print(stem, " ".join(f"{k}={v:.3f}" for k, v in scores.items()))
    for layer in LAYERS:
        misses = result.misses[layer]
        if not misses:
            continue
        origins = [m for m in misses if m[0]]
        print(f"\n{layer}: {len(misses)} wrong ({len(origins)} where the parent is right); first {limit}:")
        for _, path, detail in (origins or misses)[:limit]:
            print(f"  {path}\n      {detail}")
        if layer == "style":
            worst = sorted(result.wrong_properties.items(), key=lambda kv: -kv[1])[:8]
            print("  most often wrong: " + ", ".join(f"{k} ({n})" for k, n in worst))


def scoreboard(fixtures, widths, modes, check, update):
    """Prints every variant's scores. `check` fails on any score below the
    recorded one; `update` records the current ones."""
    recorded = load(SCOREBOARD) or {}
    current, regressions, skipped = {}, [], 0
    print(f"{'variant':24} " + " ".join(f"{layer:>7}" for layer in (*LAYERS, *PICTURE_LAYERS)))
    for fixture in fixtures:
        for width in widths:
            for mode in modes:
                found = score(fixture, width, mode)
                if found is None:
                    skipped += 1
                    continue
                stem = variant(fixture[0], width, mode)
                current[stem] = found[0]
                cells = [f"{found[0][layer]:7.3f}" if layer in found[0] else "      -" for layer in (*LAYERS, *PICTURE_LAYERS)]
                print(f"{stem:24} " + " ".join(cells))
                for layer, was in recorded.get(stem, {}).items():
                    # No picture (no desktop that draws, or no Pillow here)
                    # is not a worse picture.
                    if layer in PICTURE_LAYERS and layer not in found[0]:
                        continue
                    now = found[0].get(layer, 0.0)
                    if now < was - RATCHET_SLACK:
                        regressions.append(f"{stem} {layer}: {was:.4f} -> {now:.4f}")
    if current:
        means = [sum(s.get(layer, 0.0) for s in current.values()) / len(current) for layer in LAYERS]
        print(f"{'mean':24} " + " ".join(f"{m:7.3f}" for m in means))
    if skipped:
        print(f"{skipped} variant(s) skipped: no reference here (the mail corpus is private)")
    if update:
        # A ratchet: an entry only ever goes up. Lowering one on purpose (a
        # changed reference, a withdrawn feature) is an edit to the file.
        for stem, scores in current.items():
            before = recorded.get(stem, {})
            recorded[stem] = {k: max(v, before.get(k, 0.0)) for k, v in scores.items()}
        SCOREBOARD.write_text(json.dumps(recorded, indent=1, sort_keys=True) + "\n", encoding="utf-8")
        print(f"recorded {len(current)} variant(s) in {SCOREBOARD.name}")
    if check and regressions:
        print("\nREGRESSED:\n  " + "\n  ".join(regressions))
        return 1
    return 0


def listing(fixtures, widths, mode):
    """The recorded scores of each fixture in `mode`, its worst width per
    layer, the fixtures with the lowest score first: where to work next."""
    recorded = load(SCOREBOARD) or {}
    layers = (*LAYERS, *PICTURE_LAYERS)
    rows = []
    for name, _, ref_dir in fixtures:
        stems = [variant(name, width, mode) for width in widths]
        per_layer = {
            layer: min(recorded[s][layer] for s in stems if layer in recorded.get(s, {}))
            for layer in layers
            if any(layer in recorded.get(s, {}) for s in stems)
        }
        rows.append((min(per_layer.values(), default=-1.0), name, per_layer, (ref_dir / f"{stems[0]}.json").exists()))
    print(f"{'fixture':32} " + " ".join(f"{layer:>7}" for layer in layers) + "  worst layer")
    for worst, name, per_layer, has_reference in sorted(rows):
        if not per_layer:
            print(f"{name:32} " + ("not on the scoreboard (lw.py score --update)" if has_reference else "no reference (lw.py ref)"))
            continue
        cells = [f"{per_layer[layer]:7.3f}" if layer in per_layer else "      -" for layer in layers]
        print(f"{name:32} " + " ".join(cells) + f"  {min(per_layer, key=per_layer.get)}")


def view(fixture, width, mode, top, height):
    """Writes reference | lazywebview | difference for one band of the page
    and returns the PNG's path, small enough to look at."""
    from PIL import Image, ImageChops

    name, _, ref_dir = fixture
    stem = variant(name, width, mode)
    ref = Image.open(ref_dir / f"{stem}.png").convert("RGB")
    band = (0, top, ref.width, min(ref.height, top + height))
    panels = [ref.crop(band)]
    out_png = OUT / f"{stem}.png"
    if out_png.exists():
        out = Image.open(out_png).convert("RGB")
        padded = Image.new("RGB", ref.size, (255, 0, 255))
        padded.paste(out.crop((0, 0, min(out.width, ref.width), min(out.height, ref.height))))
        panels += [padded.crop(band), ImageChops.difference(panels[0], padded.crop(band))]
    sheet = Image.new("RGB", (sum(p.width for p in panels) + 8 * (len(panels) - 1), panels[0].height), (90, 90, 90))
    for index, panel in enumerate(panels):
        sheet.paste(panel, (index * (ref.width + 8), 0))
    OUT.mkdir(parents=True, exist_ok=True)
    path = OUT / f"{stem}.view.png"
    sheet.save(path)
    return path
