"""Where the harness keeps things.

The mail corpus is private: it lives in `private/` of the *main* checkout,
which git ignores, and every worktree reads it from there. Micro-fixtures
and their references are committed under `corpus/micro/`.
"""

import subprocess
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


def fixtures(names=()):
    """`(name, html path, reference dir)` for the named fixtures, or all."""
    found = [(p.stem, p, MICRO_REF) for p in sorted(MICRO.glob("*.html"))]
    found += [(p.stem, p, MAIL_REF) for p in sorted(MAIL.glob("*.html"))]
    if not names:
        return found
    chosen = [f for f in found if any(f[0] == n or f[0].startswith(n) for n in names)]
    if not chosen:
        raise SystemExit(f"no fixture matches {', '.join(names)}")
    return chosen


def variant(name, width, mode):
    return f"{name}.{width}.{mode}"
