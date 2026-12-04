//! Declarations and shorthand expansion, through `parse_declarations`.

use super::value::{DecorationLines, Keyword, LengthOrAuto, SpecifiedLength, TextRange};
use super::*;
use crate::geom::Color;

use Keyword as K;
use PropertyId as P;

fn parse(css: &str) -> Vec<Declaration> {
    let mut out = Vec::new();
    parse_declarations(css, &mut out);
    out
}

fn quirky(css: &str) -> Vec<Declaration> {
    let mut out = Vec::new();
    let mode = ParseMode {
        quirks: true,
        ..ParseMode::STANDARDS
    };
    parse_declarations_in(css, mode, &mut out);
    out
}

/// The value `css` gives `property`, if exactly one declaration sets it.
fn value_of(css: &str, property: PropertyId) -> Option<Value> {
    let declarations = parse(css);
    let mut matching = declarations.iter().filter(|d| d.property == property);
    let first = matching.next()?.value.clone();
    matching.next().is_none().then_some(first)
}

fn values(css: &str) -> Vec<Value> {
    parse(css).into_iter().map(|d| d.value).collect()
}

fn px(px: f32) -> Value {
    Value::Length(SpecifiedLength::px(px))
}

fn color(r: u8, g: u8, b: u8) -> Value {
    Value::Color(Color { r, g, b, a: 255 })
}

fn keyword(keyword: Keyword) -> Value {
    Value::Keyword(keyword)
}

#[test]
fn declarations_in_order_with_importance() {
    let out = parse("color: red; COLOR: Blue !IMPORTANT; margin-top:0");
    assert_eq!(out.len(), 3);
    assert!(out.iter().map(|d| d.important).eq([false, true, false]));
    assert_eq!(out.get(1).map(|d| d.value.clone()), Some(color(0, 0, 255)));
}

#[test]
fn invalid_declarations_are_dropped_and_parsing_recovers() {
    let out = parse(
        "color: red; mso-line-height-rule: exactly; *zoom: 1; _height: 1px; \
         width: 10px 20px; height: {;}; font-size: 12px; color: ; padding: -1px; \
         margin: calc(1px; display: block",
    );
    let properties: Vec<_> = out.iter().map(|d| d.property).collect();
    assert_eq!(properties, [P::Color, P::FontSize]);
    assert!(parse("").is_empty());
    assert!(parse(";;;").is_empty());
    assert!(parse("color: red !important !important").is_empty());
}

#[test]
fn css_wide_keywords_reach_every_longhand() {
    let out = values("margin: inherit; color: UNSET");
    assert_eq!(
        out,
        [
            keyword(K::Inherit),
            keyword(K::Inherit),
            keyword(K::Inherit),
            keyword(K::Inherit),
            keyword(K::Unset)
        ]
    );
    assert!(parse("margin: 1px inherit").is_empty());
}

#[test]
fn box_shorthands_follow_the_side_rules() {
    assert_eq!(values("margin: 1px"), [px(1.0), px(1.0), px(1.0), px(1.0)]);
    assert_eq!(
        values("margin: 1px 2px"),
        [px(1.0), px(2.0), px(1.0), px(2.0)]
    );
    assert_eq!(
        values("margin: 1px 2px 3px"),
        [px(1.0), px(2.0), px(3.0), px(2.0)]
    );
    assert_eq!(
        values("padding: 1px 2px 3px 4px"),
        [px(1.0), px(2.0), px(3.0), px(4.0)]
    );
    assert_eq!(
        values("margin: 0 auto"),
        [px(0.0), keyword(K::Auto), px(0.0), keyword(K::Auto)]
    );
    assert!(parse("margin: 1px 2px 3px 4px 5px").is_empty());
    assert!(parse("padding: auto").is_empty());
    let logical = parse("margin-inline: 3px 4px; padding-block-start: 2px");
    let properties: Vec<_> = logical.iter().map(|d| d.property).collect();
    assert_eq!(properties, [P::MarginLeft, P::MarginRight, P::PaddingTop]);
}

#[test]
fn border_shorthands() {
    assert_eq!(parse("border: 2px solid #000").len(), 12);
    assert_eq!(
        value_of("border-left: 6px dashed rgb(255,0,0)", P::BorderLeftStyle),
        Some(keyword(K::Dashed))
    );
    assert_eq!(
        value_of("border: solid", P::BorderTopWidth),
        Some(keyword(K::Medium))
    );
    assert_eq!(
        value_of("border: 1px", P::BorderTopColor),
        Some(keyword(K::Currentcolor))
    );
    assert_eq!(
        value_of("border: none", P::BorderTopStyle),
        Some(keyword(K::None))
    );
    assert_eq!(value_of("border: 0", P::BorderBottomWidth), Some(px(0.0)));
    assert_eq!(
        value_of("border-width: thin thick", P::BorderRightWidth),
        Some(keyword(K::Thick))
    );
    assert_eq!(
        value_of("border-color: #f00 #0f0 #00f", P::BorderLeftColor),
        Some(color(0, 255, 0))
    );
    assert!(parse("border: 1px solid red blue").is_empty());
    assert!(parse("border: 10%").is_empty());
}

#[test]
fn border_radius_with_a_slash() {
    let pair = |h, v| {
        Value::Pair([
            LengthOrAuto::Length(SpecifiedLength::px(h)),
            LengthOrAuto::Length(SpecifiedLength::px(v)),
        ])
    };
    assert_eq!(
        values("border-radius: 1px 2px / 3px"),
        [
            pair(1.0, 3.0),
            pair(2.0, 3.0),
            pair(1.0, 3.0),
            pair(2.0, 3.0)
        ]
    );
    assert_eq!(parse("-webkit-border-radius: 4px").len(), 4);
}

#[test]
fn font_shorthand() {
    let source = "font: italic bold 12px/20px Arial,sans-serif";
    let out: Vec<_> = parse(source)
        .into_iter()
        .map(|d| (d.property, d.value))
        .collect();
    assert_eq!(out.first(), Some(&(P::FontStyle, keyword(K::Italic))));
    assert_eq!(out.get(1), Some(&(P::FontWeight, keyword(K::Bold))));
    assert_eq!(out.get(2), Some(&(P::FontSize, px(12.0))));
    assert_eq!(out.get(3), Some(&(P::LineHeight, px(20.0))));
    let family = out.iter().find_map(|(_, value)| match value {
        Value::FontFamily(range) => Some(range.of(source)),
        _ => None,
    });
    assert_eq!(family, Some("Arial,sans-serif"));
    assert_eq!(
        value_of("font: 700 1.2em Georgia", P::FontWeight),
        Some(Value::Number(700.0))
    );
    assert_eq!(
        value_of("font: 12px Arial", P::LineHeight),
        Some(keyword(K::Normal))
    );
    assert_eq!(
        value_of("font: small-caps 10px x", P::FontStyle),
        Some(keyword(K::Normal))
    );
    assert!(parse("font: 12px").is_empty(), "the family is required");
    assert!(parse("font: bold Arial").is_empty(), "the size is required");
}

#[test]
fn background_shorthand() {
    let source = "background: #eee url('a.png') no-repeat right 10px top / 50% auto";
    let out = parse(source);
    let get = |p| {
        out.iter()
            .find(|d| d.property == p)
            .map(|d| d.value.clone())
    };
    assert_eq!(get(P::BackgroundColor), Some(color(0xee, 0xee, 0xee)));
    assert!(matches!(get(P::BackgroundImage), Some(Value::Url(r)) if r.of(source) == "a.png"));
    assert_eq!(get(P::BackgroundRepeat), Some(keyword(K::NoRepeat)));
    assert_eq!(
        get(P::BackgroundPositionX),
        Some(Value::Length(
            SpecifiedLength::percent(100.0).plus(SpecifiedLength::px(-10.0))
        ))
    );
    assert_eq!(
        get(P::BackgroundPositionY),
        Some(Value::Length(SpecifiedLength::percent(0.0)))
    );
    assert_eq!(
        get(P::BackgroundSize),
        Some(Value::Pair([
            LengthOrAuto::Length(SpecifiedLength::percent(50.0)),
            LengthOrAuto::Auto
        ]))
    );
    assert_eq!(
        value_of("background: #eee none", P::BackgroundImage),
        Some(keyword(K::None))
    );
    assert_eq!(
        value_of("background: url(a.png)", P::BackgroundColor),
        Some(keyword(K::Transparent))
    );
    assert_eq!(
        value_of("background: url(a), url(b) red", P::BackgroundColor),
        Some(color(255, 0, 0))
    );
    assert!(
        parse("background: red, url(b)").is_empty(),
        "colour only in the last layer"
    );
    assert!(parse("background: red blue").is_empty());
}

#[test]
fn the_topmost_drawn_layer_is_kept() {
    let url = |css: &str, property| match value_of(css, property) {
        Some(Value::Url(range)) => Some(range.of(css).to_owned()),
        _ => None,
    };
    let css = "background: none, url(b.png) no-repeat #fff";
    assert_eq!(url(css, P::BackgroundImage).as_deref(), Some("b.png"));
    assert_eq!(
        value_of(css, P::BackgroundRepeat),
        Some(keyword(K::NoRepeat))
    );
    let css = "background: url(a.png), url(b.png)";
    assert_eq!(url(css, P::BackgroundImage).as_deref(), Some("a.png"));
    let css = "background-image: radial-gradient(red, blue), url(c.png)";
    assert_eq!(url(css, P::BackgroundImage).as_deref(), Some("c.png"));
    assert_eq!(
        value_of("background-image: none, none", P::BackgroundImage),
        Some(keyword(K::None))
    );
}

#[test]
fn list_style_and_text_decoration() {
    assert_eq!(
        value_of("list-style: none", P::ListStyleType),
        Some(keyword(K::None))
    );
    assert_eq!(
        value_of("list-style: square inside", P::ListStylePosition),
        Some(keyword(K::Inside))
    );
    let underline = DecorationLines {
        underline: true,
        ..DecorationLines::default()
    };
    assert_eq!(
        value_of(
            "text-decoration: underline dotted red",
            P::TextDecorationLine
        ),
        Some(Value::Decoration(underline))
    );
    assert_eq!(
        value_of("text-decoration: none", P::TextDecorationLine),
        Some(Value::Decoration(DecorationLines::default()))
    );
    assert!(parse("text-decoration: underline underline").is_empty());
    assert_eq!(
        value_of("white-space-collapse: preserve", P::WhiteSpace),
        Some(keyword(K::PreWrap))
    );
}

#[test]
fn keyword_longhands_and_aliases() {
    assert_eq!(
        value_of("display: INLINE-block", P::Display),
        Some(keyword(K::InlineBlock))
    );
    assert!(parse("display: blok").is_empty());
    assert_eq!(
        value_of("-webkit-box-sizing: border-box", P::BoxSizing),
        Some(keyword(K::BorderBox))
    );
    assert_eq!(
        value_of("overflow: hidden", P::OverflowY),
        Some(keyword(K::Hidden))
    );
    assert_eq!(
        value_of("background-repeat: repeat no-repeat", P::BackgroundRepeat),
        Some(keyword(K::RepeatX))
    );
    assert_eq!(
        value_of("font-weight: 650", P::FontWeight),
        Some(Value::Number(650.0))
    );
    assert!(parse("font-weight: 1001").is_empty());
    assert_eq!(
        value_of("line-height: 1.5", P::LineHeight),
        Some(Value::Number(1.5))
    );
    assert!(parse("line-height: -1").is_empty());
    assert!(parse("text-align: -internal-center").is_empty(), "UA only");
    assert_eq!(
        value_of("vertical-align: -2px", P::VerticalAlign),
        Some(px(-2.0))
    );
}

#[test]
fn quirks_mode_value_quirks() {
    let first = |out: Vec<Declaration>| out.into_iter().next().map(|d| d.value);
    assert_eq!(first(parse("width: 100")), None);
    assert_eq!(first(quirky("width: 100")), Some(px(100.0)));
    assert_eq!(first(parse("color: ff0000")), None);
    assert_eq!(first(quirky("color: ff0000")), Some(color(255, 0, 0)));
    assert_eq!(
        first(quirky("background-color: 333333")),
        Some(color(0x33, 0x33, 0x33))
    );
    // `line-height` takes a bare number as itself, not as px.
    assert_eq!(first(quirky("line-height: 2")), Some(Value::Number(2.0)));
}

#[test]
fn text_values_are_ranges_of_the_attribute() {
    let css = "font-family: 'Segoe UI', Arial; background-image: url(x.png)";
    let out = parse(css);
    let ranges: Vec<&str> = out
        .iter()
        .filter_map(|d| match d.value {
            Value::FontFamily(range) | Value::Url(range) => Some(range.of(css)),
            _ => None,
        })
        .collect();
    assert_eq!(ranges, ["'Segoe UI', Arial", "x.png"]);
    let mut normalized = String::new();
    let mut input = cssparser::Parser::new(ranges.first().copied().unwrap_or(""));
    assert!(super::font_family::normalize(&mut input, &mut normalized).is_ok());
    assert_eq!(normalized, "Segoe UI, Arial");
    assert_eq!(TextRange::default().of(css), "");
}

#[test]
fn hostile_declaration_blocks_do_not_panic() {
    let garbage = [
        "\u{0}:\u{0}",
        "color: rgb(",
        "font: 12px/",
        "background: url(",
        "border-radius: / / /",
        "margin: calc(((((",
        "}}}}{{{{",
        "color: red; } p { color: blue",
        "\\",
        "font-family: \"unterminated",
        "width: 1e999px; height: -1e999px",
        "line-height: 99999999999999999999999999999999999999999",
        "background: linear-gradient(1e40deg, red 1e40%, blue)",
    ];
    for css in garbage {
        let _ = parse(css);
        let _ = quirky(css);
    }
    let huge = "color: red; ".repeat(10_000);
    assert_eq!(parse(&huge).len(), 10_000);
    let deep = format!("width: {}1px{}", "calc(".repeat(1000), ")".repeat(1000));
    assert!(parse(&deep).is_empty());
}

#[test]
fn insets_and_the_inset_shorthand() {
    assert_eq!(value_of("top: auto", P::Top), Some(keyword(K::Auto)));
    assert_eq!(value_of("left: -9999px", P::Left), Some(px(-9999.0)));
    assert_eq!(
        value_of("right: 10%", P::Right),
        Some(Value::Length(SpecifiedLength::percent(10.0)))
    );
    assert_eq!(value_of("bottom: red", P::Bottom), None);
    let sides = |css| {
        parse(css)
            .into_iter()
            .map(|d| (d.property, d.value))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        sides("inset: 1px 2px 3px"),
        vec![
            (P::Top, px(1.0)),
            (P::Right, px(2.0)),
            (P::Bottom, px(3.0)),
            (P::Left, px(2.0)),
        ]
    );
    assert_eq!(parse("inset: 0").len(), 4);
}

#[test]
fn z_index_takes_integers_and_auto() {
    assert_eq!(
        value_of("z-index: -3", P::ZIndex),
        Some(Value::Number(-3.0))
    );
    assert_eq!(value_of("z-index: auto", P::ZIndex), Some(keyword(K::Auto)));
    assert_eq!(value_of("z-index: 1.5", P::ZIndex), None);
}

#[test]
fn text_overflow_and_empty_cells_keywords() {
    assert_eq!(
        value_of("text-overflow: ellipsis", P::TextOverflow),
        Some(keyword(K::Ellipsis))
    );
    assert_eq!(value_of("text-overflow: '…'", P::TextOverflow), None);
    assert_eq!(
        value_of("empty-cells: hide", P::EmptyCells),
        Some(keyword(K::Hide))
    );
    assert!(P::EmptyCells.inherited());
    assert!(!P::TextOverflow.inherited());
    assert!(!P::Top.inherited());
}
