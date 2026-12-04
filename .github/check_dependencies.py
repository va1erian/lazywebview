"""Fails when `lazywebview` depends on a crate that is not allowlisted.

The engine names no UI, graphics, font or image library (AGENTS.md), so its
dependency list is checked, not trusted.

    python -I .github/check_dependencies.py
"""

import subprocess
import sys

# Crates `lazywebview` may depend on, directly or transitively, each admitted
# in docs/DECISIONS.md. `cssparser` tokenises CSS (PLAN.md P0-1) and pulls in
# `dtoa`, `dtoa-short`, `itoa` and `smallvec`; `unicode-linebreak` (UAX #14,
# no dependencies of its own) sits behind `layout::inline::breaks`.
ALLOWED = frozenset({"cssparser", "dtoa", "dtoa-short", "itoa", "smallvec", "unicode-linebreak"})


def dependencies():
    listing = subprocess.run(
        ["cargo", "tree", "-p", "lazywebview", "-e", "normal,build", "--prefix", "none", "--format", "{p}"],
        capture_output=True, text=True, check=True,
    ).stdout
    # The first line is `lazywebview` itself.
    return sorted({line.split()[0] for line in listing.splitlines()[1:] if line.strip()})


def main():
    unexpected = [name for name in dependencies() if name not in ALLOWED]
    for name in unexpected:
        print(f"error: lazywebview depends on `{name}`, which is not on the allowlist", file=sys.stderr)
    if unexpected:
        print(
            "\nThe engine must never pull in a UI, graphics, font or image crate. If this dependency is\n"
            "justified, measure its cost with `python -I -X utf8 tools/lw.py size`, put the size delta in the\n"
            "PR description, and add the crate to ALLOWED in .github/check_dependencies.py.",
            file=sys.stderr,
        )
        return 1
    print("lazywebview has no dependencies outside the allowlist")
    return 0


if __name__ == "__main__":
    sys.exit(main())
