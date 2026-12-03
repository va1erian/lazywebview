# lazywebview

A small, script-less HTML/CSS engine for email. HTML goes in, a display list
comes out; the embedder measures text and draws. `win32ui-webview` hosts it in
a [win32ui](https://github.com/va1erian/win32ui) control.

- [PLAN.md](PLAN.md) — goals, architecture, scope, the work items.
- [AGENTS.md](AGENTS.md) — how to work here and how work is checked.
- [docs/DUMP.md](docs/DUMP.md) — the format the engine and Chrome are compared in.
- [docs/HOSTS.md](docs/HOSTS.md) — what win32ui and xui offer a host today.

Status: contract and test harness only; the engine is a stub that renders
nothing (every score in `scoreboard.json` is 0).

```bash
python -I -X utf8 tools/lw.py score     # needs Rust 1.100.1; Chrome only for `ref`
```
