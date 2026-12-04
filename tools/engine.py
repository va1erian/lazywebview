"""Building and running lazywebview for the harness: the `lwv` dumps, the
binary-size gate and the speed gate."""

import json
import os
import subprocess
import sys
import threading
from contextlib import nullcontext
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from paths import OUT, REPO, modes_of, variant

# The engine's share of a release binary (PLAN.md, "Budgets").
SIZE_BUDGET = 2 * 1024 * 1024
# One mail, parse to display list, in an optimised build.
RENDER_BUDGET_MS = 100.0
# A layout that goes exponential on nested tables must fail, not hang.
RENDER_TIMEOUT_S = 20
EXE = ".exe" if os.name == "nt" else ""


def target_dir():
    return Path(os.environ.get("CARGO_TARGET_DIR", REPO / "target"))


def cargo(*args):
    done = subprocess.run(["cargo", *args], cwd=REPO)
    if done.returncode:
        raise SystemExit(f"cargo {' '.join(args)} failed")


# The host draws into a window on the desktop, and windows that overlap
# capture each other's pixels: one real-mode render at a time.
DESKTOP = threading.Lock()


def run_all(fixtures, widths, modes):
    """Dumps every fixture variant into target/lw-out/, and in real mode the
    host's picture of it. A variant the engine cannot produce (or crashes on)
    simply has no dump and scores zero."""
    cargo("build", "-q", "--release", "-p", "lwv")
    lwv = target_dir() / "release" / f"lwv{EXE}"
    OUT.mkdir(parents=True, exist_ok=True)

    def one(job):
        name, path, width, mode = job
        stem = OUT / variant(name, width, mode)
        out, png = Path(f"{stem}.json"), Path(f"{stem}.png")
        out.unlink(missing_ok=True)
        png.unlink(missing_ok=True)
        # Real mode is also drawn by the host, which is what `pixel` scores.
        picture = ["--png", png] if mode == "real" else []
        try:
            with DESKTOP if mode == "real" else nullcontext():
                done = subprocess.run(
                    [lwv, "dump", path, "--width", str(width), "--mode", mode,
                     "--json", out, "--list", f"{stem}.list.txt", *picture],
                    capture_output=True, text=True, timeout=RENDER_TIMEOUT_S,
                )
            error = done.stderr.strip() if done.returncode else ""
        except subprocess.TimeoutExpired:
            error = f"timed out after {RENDER_TIMEOUT_S} s"
        Path(f"{stem}.error.txt").write_text(error, encoding="utf-8")

    jobs = [(n, p, w, m) for n, p, _ in fixtures for w in widths for m in modes_of(p, modes)]
    with ThreadPoolExecutor() as pool:
        list(pool.map(one, jobs))


def size():
    """Builds size-probe with and without the engine; the difference is what
    lazywebview adds to a binary built the way esMail builds."""
    sizes = {}
    for label, features in (("baseline", []), ("engine", ["--features", "engine"])):
        cargo("build", "-q", "--release", "-p", "size-probe", *features)
        sizes[label] = (target_dir() / "release" / f"size-probe{EXE}").stat().st_size
    engine = sizes["engine"] - sizes["baseline"]
    print(f"baseline   {sizes['baseline']:>9,} bytes")
    print(f"with engine{sizes['engine']:>9,} bytes")
    print(f"lazywebview{engine:>9,} bytes  ({engine / SIZE_BUDGET:.0%} of the {SIZE_BUDGET:,} budget)")
    return 0 if engine <= SIZE_BUDGET else 1


def bench(fixtures):
    """Times `render` per fixture at opt-level 3 and gates the best of its
    runs. Prints the best and the median of each, then the slowest five, and
    writes every row to target/lw-out/bench.json to compare runs."""
    cargo("build", "-q", "--profile", "bench-speed", "-p", "lwv")
    lwv = target_dir() / "bench-speed" / f"lwv{EXE}"
    rows = []
    slow = 0
    for name, path, _ in fixtures:
        try:
            done = subprocess.run([lwv, "bench", path], capture_output=True, text=True, timeout=RENDER_TIMEOUT_S * 5)
            row = json.loads(done.stdout.strip().splitlines()[-1])
            row["name"] = name
            over = row["render_ms"] > RENDER_BUDGET_MS
            rows.append(row)
            print(f"{name:24} best {row['render_ms']:8.2f} ms  median {row['median_ms']:8.2f} ms  "
                  f"{row['items']:6} items{'  OVER BUDGET' if over else ''}")
        except (subprocess.TimeoutExpired, IndexError, KeyError, json.JSONDecodeError):
            over = True
            rows.append({"name": name, "failed": True})
            print(f"{name:24} FAILED or timed out", file=sys.stderr)
        slow += over
    timed = sorted((r for r in rows if "render_ms" in r), key=lambda r: -r["render_ms"])
    if timed:
        print("slowest: " + ", ".join(f"{r['name']} {r['render_ms']:.2f} ms" for r in timed[:5]))
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "bench.json").write_text(
        json.dumps({"budget_ms": RENDER_BUDGET_MS, "rows": rows}, indent=1), encoding="utf-8")
    print(f"budget: {RENDER_BUDGET_MS:.0f} ms per page; {slow} over")
    return 1 if slow else 0
