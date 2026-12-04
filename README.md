# lazywebview

A small, script-less HTML/CSS engine for email. HTML goes in, a display list
comes out; the embedder measures text and draws. `win32ui-webview` hosts it in
a [win32ui](https://github.com/va1erian/win32ui) control.

- [PLAN.md](PLAN.md) — goals, architecture, scope, the work items.
- [AGENTS.md](AGENTS.md) — how to work here and how work is checked.
- [docs/DUMP.md](docs/DUMP.md) — the format the engine and Chrome are compared in.
- [docs/HOSTS.md](docs/HOSTS.md) — what win32ui and xui offer a host today.

Status: the engine parses, cascades, lays out and paints HTML mail into a
display list, and `win32ui-webview` replays it in a win32ui control. It is
checked against headless Chrome on 101 micro-fixtures plus 14 private mails,
at 800 and 480 px. In fixed-metrics mode, where text is measured exactly, the
mean `layout` / `text` scores are 0.955 / 0.950 on the micro-fixtures and
0.952 / 0.917 on the mails; the engine adds 478,208 bytes to a release binary
(budget 2 MiB) and renders the slowest mail in about 5 ms. It is not finished:
[docs/KNOWN.md](docs/KNOWN.md) lists what still differs from Chrome and why,
and [PLAN.md](PLAN.md) the open work (P2, convergence on real mail).

Running the harness needs Python 3, Rust (pinned in `rust-toolchain.toml`) and,
for `ref` only, Chrome and `tools/fonts/LwFixed.ttf` (see AGENTS.md). Pillow and
numpy are optional and only used for pixel scores.

```bash
python -I -X utf8 tools/lw.py score --modes fixed    # score every fixture against the recorded references
python -I -X utf8 tools/lw.py diff table-percent-columns   # where one fixture first goes wrong
python -I -X utf8 tools/lw.py view m07 --y 800       # reference | ours | difference, as a PNG
python -I -X utf8 tools/lw.py size                   # engine bytes vs the budget
python -I -X utf8 tools/lw.py bench                  # render time per fixture
```

`--modes fixed` keeps the run headless. Without it, on Windows, `score` also
renders in real mode, which opens windows on an awake desktop.
