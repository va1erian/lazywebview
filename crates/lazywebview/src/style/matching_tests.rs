//! Selector matching against hand-built documents.

use super::*;
use crate::css::parse_stylesheet;
use crate::style::test_dom::TestDom;

/// `body > div#main.a.B[data-x="Foo bar"][lang=en-US] > (p.first, span, p.last > a[href], i)`
struct Page {
    dom: TestDom,
    div: NodeId,
    first: NodeId,
    span: NodeId,
    last: NodeId,
    link: NodeId,
    empty: NodeId,
}

fn page() -> Page {
    let mut dom = TestDom::new();
    let body = dom.body;
    let div = dom.add(
        body,
        "div",
        &[
            ("id", "main"),
            ("class", " a  B "),
            ("data-x", "Foo bar"),
            ("lang", "en-US"),
        ],
    );
    let first = dom.add(div, "p", &[("class", "first")]);
    dom.text(first, "one");
    let span = dom.add(div, "span", &[]);
    dom.text(div, "loose text");
    let last = dom.add(div, "p", &[("class", "last")]);
    let link = dom.add(last, "a", &[("href", "#")]);
    let empty = dom.add(div, "i", &[]);
    Page {
        dom,
        div,
        first,
        span,
        last,
        link,
        empty,
    }
}

fn matches_in(document: &Document, quirks: bool, selector: &str, node: NodeId) -> bool {
    let sheet = parse_stylesheet(&format!("{selector} {{ color: red }}"));
    let matcher = Matcher::new(document, quirks);
    sheet
        .rules
        .first()
        .and_then(|rule| rule.selectors.first())
        .is_some_and(|selector| matcher.matches(selector, node))
}

impl Page {
    fn matches(&self, selector: &str, node: NodeId) -> bool {
        matches_in(&self.dom.document, false, selector, node)
    }
}

#[test]
fn simple_selectors() {
    let page = page();
    let div = page.div;
    for selector in ["div", "*", "#main", ".a", ".B", "div.a.B#main", "[data-x]"] {
        assert!(page.matches(selector, div), "{selector}");
    }
    for selector in ["p", "#Main", ".b", ".a.c", "[data-y]", "DIV.x"] {
        assert!(!page.matches(selector, div), "{selector}");
    }
}

#[test]
fn quirks_mode_ignores_case_in_classes_and_ids() {
    let page = page();
    let document = &page.dom.document;
    assert!(matches_in(document, true, ".b", page.div));
    assert!(matches_in(document, true, "#MAIN", page.div));
    assert!(!matches_in(document, false, "#MAIN", page.div));
}

#[test]
fn attribute_operators() {
    let page = page();
    let div = page.div;
    let yes = [
        "[data-x=\"Foo bar\"]",
        "[data-x~=bar]",
        "[data-x^=Foo]",
        "[data-x$=bar]",
        "[data-x*=\"o b\"]",
        "[data-x=\"foo BAR\" i]",
        "[lang|=en]",
        "[lang|=\"en-US\"]",
    ];
    for selector in yes {
        assert!(page.matches(selector, div), "{selector}");
    }
    let no = [
        "[data-x=foo]",
        "[data-x~=\"Foo bar\"]",
        "[data-x^=\"\"]",
        "[data-x$=Foo]",
        "[lang|=e]",
        "[data-x~=\"\"]",
    ];
    for selector in no {
        assert!(!page.matches(selector, div), "{selector}");
    }
}

#[test]
fn combinators() {
    let page = page();
    assert!(page.matches("body > div > p", page.first));
    assert!(page.matches("body p", page.first));
    assert!(page.matches("html a", page.link));
    assert!(page.matches("p + span", page.span));
    assert!(page.matches("p.first ~ p", page.last));
    assert!(
        page.matches("span + p", page.last),
        "text between elements is skipped"
    );
    assert!(page.matches("div > p ~ p > a", page.link));
    assert!(!page.matches("body > p", page.first));
    assert!(!page.matches("p.last + p", page.first));
    assert!(!page.matches("span ~ p.first", page.first));
    assert!(!page.matches("div a > p", page.last));
}

#[test]
fn structural_pseudo_classes() {
    let page = page();
    assert!(page.matches(":first-child", page.first));
    assert!(page.matches("p:first-of-type", page.first));
    assert!(page.matches("p:last-of-type", page.last));
    assert!(page.matches(":nth-child(2)", page.span));
    assert!(page.matches(":nth-child(odd)", page.last));
    assert!(page.matches(":nth-last-child(2)", page.last));
    assert!(page.matches("span:only-of-type", page.span));
    assert!(page.matches("p:nth-of-type(2)", page.last));
    assert!(page.matches("p:nth-last-of-type(2)", page.first));
    assert!(!page.matches("p:only-of-type", page.first));
    assert!(page.matches(":last-child", page.empty));
    assert!(page.matches("a:only-child", page.link));
    assert!(!page.matches(":first-child", page.span));
    assert!(!page.matches(":only-child", page.first));
    assert!(page.matches(":empty", page.empty));
    assert!(page.matches(":empty", page.span));
    assert!(!page.matches(":empty", page.first));
    let html = page.dom.document.document_element().unwrap_or(page.div);
    assert!(page.matches(":root", html));
    assert!(!page.matches(":root", page.div));
}

#[test]
fn links_negation_and_dynamic_states() {
    let page = page();
    assert!(page.matches("a:link", page.link));
    assert!(page.matches(":any-link", page.link));
    assert!(!page.matches("a:visited", page.link));
    assert!(!page.matches("a:hover", page.link));
    assert!(!page.matches("p::before", page.first));
    assert!(page.matches("p:not(.last)", page.first));
    assert!(!page.matches("p:not(.last, .first)", page.first));
    assert!(page.matches("p:not(div > span)", page.first));
    assert!(page.matches(":is(span, p.first)", page.first));
    assert!(page.matches("div :where(p) a", page.link));
    assert!(!page.matches("p:is(.nope)", page.first));
    assert!(page.matches("a:not(:hover)", page.link));
    for unsupported in [
        "div:not(:has(img))",
        "p:not(:lang(fr))",
        "p:not(::before)",
        "p:not(.x, :nth-child(1 of .y))",
        "div:not(:not(:has(a)))",
        "div:not(:where(:has(img)))",
    ] {
        assert!(!page.matches(unsupported, page.div), "{unsupported}");
        assert!(!page.matches(unsupported, page.first), "{unsupported}");
    }
    assert!(page.matches("p:is(:has(a), .first)", page.first));
}

#[test]
fn pathological_selectors_stay_cheap() {
    let mut dom = TestDom::new();
    let mut parent = dom.body;
    for _ in 0..400 {
        parent = dom.add(parent, "div", &[]);
    }
    let leaf = dom.add(parent, "span", &[]);
    for _ in 0..400 {
        dom.add(parent, "b", &[]);
    }
    let last = dom.add(parent, "b", &[("class", "x")]);
    let document = &dom.document;
    // Without the restart rules each of these walks the 400 ancestors (or
    // siblings) once per combinator, compounding to billions of steps.
    let descendants = format!("{}p span", "div ".repeat(30));
    assert!(!matches_in(document, false, &descendants, leaf));
    let children = format!("{}div > span", "div ".repeat(30));
    assert!(matches_in(document, false, &children, leaf));
    let siblings = format!("{}i ~ b.x", "b ~ ".repeat(30));
    assert!(!matches_in(document, false, &siblings, last));
    let nested = format!("span{}", ":not(:not(p))".repeat(10));
    assert!(!matches_in(document, false, &nested, leaf));
}

#[test]
fn of_type_positions_are_precomputed() {
    let mut dom = TestDom::new();
    let body = dom.body;
    let paragraphs: Vec<NodeId> = (0..50_000).map(|_| dom.add(body, "p", &[])).collect();
    let document = &dom.document;
    let sheet = parse_stylesheet("p:last-of-type, p:only-of-type { color: red }");
    let matcher = Matcher::new(document, false);
    let matched = paragraphs
        .iter()
        .filter(|&&p| {
            sheet.rules[0]
                .selectors
                .iter()
                .any(|selector| matcher.matches(selector, p))
        })
        .count();
    assert_eq!(matched, 1);
}
