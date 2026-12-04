//! Style sheets, at-rules and selectors, through `parse_stylesheet`.

use crate::ColorScheme;
use crate::css::selector::{
    AttributeCase, AttributeMatch, AttributeSelector, Combinator, Component, Simple, Specificity,
};
use crate::css::{MediaEnvironment, PropertyId, parse_stylesheet};

/// The rules' selector counts and first declared property, in order.
fn shape(css: &str) -> Vec<(usize, Option<PropertyId>)> {
    parse_stylesheet(css)
        .rules
        .iter()
        .map(|rule| {
            (
                rule.selectors.len(),
                rule.declarations.first().map(|d| d.property),
            )
        })
        .collect()
}

fn selector(css: &str) -> Option<Vec<Component>> {
    let sheet = parse_stylesheet(&format!("{css} {{ color: red }}"));
    let rule = sheet.rules.into_iter().next()?;
    let selector = rule.selectors.into_iter().next()?;
    Some(selector.components)
}

fn specificity(css: &str) -> Option<Specificity> {
    let sheet = parse_stylesheet(&format!("{css} {{ color: red }}"));
    Some(sheet.rules.first()?.selectors.first()?.specificity)
}

fn attribute(css: &str) -> Option<AttributeSelector> {
    match selector(css)?.into_iter().next()? {
        Component::Simple(Simple::Attribute(attribute)) => Some(*attribute),
        _ => None,
    }
}

#[test]
fn rules_and_error_recovery() {
    let css = "p { color: red } \
               @import url(x.css); \
               @font-face { font-family: X; src: url(x.woff) } \
               div p { margin: 0 } \
               a:frobnicate, b { color: red } \
               { color: red } \
               .x, .y { color: red; } \
               @-ms-viewport { width: device-width } \
               @keyframes k { from { color: red } } \
               h1 { }";
    assert_eq!(
        shape(css),
        [
            (1, Some(PropertyId::Color)),
            (1, Some(PropertyId::MarginTop)),
            (2, Some(PropertyId::Color)),
        ]
    );
    assert!(shape("").is_empty());
    assert_eq!(shape("<!-- p { color: red } -->").len(), 1);
}

#[test]
fn unterminated_input_keeps_what_parsed() {
    assert_eq!(shape("p { color: red").len(), 1);
    assert_eq!(shape("p { color: red } q { color: \"oops").len(), 1);
    assert_eq!(
        shape("p { color: red } @media screen { q { color: blue }").len(),
        2
    );
}

#[test]
fn media_blocks_nest_and_evaluate() {
    let css = "@media screen and (max-width: 600px) { .a { color: red } \
               @media (min-width: 500px) { .b { color: red } } } \
               @media print { .c { color: red } } .d { color: red }";
    let sheet = parse_stylesheet(css);
    let applying = |width| -> Vec<usize> {
        let environment = MediaEnvironment {
            width,
            height: 800.0,
            color_scheme: ColorScheme::Light,
        };
        sheet
            .rules
            .iter()
            .enumerate()
            .filter(|(_, rule)| sheet.media_matches(rule.media, &environment))
            .map(|(index, _)| index)
            .collect()
    };
    assert_eq!(applying(800.0), [3]);
    assert_eq!(applying(550.0), [0, 1, 3]);
    assert_eq!(applying(480.0), [0, 3]);
}

#[test]
fn supports_and_layers_flatten() {
    let css = "@supports (display: block) { .a { color: red } } \
               @supports (display: grid-lanes) { .b { color: red } } \
               @layer base { .c { color: red } } @layer x, y;";
    assert_eq!(shape(css).len(), 2);
}

#[test]
fn simple_selectors() {
    assert_eq!(
        selector("DIV.a#B"),
        Some(vec![
            Component::Simple(Simple::Type("div".into())),
            Component::Simple(Simple::Class("a".into())),
            Component::Simple(Simple::Id("B".into())),
        ])
    );
    assert_eq!(selector("*"), Some(vec![]));
    assert!(selector("#1a").is_none());
    assert!(selector(".").is_none());
}

#[test]
fn combinators_are_stored_right_to_left() {
    let t = |name: &str| Component::Simple(Simple::Type(name.into()));
    let c = Component::Combinator;
    assert_eq!(
        selector("a > b c+d ~ e"),
        Some(vec![
            t("e"),
            c(Combinator::SubsequentSibling),
            t("d"),
            c(Combinator::NextSibling),
            t("c"),
            c(Combinator::Descendant),
            t("b"),
            c(Combinator::Child),
            t("a"),
        ])
    );
    assert!(selector("a >").is_none());
    assert!(selector("> a").is_none());
    assert!(selector("a > > b").is_none());
}

#[test]
fn attribute_selectors() {
    let operators = [
        ("[x]", AttributeMatch::Exists),
        ("[x=y]", AttributeMatch::Equals),
        ("[x~=y]", AttributeMatch::Word),
        ("[x|=y]", AttributeMatch::DashPrefix),
        ("[x^=y]", AttributeMatch::Prefix),
        ("[x$=\"y\"]", AttributeMatch::Suffix),
        ("[x*=y]", AttributeMatch::Substring),
    ];
    for (css, operator) in operators {
        assert_eq!(attribute(css).map(|a| a.operator), Some(operator), "{css}");
    }
    assert_eq!(
        attribute("[X-Apple-Data-Detectors]").map(|a| a.name),
        Some("x-apple-data-detectors".into())
    );
    assert_eq!(
        attribute("[x=y i]").map(|a| a.case),
        Some(AttributeCase::Insensitive)
    );
    assert_eq!(
        attribute("[type=a]").map(|a| a.case),
        Some(AttributeCase::Html)
    );
    assert_eq!(
        attribute("[type=a s]").map(|a| a.case),
        Some(AttributeCase::Sensitive)
    );
    assert!(attribute("[x=y z]").is_none());
    assert!(attribute("[=y]").is_none());
}

#[test]
fn pseudo_classes_and_elements() {
    assert_eq!(
        selector("a:hover"),
        Some(vec![
            Component::Simple(Simple::Type("a".into())),
            Component::Simple(Simple::Never)
        ])
    );
    assert!(selector("p::first-line").is_some());
    assert!(selector("p:before").is_some());
    assert!(selector("::-webkit-scrollbar").is_some());
    assert!(selector("p::before span").is_none());
    assert!(selector("li:nth-child(2n+1)").is_some());
    assert!(selector("li:nth-last-of-type(odd)").is_some());
    assert!(selector("li:nth-child(foo)").is_none());
    assert!(selector("a:not(.b, .c > d)").is_some());
    assert!(selector("a:not()").is_none());
    assert!(selector("a:is(.b, :frobnicate)").is_some(), ":is forgives");
    assert!(selector("a:not(:frobnicate)").is_none());
    assert!(selector("a:has(> b)").is_some());
}

#[test]
fn specificities() {
    let s = Specificity::new;
    assert_eq!(specificity("*"), Some(s(0, 0, 0)));
    assert_eq!(specificity("li"), Some(s(0, 0, 1)));
    assert_eq!(specificity("ul li.a"), Some(s(0, 1, 2)));
    assert_eq!(specificity("#x [y] :first-child"), Some(s(1, 2, 0)));
    assert_eq!(specificity("p::before"), Some(s(0, 0, 2)));
    assert_eq!(specificity("a:not(#x, .y)"), Some(s(1, 0, 1)));
    assert_eq!(specificity("a:where(#x)"), Some(s(0, 0, 1)));
    assert_eq!(specificity("a:is(.y, b)"), Some(s(0, 1, 1)));
}

#[test]
fn pathological_selectors_are_bounded() {
    let long = vec!["a"; 200].join(" ");
    assert!(selector(&long).is_none(), "over MAX_SELECTOR_COMPONENTS");
    let deep = format!("{}a{}", ":not(".repeat(500), ")".repeat(500));
    assert!(selector(&deep).is_none());
    let wide = format!("a:is({})", vec![".x"; 100].join(","));
    assert!(selector(&wide).is_none(), "nested components count too");
}

#[test]
fn huge_and_garbage_sheets() {
    let many = "p { color: red } ".repeat(crate::limits::MAX_RULES + 50);
    assert_eq!(shape(&many).len(), crate::limits::MAX_RULES);
    let garbage = "@media (((((( { p { { { ] ] ) ) } a { color: red } \u{0} \\ @ ; ; } {";
    let _ = shape(garbage);
    let nested = format!(
        "{}p {{ color: red }}{}",
        "@media all { ".repeat(200),
        "}".repeat(200)
    );
    assert!(shape(&nested).len() <= 1);
    let bytes: Vec<u8> = (0..20_000u32)
        .map(|i| i.wrapping_mul(2_654_435_761).to_le_bytes()[3])
        .collect();
    let _ = shape(&String::from_utf8_lossy(&bytes));
}
