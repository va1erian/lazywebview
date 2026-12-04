//! The user-agent style sheets: Chrome's `html.css`, cut down to the
//! elements and properties the engine draws, and its `quirks.css`, which
//! applies in quirks mode only (not limited quirks).
//!
//! Chrome's quirky margins (`1__qem`) are `em` in a sheet of their own,
//! [`UaSheets::quirky_margins`], so the cascade can tell a margin that came
//! from one: in quirks mode layout drops it at the edges of the body and of
//! table cells. Form controls get the sizes and borders Chrome gives them
//! on Windows. The sheets are parsed once per process.

use std::sync::OnceLock;

use crate::css::{ParseMode, Stylesheet, parse_stylesheet_in};

const STANDARDS: &str = r#"
html, body, div, article, aside, footer, header, hgroup, main, nav, search, section,
address, figcaption, dt, details, summary, frameset, frame { display: block }
body { margin: 8px }
p { display: block; margin-inline: 0 }
marquee { display: inline-block }
blockquote, figure { display: block; margin-inline: 40px }
blockquote { margin-block-end: 1em }
figure { margin-block: 1em }
center { display: block; text-align: -webkit-center }
hr {
  display: block; overflow: hidden; margin-block: 0.5em; margin-inline: auto;
  border-style: inset; border-width: 1px; color: gray
}
audio:not([controls]) { display: none !important }
audio { width: 300px; height: 54px }
video { object-fit: contain }
video, canvas, img { overflow: clip }
iframe, embed, object { overflow: clip !important }
h1 { display: block; font-size: 2em; margin-block-end: 0.67em; margin-inline: 0; font-weight: bold }
h2 { display: block; font-size: 1.5em; margin-block-end: 0.83em; margin-inline: 0; font-weight: bold }
h3 { display: block; font-size: 1.17em; margin-block-end: 1em; margin-inline: 0; font-weight: bold }
h4 { display: block; margin-block-end: 1.33em; margin-inline: 0; font-weight: bold }
h5 { display: block; font-size: .83em; margin-block-end: 1.67em; margin-inline: 0; font-weight: bold }
h6 { display: block; font-size: .67em; margin-block-end: 2.33em; margin-inline: 0; font-weight: bold }
table {
  display: table; box-sizing: border-box; border-spacing: 2px; border-collapse: separate;
  text-indent: initial
}
thead { display: table-header-group; vertical-align: middle; border-color: inherit }
tbody { display: table-row-group; vertical-align: middle; border-color: inherit }
tfoot { display: table-footer-group; vertical-align: middle; border-color: inherit }
table > tr { vertical-align: middle }
col { display: table-column }
colgroup { display: table-column-group }
tr { display: table-row; vertical-align: inherit; border-color: inherit }
td, th { display: table-cell; vertical-align: inherit }
td:not(table td), th:not(table th) { padding: 1px }
th { font-weight: bold; text-align: -internal-center }
caption { display: table-caption; text-align: -webkit-center }
ul, menu, dir {
  display: block; list-style-type: disc; margin-block-end: 1em; padding-inline-start: 40px
}
ol { display: block; list-style-type: decimal; margin-block-end: 1em; padding-inline-start: 40px }
li { display: list-item; text-align: match-parent }
:is(dir, dl, menu, ol, ul) :is(dir, dl, menu, ol, ul) { margin-block: 0 }
:is(dir, menu, ol, ul) :is(dir, menu, ul) { list-style-type: circle }
:is(dir, menu, ol, ul) :is(dir, menu, ol, ul) :is(dir, menu, ul) { list-style-type: square }
dd { display: block; margin-inline-start: 40px }
dl { display: block; margin-block-end: 1em }
form { display: block; margin-top: 0 }
:-webkit-any(table, thead, tbody, tfoot, tr) > form { display: none !important }
fieldset {
  display: block; margin-inline: 2px; border: groove 2px ThreeDFace;
  padding-block: 0.35em 0.625em; padding-inline: 0.75em
}
legend { display: block; padding-inline: 2px }
input, textarea, select, button {
  margin: 0; font: -webkit-small-control; color: FieldText; letter-spacing: normal;
  word-spacing: normal; line-height: normal; text-transform: none; text-indent: 0;
  display: inline-block; text-align: start
}
textarea {
  white-space: pre-wrap; overflow-wrap: break-word; font-family: monospace;
  border: 1px solid #767676; background-color: Field; padding: 2px
}
input { padding: 1px 0; border: 2px inset #767676; background-color: Field }
input[type="search" i] { box-sizing: border-box }
input[type="hidden" i], input[type="image" i], input[type="file" i] {
  padding: initial; background-color: initial; border: initial
}
input[type="hidden" i] { display: none !important }
input[type="checkbox" i] { margin: 3px 3px 3px 4px; padding: initial; border: initial }
input[type="radio" i] { margin: 3px 3px 0 5px; padding: initial; border: initial }
input[type="button" i], input[type="submit" i], input[type="reset" i], button {
  padding: 1px 6px; border: 2px outset ButtonBorder; background-color: ButtonFace;
  color: ButtonText; text-align: center
}
select {
  box-sizing: border-box; white-space: pre; color: FieldText; background-color: Field;
  border: 1px solid #767676; border-radius: 0
}
optgroup { font-weight: bolder; display: block }
option { display: block; padding-inline: 2px; padding-block: 0 1px; white-space: nowrap }
area, base, basefont, datalist, head, link, meta, noembed, noframes, param, rp, script,
style, template, title { display: none }
u, ins { text-decoration: underline }
abbr[title], acronym[title] { text-decoration: dotted underline }
strong, b { font-weight: bolder }
i, cite, em, var, address, dfn { font-style: italic }
tt, code, kbd, samp { font-family: monospace }
pre, xmp, plaintext, listing {
  display: block; font-family: monospace; white-space: pre; margin-inline: 0
}
mark { background-color: Mark; color: MarkText }
big { font-size: larger }
small { font-size: smaller }
s, strike, del { text-decoration: line-through }
sub { vertical-align: sub; font-size: smaller }
sup { vertical-align: super; font-size: smaller }
nobr { white-space: nowrap }
a:-webkit-any-link { color: -webkit-link; text-decoration: underline }
rt { line-height: normal }
ruby > rt { font-size: 50%; text-align: start }
iframe { border: 2px inset }
dialog:not([open]) { display: none }
dialog {
  position: absolute; margin: auto; border: solid; padding: 1em;
  background-color: Canvas; color: CanvasText
}
slot { display: contents }
"#;

/// Chrome's `__qem` margins, added after [`STANDARDS`], so with the same
/// specificity they still win over its rules.
const QUIRKY_MARGINS: &str = r#"
p, pre, xmp, plaintext, listing { margin-block: 1em }
blockquote, ul, menu, dir, ol, dl, h3 { margin-block-start: 1em }
h1 { margin-block-start: 0.67em }
h2 { margin-block-start: 0.83em }
h4 { margin-block-start: 1.33em }
h5 { margin-block-start: 1.67em }
h6 { margin-block-start: 2.33em }
"#;

const QUIRKS: &str = r#"
img[align="left" i] { margin-right: 3px }
img[align="right" i] { margin-left: 3px }
table {
  white-space: normal; line-height: normal; font-weight: normal; font-size: medium;
  font-style: normal; color: -internal-quirk-inherit; text-align: start
}
input:not([type=image i]), textarea { box-sizing: border-box }
form { margin-block-end: 1em }
li { list-style-position: inside }
li dir, li menu, li ol, li ul { list-style-position: outside }
:is(dir, menu, ol, ul) :is(dir, menu, ol, ul, li) { list-style-position: unset }
"#;

/// The parsed sheets.
pub struct UaSheets {
    pub standards: Stylesheet,
    pub quirky_margins: Stylesheet,
    pub quirks: Stylesheet,
}

/// The UA sheets, parsed on first use.
pub fn sheets() -> &'static UaSheets {
    static SHEETS: OnceLock<UaSheets> = OnceLock::new();
    SHEETS.get_or_init(|| {
        let mode = ParseMode {
            user_agent: true,
            ..ParseMode::STANDARDS
        };
        UaSheets {
            standards: parse_stylesheet_in(STANDARDS, mode),
            quirky_margins: parse_stylesheet_in(QUIRKY_MARGINS, mode),
            quirks: parse_stylesheet_in(QUIRKS, mode),
        }
    })
}

/// Whether a declaration whose ranges index `source` is one of Chrome's
/// quirky margins.
pub fn is_quirky_margin(source: &str) -> bool {
    std::ptr::eq(source, &*sheets().quirky_margins.source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::test_dom::TestDom;

    #[test]
    fn quirky_margins_are_flagged_in_quirks_mode_only() {
        for quirks in [false, true] {
            let mut dom = TestDom::new();
            if quirks {
                dom = dom.quirks();
            }
            dom.sheet(".flat { margin-top: 0 }");
            let body = dom.body;
            let p = dom.add(body, "p", &[]);
            let flat = dom.add(body, "p", &[("class", "flat")]);
            let heading = dom.add(body, "h1", &[]);
            let figure = dom.add(body, "figure", &[]);
            let styles = dom.cascade(800.0);
            let flag = |node| crate::style::test_dom::style_of(&styles, node).margin_quirk;
            assert_eq!(flag(p), [quirks; 2]);
            assert_eq!(flag(flat), [false, quirks]);
            assert_eq!(flag(figure), [false; 2]);
            assert_eq!(flag(heading), [quirks, false], "only the top is quirky");
        }
    }

    /// Every rule, selector and declaration of the UA sheets parses: a typo
    /// would otherwise drop it silently.
    #[test]
    fn every_ua_rule_and_declaration_parses() {
        let mode = ParseMode {
            user_agent: true,
            ..ParseMode::STANDARDS
        };
        let sheets = sheets();
        let all = [
            (&sheets.standards, STANDARDS),
            (&sheets.quirky_margins, QUIRKY_MARGINS),
            (&sheets.quirks, QUIRKS),
        ];
        for (sheet, css) in all {
            let rules: Vec<(&str, &str)> = css
                .split('}')
                .filter_map(|rule| rule.split_once('{'))
                .collect();
            assert_eq!(sheet.rules.len(), rules.len());
            for ((selectors, block), parsed) in rules.iter().zip(&sheet.rules) {
                let written = selectors.matches(',').count() + 1;
                let nested = selectors.matches('(').count();
                assert!(
                    parsed.selectors.len() == written || nested > 0,
                    "{selectors}"
                );
                for declaration in block.split(';').map(str::trim).filter(|d| !d.is_empty()) {
                    let mut out = Vec::new();
                    crate::css::parse_declarations_in(declaration, mode, &mut out);
                    assert!(!out.is_empty(), "{declaration}");
                }
            }
        }
    }
}
