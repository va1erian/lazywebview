"""The lazywebview harness. Run `python -I -X utf8 tools/lw.py <command>`.

    extract                 private/eml/*.eml -> hermetic private/mail/mNN.html
    ref   [names] [--firefox]   reference DOM/geometry JSON + PNG from Chrome
    run   [names]           build `lwv` and dump every fixture with it
    diff  NAME [--width W] [--mode M]   where one fixture first goes wrong
    view  NAME [--y Y] [--h H]          reference | lazywebview | difference PNG
    score [names] [--check | --update]  the scoreboard, and its ratchet
    size                    the engine's bytes in a release binary vs. budget
    bench [names]           render time per fixture (best, median) vs. budget; slowest five;
                            writes target/lw-out/bench.json
    list  [names] [--mode M]   recorded scores per fixture, worst first

`names` are fixture names or prefixes (`m07`, `table-`); none means all.
A name may also be the path of a page kept outside the repository (a mail as
a host sanitised it): its references go in a `ref` folder beside it, and it
never enters the scoreboard.

Fixtures are scored at 800 and 480 px. `--widths 320,480,800` adds a narrow
reading pane; 320 is opt-in, so CI and the scoreboard's ratchet do not pay
for it, and a fixture that pins a narrow-pane bug reproduces it in a box of
that width at the default widths.
See AGENTS.md for how these fit together.
"""

import argparse
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import compare  # noqa: E402
import engine  # noqa: E402
import extract  # noqa: E402
import paths  # noqa: E402
import reference  # noqa: E402


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("command", choices=["extract", "ref", "run", "diff", "view", "score", "size", "bench", "list"])
    parser.add_argument("names", nargs="*")
    parser.add_argument("--width", type=int, default=paths.WIDTHS[0])
    parser.add_argument("--widths", type=lambda s: tuple(int(w) for w in s.split(",")), default=paths.WIDTHS)
    parser.add_argument("--mode", choices=paths.MODES, default="fixed")
    parser.add_argument("--modes", type=lambda s: tuple(s.split(",")), default=paths.DEFAULT_MODES)
    parser.add_argument("--firefox", action="store_true", help="ref: also take a Firefox screenshot")
    parser.add_argument("--check", action="store_true", help="score: fail if anything regressed")
    parser.add_argument("--update", action="store_true", help="score: record the new scores")
    parser.add_argument("--y", type=int, default=0)
    parser.add_argument("--h", type=int, default=1400)
    parser.add_argument("--limit", type=int, default=15, help="diff: mismatches listed per layer")
    args = parser.parse_args()

    if args.command == "extract":
        extract.extract()
    elif args.command == "ref":
        reference.capture_all(paths.fixtures(args.names), args.widths, args.modes, args.firefox)
    elif args.command == "run":
        engine.run_all(paths.fixtures(args.names), args.widths, args.modes)
    elif args.command == "diff":
        if len(args.names) != 1:
            raise SystemExit("diff takes exactly one fixture name")
        fixture = paths.fixtures(args.names)[0]
        engine.run_all([fixture], (args.width,), (args.mode,))
        compare.report(fixture, args.width, args.mode, args.limit)
    elif args.command == "view":
        if len(args.names) != 1:
            raise SystemExit("view takes exactly one fixture name")
        fixture = paths.fixtures(args.names)[0]
        print(compare.view(fixture, args.width, args.mode, args.y, args.h))
    elif args.command == "score":
        chosen = paths.fixtures(args.names)
        if args.update and any(ref_dir not in (paths.MICRO_REF, paths.MAIL_REF) for _, _, ref_dir in chosen):
            raise SystemExit("score --update records corpus fixtures only, not pages named by path")
        engine.run_all(chosen, args.widths, args.modes)
        sys.exit(compare.scoreboard(chosen, args.widths, args.modes, args.check, args.update))
    elif args.command == "size":
        sys.exit(engine.size())
    elif args.command == "list":
        compare.listing(paths.fixtures(args.names), args.widths, args.mode)
    elif args.command == "bench":
        sys.exit(engine.bench(paths.fixtures(args.names)))


if __name__ == "__main__":
    main()
