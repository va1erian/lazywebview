"""Fails when a hand-written source file is over 500 lines (AGENTS.md).

The same rule, and the same empty allowlist, as LazyOS's
`tools/check_file_length.py`. Files whose first lines say `@generated` are
exempt.

    python -I tools/check_file_length.py
"""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LIMIT = 500
SUFFIXES = {".rs", ".py", ".js"}
SKIPPED = {"target", "private", ".git", ".claude", "__pycache__"}
HEADER_LINES = 5


def sources(root):
    for path in root.rglob("*"):
        if path.suffix in SUFFIXES and not SKIPPED.intersection(path.relative_to(root).parts):
            yield path


def problems(root=ROOT):
    for path in sources(root):
        lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
        if any("@generated" in line for line in lines[:HEADER_LINES]):
            continue
        if len(lines) > LIMIT:
            yield f"{path.relative_to(root).as_posix()}: {len(lines)} lines (limit {LIMIT}); split it by responsibility"


def main():
    found = list(problems())
    print("\n".join(found) if found else f"every source file is within {LIMIT} lines")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
