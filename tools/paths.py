"""Where the harness keeps things.

The mail corpus is private: it lives in `private/` of the *main* checkout,
which git ignores, and every worktree reads it from there. Micro-fixtures
and their references are committed under `corpus/micro/`.
"""

import re
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent


def main_checkout():
    """The main worktree's root (this one, unless it is a linked worktree)."""
    try:
        common = subprocess.run(
            ["git", "rev-parse", "--path-format=absolute", "--git-common-dir"],
            cwd=REPO, capture_output=True, text=True, check=True,
        ).stdout.strip()
        return Path(common).parent
    except (subprocess.CalledProcessError, FileNotFoundError):
        return REPO


PRIVATE = main_checkout() / "private"
EML = PRIVATE / "eml"
MAIL = PRIVATE / "mail"
MAIL_REF = PRIVATE / "ref"
MICRO = REPO / "corpus" / "micro"
MICRO_REF = MICRO / "ref"
OUT = REPO / "target" / "lw-out"
FONT = REPO / "tools" / "fonts" / "LwFixed.ttf"
SCOREBOARD = REPO / "scoreboard.json"

# Desktop, and below the 480 px breakpoint most mobile mail styles use.
WIDTHS = (800, 480)
MODES = ("fixed", "real")
# Real mode measures text with DirectWrite, so only Windows can run it; its
# scores are recorded there and no other platform may judge them.
DEFAULT_MODES = MODES if sys.platform == "win32" else ("fixed",)


def fixtures(names=()):
    """`(name, html path, reference dir)` for the named fixtures, or all. A
    name is a fixture's exact name, or else a prefix of several (`table-`);
    an exact name never also matches the longer names it begins
    (`inline-block` is not `inline-block-baseline`)."""
    found = [(p.stem, p, MICRO_REF) for p in sorted(MICRO.glob("*.html"))]
    found += [(p.stem, p, MAIL_REF) for p in sorted(MAIL.glob("*.html"))]
    if not names:
        return found
    chosen, unmatched = [], []
    for name in names:
        matches = [f for f in found if f[0] == name] or [f for f in found if f[0].startswith(name)]
        if not matches and name.lower().endswith((".html", ".htm")) and Path(name).is_file():
            matches = [outside_page(Path(name))]
        if not matches:
            unmatched.append(name)
        chosen += [m for m in matches if m not in chosen]
    if unmatched:
        raise SystemExit(f"no fixture matches {', '.join(unmatched)}")
    return chosen


def outside_page(path):
    """A page kept outside the repository (a mail as a host sanitised it, say),
    named by its path: its references go in a `ref` folder beside it, so
    nothing derived from it lands in the repository. Its name is prefixed so
    that its outputs and scores never pass for a fixture's."""
    path = path.resolve()
    return (f"page-{path.stem}", path, path.parent / "ref")


_MODES_MARKER = re.compile(r"<!--\s*lw-modes:\s*([a-z, ]+?)\s*-->")


def modes_of(path, modes):
    """`modes` narrowed to the ones the fixture asks for with a comment such
    as `<!-- lw-modes: real -->` in its first line: text no fixed-metrics
    font can stand in for (Arabic, which Chrome shapes) stays out of fixed
    mode's reference."""
    with open(path, encoding="utf-8-sig") as page:
        found = _MODES_MARKER.search(page.readline())
    wanted = found.group(1).replace(" ", "").split(",") if found else modes
    return tuple(m for m in modes if m in wanted)


def variant(name, width, mode):
    return f"{name}.{width}.{mode}"
