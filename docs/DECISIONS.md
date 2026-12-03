# Decisions

## P0-1 dependency size spikes (2026-12-03)

**Two of the three results contradict PLAN.md's default expectation of
"hand-written for all three".** Under PLAN.md's own rule (admit a dependency
only if its measured cost is under 150 KiB and it removes more risk than it
adds), `cssparser` (23.5 KiB) and `unicode-linebreak` (22.0 KiB) qualify;
only HTML parsing stays hand-written (`html5ever` costs 537 KiB or more).
See "Decision" below. PLAN.md is not edited here; whoever owns it should
reconcile it with this file.

### How the numbers were taken

- Toolchain: `1.100.1` (`rust-toolchain.toml`). Target
  `x86_64-pc-windows-msvc`. Profile: the workspace `[profile.release]`
  (opt-level `z`, LTO, codegen-units 1, panic abort, strip).
- Probe: a throwaway variant of `crates/size-probe`, one Cargo feature per
  candidate. Every variant reads stdin to a `String` and prints a number
  derived from the library's result, so LTO cannot remove the library
  (checked by running each binary on a sample page and seeing the output
  change with the library). Variants are mutually exclusive: each is
  measured alone against the same baseline.
- Baseline: the probe reading stdin and printing its byte length,
  **115,200 bytes**. "Bytes added" is the stripped `.exe` size minus that.
  PE sections are 512-byte aligned, so deltas are multiples of 512.
- Versions: the newest published at measurement time (`cargo add`, resolved
  against the workspace `rust-version`).
- Crate count: distinct crate versions in `cargo tree -e normal`, excluding
  `size-probe`. Proc-macro crates are included in the count although they do
  not link into the binary; six of the `cssparser` graph's 17 are
  proc-macro-related. `html5ever` additionally pulls seven build-dependency
  crates (30 in total with build edges).
- What each variant does with the library:
  - `html5ever`: `parse_document` on stdin, count element nodes. The
    `markup5ever_rcdom` variant uses `RcDom` unchanged. The arena variant is
    a hand-written `TreeSink` over a `Vec` of nodes (parent, children,
    attributes, text), with text-node merging and the `append_based_on_parent_node` hook.
    It is a lower bound for a production sink: it drops doctypes and
    comments and treats `<template>` contents as the element itself.
  - `cssparser`: the input parsed once as a declaration list
    (`RuleBodyParser` + `DeclarationParser`) and once as a rule list
    (`StyleSheetParser` + `QualifiedRuleParser`, declarations inside each
    block), counting tokens in values and preludes. No value parsing (colours,
    lengths) is included, which a real engine would add.
  - `selectors`: each stdin line parsed as a selector list with a minimal
    `SelectorImpl`, then matched against a single hand-made element with
    `matches_selector_list`. The element has no parent or siblings, so
    combinator and structural matching are linked but trivial. It also links
    `cssparser` for tokenising.
  - `unicode-linebreak`: `linebreaks(text).count()`.
    `icu_segmenter`: `LineSegmenter::new_auto` with default features (compiled
    data), `segment_str(text).count()`.
  - `unicode-bidi`: `BidiInfo::new(text, None)`, paragraph count plus RTL
    level count. `encoding_rs`: `WINDOWS_1252.decode`, count alphabetic
    characters.

### Results

Budget share is of the 2 MiB (2,097,152 byte) engine budget.

| Candidate | Version | Transitive crates | Bytes added | KiB | % of budget |
|---|---|---|---|---|---|
| `html5ever` + `markup5ever_rcdom` | 0.40.1 / 0.40.1+unofficial | 23 | 563,712 | 550.5 | 26.9% |
| `html5ever` + hand-written arena `TreeSink` | 0.40.1 | 19 | 549,888 | 537.0 | 26.2% |
| `cssparser` (declaration + rule parsing) | 0.38.0 | 17 | 24,064 | 23.5 | 1.1% |
| `selectors` (parse + match; includes `cssparser`) | 0.43.0 | 31 | 61,440 | 60.0 | 2.9% |
| `unicode-linebreak` | 0.1.5 | 1 | 22,528 | 22.0 | 1.1% |
| `icu_segmenter` (default features) | 2.4.0 | 30 | 371,200 | 362.5 | 17.7% |
| `unicode-bidi` | 0.3.18 | 1 | 43,520 | 42.5 | 2.1% |
| `encoding_rs` (windows-1252 decode) | 0.8.44 | 6 | 164,352 | 160.5 | 7.8% |

Hand-written reference: a 20-line scanner that counts start tags and hashes
their names added **0 bytes** (under the 512-byte alignment granularity). It
is a floor, not a tokenizer or tree builder; the real hand-written cost is
**unmeasured** and will be tracked by `tools/lw.py size` as the code lands.

### Decision

**HTML: hand-written tokenizer and tree builder.** `html5ever` costs 537 to
551 KiB depending on the sink, about 3.6 times the 150 KiB limit and over a
quarter of the whole engine budget before any layout exists; the sink choice
changes it by only 14 KiB, so the cost lies in the crate itself, not in the
tree representation. Its conformance is real risk
reduction, but the gate is a hard number and it fails. The hand-written
builder must therefore earn the correctness `html5ever` would have given:
quirks mode, implied `html`/`head`/`body`, table foster parenting and
mis-nested formatting elements, all driven by the corpus and the seeded fuzz
tests. `html5ever` is not linked into the engine but remains usable as an
oracle in a dev-only tool that compares trees; that costs the shipped binary
nothing.

**CSS: admit `cssparser` for tokenising and rule/declaration parsing.**
At 23.5 KiB (1.1% of budget) it is far under the limit. It removes real risk:
the CSS Syntax error-recovery rules (unterminated strings and blocks,
malformed declarations, nesting limits) are exactly where a hand-written
tokenizer diverges from Chrome on hostile mail CSS, and `cssparser` is the
reference implementation used by Servo and Firefox. It adds 17 crates in the
graph, six of them proc-macro build-time crates (`syn`, `quote`, `phf_macros`
and relatives) that lengthen clean builds but do not reach the binary. The
property-value parsers (lengths, colours, `font`, `background` shorthands),
selector matching and the cascade stay hand-written. This is conditional on
the number holding: if a real integration pushes `cssparser`'s delta above
150 KiB, revisit. `selectors` (60 KiB with `cssparser`) is not admitted here:
the selectors the corpus uses (PLAN.md, "What the corpus says") are a small
set, and the crate's `Element` trait and bloom-filter machinery are shaped
for a browser DOM; it is recorded for
information only.

**Line breaking: admit `unicode-linebreak`.** It is 22.0 KiB (1.1% of
budget), has no dependencies, and is a complete UAX #14 implementation with
the Unicode tables built in. A hand-written subset would save at most those
22 KiB and would take on a table-generation and conformance burden
(the Unicode `LineBreakTest.txt` suite) for an area where mistakes
show as visibly wrong wrapping in every non-Latin mail. The risk removed
clearly exceeds the cost. `icu_segmenter` (362.5 KiB) is far over the limit
and is not an option.

### Not decided here

- `unicode-bidi` (42.5 KiB, no dependencies): informational. Whether the
  engine needs bidi reordering, or leaves it to the host's text shaper, is a
  `Host` interface question for P0-3.
- `encoding_rs` (160.5 KiB, 6 crates): informational, and over 150 KiB. Whether
  the engine decodes charsets itself or takes UTF-8 from the host is a
  `Host` interface question, not decided here.
- `selectors`: measured only with a one-element tree and no combinators or
  structural pseudo-classes exercised, so its number is a lower bound.
- The hand-written costs of the HTML parser, CSS value parsers and line
  breaker are unmeasured; none of that code exists yet.
- Not measured: compile time, run-time speed, and memory of any candidate.
  Only stripped release binary size was taken, on one target (Windows MSVC);
  table-heavy crates may differ slightly on Linux.
