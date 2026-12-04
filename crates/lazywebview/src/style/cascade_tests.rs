//! The cascade end to end, on hand-built documents: origins and
//! specificity, the UA sheets, presentational hints, computed values.

use super::computed::{LengthAuto, LengthPercentage, LineHeight, VerticalAlign};
use super::test_dom::{TestDom, style_of};
use super::*;
use crate::geom::Color;

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color { r, g, b, a: 255 }
}

fn px(px: f32) -> LengthAuto {
    LengthAuto::Length(LengthPercentage::px(px))
}

#[test]
fn origins_specificity_and_order() {
    let mut dom = TestDom::new();
    dom.sheet(
        "p { color: #f00 } .a { color: #0f0 } #b { color: #00f } \
         p.a { font-size: 20px } .c { color: #111 !important } .c { color: #222 }",
    );
    let body = dom.body;
    let plain = dom.add(body, "p", &[]);
    let class = dom.add(body, "p", &[("class", "a")]);
    let id = dom.add(body, "p", &[("class", "a"), ("id", "b")]);
    let inline = dom.add(body, "p", &[("id", "b"), ("style", "color: #123456")]);
    let important = dom.add(body, "p", &[("class", "c"), ("style", "color: #333")]);
    let styles = dom.cascade(800.0);
    let color = |node| style_of(&styles, node).inherited.color;
    assert_eq!(color(plain), rgb(255, 0, 0));
    assert_eq!(color(class), rgb(0, 255, 0));
    assert_eq!(color(id), rgb(0, 0, 255));
    assert_eq!(color(inline), rgb(0x12, 0x34, 0x56));
    assert_eq!(color(important), rgb(0x11, 0x11, 0x11));
    assert_eq!(style_of(&styles, class).inherited.font_size, 20.0);
}

#[test]
fn ua_sheet_basics() {
    let mut dom = TestDom::new();
    let body = dom.body;
    let p = dom.add(body, "p", &[]);
    let h1 = dom.add(body, "h1", &[]);
    let ul = dom.add(body, "ul", &[]);
    let li = dom.add(ul, "li", &[]);
    let b = dom.add(li, "b", &[]);
    let code = dom.add(li, "code", &[]);
    let head_style = dom.add(dom.head, "title", &[]);
    let styles = dom.cascade(800.0);
    let style = |node| style_of(&styles, node);
    assert_eq!(style(body).margin.top, px(8.0));
    assert_eq!(style(body).display, Display::Block);
    assert_eq!(style(p).margin.top, px(16.0));
    assert_eq!(style(p).margin.left, px(0.0));
    assert_eq!(style(h1).inherited.font_size, 32.0);
    assert_eq!(style(h1).margin.bottom, px(32.0 * 0.67));
    assert_eq!(style(h1).inherited.font_weight, 700);
    assert_eq!(style(ul).padding.left, LengthPercentage::px(40.0));
    assert_eq!(style(li).display, Display::ListItem);
    assert_eq!(style(b).inherited.font_weight, 700);
    assert_eq!(style(code).inherited.font_size, 13.0);
    assert_eq!(style(head_style).display, Display::None);
    assert_eq!(style(dom.head).display, Display::None);
}

#[test]
fn tables_take_cell_padding_and_borders_from_their_attributes() {
    let mut dom = TestDom::new();
    let body = dom.body;
    let table = dom.add(
        body,
        "table",
        &[
            ("border", "2"),
            ("cellpadding", "4"),
            ("cellspacing", "0"),
            ("width", "100%"),
            ("bgcolor", "ffcc00"),
        ],
    );
    let tbody = dom.add(table, "tbody", &[]);
    let tr = dom.add(tbody, "tr", &[("valign", "top")]);
    let td = dom.add(
        tr,
        "td",
        &[("align", "center"), ("width", "0"), ("nowrap", "")],
    );
    let loose = dom.add(body, "td", &[]);
    let styles = dom.cascade(800.0);
    let style = |node| style_of(&styles, node);
    let table_style = style(table);
    assert_eq!(table_style.border_width.top, 2.0);
    assert_eq!(table_style.border_style.left, LineStyle::Outset);
    assert_eq!(table_style.inherited.border_spacing, [0.0, 0.0]);
    assert_eq!(
        table_style.width,
        LengthAuto::Length(LengthPercentage {
            px: 0.0,
            percent: 100.0
        })
    );
    assert_eq!(table_style.background_color, rgb(0xff, 0xcc, 0x00));
    let cell = style(td);
    assert_eq!(cell.padding.top, LengthPercentage::px(4.0));
    assert_eq!(cell.border_width.left, 1.0);
    assert_eq!(cell.border_style.top, LineStyle::Inset);
    assert_eq!(cell.vertical_align, VerticalAlign::Top);
    assert_eq!(cell.inherited.text_align, TextAlign::WebkitCenter);
    assert_eq!(cell.inherited.white_space, WhiteSpace::Nowrap);
    assert_eq!(cell.width, LengthAuto::Auto, "width=0 is ignored on cells");
    assert_eq!(style(loose).padding.top, LengthPercentage::px(1.0));
    assert_eq!(style(tbody).vertical_align, VerticalAlign::Middle);
}

#[test]
fn legacy_presentational_attributes() {
    let mut dom = TestDom::new();
    dom.body_attribute("text", "#336699");
    dom.body_attribute("link", "red");
    let body = dom.body;
    let font = dom.add(
        body,
        "font",
        &[
            ("size", "2"),
            ("color", "green"),
            ("face", "Arial, sans-serif"),
        ],
    );
    let big = dom.add(body, "font", &[("size", "+4")]);
    let center = dom.add(body, "center", &[]);
    let table = dom.add(center, "table", &[]);
    let img = dom.add(
        body,
        "img",
        &[
            ("align", "left"),
            ("hspace", "5"),
            ("border", "0"),
            ("width", "50"),
        ],
    );
    let link = dom.add(body, "a", &[("href", "x")]);
    let hidden = dom.add(body, "div", &[("hidden", "")]);
    let hr = dom.add(body, "hr", &[("noshade", ""), ("size", "1")]);
    let heading = dom.add(body, "h2", &[("align", "center")]);
    let middle = dom.add(body, "h3", &[("align", "MIDDLE")]);
    let block = dom.add(body, "div", &[("align", "center")]);
    let styles = dom.cascade(800.0);
    let style = |node| style_of(&styles, node);
    assert_eq!(style(body).inherited.color, rgb(0x33, 0x66, 0x99));
    assert_eq!(style(font).inherited.font_size, 13.0);
    assert_eq!(style(font).inherited.color, rgb(0, 128, 0));
    assert_eq!(
        styles.family(style(font).inherited.font_family),
        "Arial, sans-serif"
    );
    assert_eq!(style(big).inherited.font_size, 48.0);
    assert_eq!(style(center).inherited.text_align, TextAlign::WebkitCenter);
    assert_eq!(style(table).inherited.text_align, TextAlign::Start);
    let image = style(img);
    assert_eq!(image.float, Float::Left);
    assert_eq!(image.display, Display::Block, "floats are blockified");
    assert_eq!(image.margin.left, px(5.0));
    assert_eq!(image.border_width.top, 0.0);
    assert_eq!(image.width, px(50.0));
    assert_eq!(style(link).inherited.color, rgb(255, 0, 0));
    assert!(style(link).text_decoration_line.underline);
    assert_eq!(style(hidden).display, Display::None);
    assert_eq!(style(hr).border_width.bottom, 0.0);
    assert_eq!(style(hr).border_style.top, LineStyle::Solid);
    assert_eq!(style(hr).background_color, rgb(128, 128, 128));
    assert_eq!(style(heading).inherited.text_align, TextAlign::Center);
    assert_eq!(style(middle).inherited.text_align, TextAlign::Center);
    assert_eq!(style(block).inherited.text_align, TextAlign::WebkitCenter);
}

#[test]
fn quirks_mode_tables_reset_inherited_text() {
    let mut dom = TestDom::new().quirks();
    dom.body_attribute("text", "navy");
    dom.sheet("body { font-size: 20px; font-weight: bold; text-align: center }");
    let body = dom.body;
    let table = dom.add(body, "table", &[]);
    let tr = dom.add(table, "tr", &[]);
    let td = dom.add(tr, "td", &[("style", "color: green")]);
    let nested = dom.add(td, "table", &[]);
    let li = dom.add(body, "li", &[]);
    let styles = dom.cascade(800.0);
    let table = style_of(&styles, table);
    assert_eq!(table.inherited.font_size, 16.0);
    assert_eq!(table.inherited.font_weight, 400);
    assert_eq!(table.inherited.color, rgb(0, 0, 128));
    assert_eq!(table.inherited.text_align, TextAlign::Start);
    // Not the cell's colour: the body's.
    assert_eq!(style_of(&styles, nested).inherited.color, rgb(0, 0, 128));
    assert_eq!(
        style_of(&styles, li).inherited.list_style_position,
        ListStylePosition::Inside
    );
}

#[test]
fn a_dark_color_scheme_meta_makes_text_white() {
    let mut dom = TestDom::new();
    let head = dom.head;
    dom.add(
        head,
        "meta",
        &[("name", "color-scheme"), ("content", "dark")],
    );
    let p = dom.add(dom.body, "p", &[("contenteditable", "")]);
    let link = dom.add(p, "a", &[("href", "#")]);
    let styles = dom.cascade(800.0);
    assert_eq!(style_of(&styles, p).inherited.color, rgb(255, 255, 255));
    assert_eq!(
        style_of(&styles, link).inherited.color,
        rgb(0x9e, 0x9e, 0xff)
    );
    dom.body_attribute("link", "#00ff00");
    let link = style_of(&dom.cascade(800.0), link);
    assert_eq!(link.inherited.color, rgb(0, 255, 0), "<body link> wins");
    assert_eq!(
        style_of(&styles, p).inherited.white_space,
        WhiteSpace::PreWrap
    );
    let mut light = TestDom::new();
    let head = light.head;
    light.add(
        head,
        "meta",
        &[("name", "color-scheme"), ("content", "light dark")],
    );
    let body = light.body;
    assert_eq!(light.style(body).inherited.color, rgb(0, 0, 0));
}

#[test]
fn computed_values() {
    let mut dom = TestDom::new();
    dom.sheet(
        "html { font-size: 10px } \
         div { font-size: 20px; margin: 1em 2rem 10% auto; line-height: 150%; \
               border-style: solid none; border-width: 0.5px 4px 2.7px; color: #0a0b0c } \
         span { float: right; position: absolute; line-height: 1.5; vertical-align: -0.5em } \
         em { font-size: 0.1em; width: 50vw; letter-spacing: 1em }",
    );
    let body = dom.body;
    let div = dom.add(body, "div", &[]);
    let span = dom.add(div, "span", &[]);
    let em = dom.add(div, "em", &[]);
    let styles = dom.cascade(800.0);
    let style = |node| style_of(&styles, node);
    let block = style(div);
    assert_eq!(block.margin.top, px(20.0));
    assert_eq!(block.margin.right, px(20.0));
    assert_eq!(
        block.margin.bottom,
        LengthAuto::Length(LengthPercentage {
            px: 0.0,
            percent: 10.0
        })
    );
    assert_eq!(block.margin.left, LengthAuto::Auto);
    assert_eq!(block.inherited.line_height, LineHeight::Px(30.0));
    assert_eq!(block.border_width.top, 1.0, "under 1px rounds up to 1");
    assert_eq!(block.border_width.right, 0.0, "style none");
    assert_eq!(block.border_width.bottom, 2.0, "floored");
    assert_eq!(block.border_color.top, rgb(10, 11, 12), "currentcolor");
    let floated = style(span);
    assert_eq!(floated.float, Float::None, "absolute wins over float");
    assert_eq!(floated.display, Display::Block);
    assert_eq!(floated.inherited.line_height, LineHeight::Number(1.5));
    assert_eq!(floated.vertical_align, VerticalAlign::Px(-10.0));
    let small = style(em);
    // Relative to a size set in px, so the 6px minimum does not apply.
    assert_eq!(small.inherited.font_size, 2.0);
    assert_eq!(small.width, px(400.0));
    assert_eq!(small.inherited.letter_spacing, 2.0);
}

#[test]
fn inheritance_and_css_wide_keywords() {
    let mut dom = TestDom::new();
    dom.sheet(
        "div { color: blue; margin-left: 7px; border: 3px solid } \
         p { margin-left: inherit; color: initial; border-top-width: inherit; border-top-style: inherit } \
         i { color: unset; margin-left: unset }",
    );
    let body = dom.body;
    let div = dom.add(body, "div", &[]);
    let p = dom.add(div, "p", &[]);
    let i = dom.add(p, "i", &[]);
    let styles = dom.cascade(800.0);
    let style = |node| style_of(&styles, node);
    assert_eq!(style(p).margin.left, px(7.0));
    assert_eq!(style(p).inherited.color, rgb(0, 0, 0));
    assert_eq!(style(p).border_width.top, 3.0);
    assert_eq!(style(i).inherited.color, rgb(0, 0, 0));
    assert_eq!(style(i).margin.left, px(0.0));
}

#[test]
fn media_queries_at_both_widths() {
    let mut dom = TestDom::new();
    dom.sheet(
        "p { width: 600px } @media only screen and (max-width: 600px) { p { width: 100% } } \
         @media print { p { color: red } }",
    );
    let narrow = dom.add(dom.head, "style", &[("media", "(max-width: 480px)")]);
    dom.text(narrow, "p { font-size: 30px }");
    let p = dom.add(dom.body, "p", &[]);
    let wide = style_of(&dom.cascade(800.0), p);
    assert_eq!(wide.width, px(600.0));
    assert_eq!(wide.inherited.font_size, 16.0);
    let phone = style_of(&dom.cascade(480.0), p);
    assert_eq!(
        phone.width,
        LengthAuto::Length(LengthPercentage {
            px: 0.0,
            percent: 100.0
        })
    );
    assert_eq!(phone.inherited.font_size, 30.0);
    assert_eq!(phone.inherited.color, rgb(0, 0, 0));
}

#[test]
fn table_headers_and_list_items_align_with_their_parent() {
    let mut dom = TestDom::new();
    let body = dom.body;
    let table = dom.add(body, "table", &[]);
    let tr = dom.add(table, "tr", &[]);
    let centered = dom.add(tr, "th", &[]);
    let left_row = dom.add(table, "tr", &[("align", "left")]);
    let left = dom.add(left_row, "th", &[]);
    let ol = dom.add(body, "ol", &[("style", "text-align: right")]);
    let li = dom.add(ol, "li", &[]);
    let styles = dom.cascade(800.0);
    let align = |node| style_of(&styles, node).inherited.text_align;
    assert_eq!(align(centered), TextAlign::Center);
    assert_eq!(align(left), TextAlign::WebkitLeft);
    assert_eq!(align(li), TextAlign::Right);
    assert_eq!(style_of(&styles, tr).vertical_align, VerticalAlign::Middle);
}

#[test]
fn the_harness_fixed_font_wins_over_everything() {
    let mut dom = TestDom::new();
    let p = dom.add(
        dom.body,
        "p",
        &[("style", "font-family: Georgia !important")],
    );
    let harness = dom.add(dom.head, "style", &[("data-lw", "")]);
    dom.text(
        harness,
        "*,*::before,*::after{font-family:LwFixed!important}",
    );
    let styles = dom.cascade(800.0);
    let family = style_of(&styles, p).inherited.font_family;
    assert_eq!(
        styles.family(family),
        "Georgia",
        "inline !important beats the sheet"
    );
    let body = style_of(&styles, dom.body).inherited.font_family;
    assert_eq!(styles.family(body), "LwFixed");
}

#[test]
fn hostile_input_is_bounded() {
    let mut dom = TestDom::new();
    let huge = "p { color: red } ".repeat(20_000);
    dom.sheet(&huge);
    dom.sheet("@media (((( { p { color: blue } } }}}} { ;; \\");
    let long_style = format!("color: green; {}", "margin: 1px; ".repeat(5_000));
    let p = dom.add(dom.body, "p", &[("style", &long_style)]);
    let garbage = dom.add(
        dom.body,
        "div",
        &[
            ("style", "}{;:!important\u{0}"),
            ("class", "\u{0} \u{FFFF}"),
        ],
    );
    let mut parent = garbage;
    for _ in 0..2_000 {
        parent = dom.add(
            parent,
            "font",
            &[("size", "+1"), ("style", "font-size: 2em")],
        );
    }
    let styles = dom.cascade(800.0);
    assert_eq!(style_of(&styles, p).inherited.color, rgb(0, 128, 0));
    let deepest = style_of(&styles, parent).inherited.font_size;
    assert!(deepest.is_finite() && deepest <= crate::limits::MAX_FONT_SIZE);
}

#[test]
fn values_that_depend_on_other_properties() {
    let mut dom = TestDom::new();
    dom.sheet(
        "span { line-height: 40px; vertical-align: 50% } \
         i { padding-left: calc(0px - 4px); width: calc(10px - 20px); margin-left: calc(0px - 4px) } \
         b { font-family: Monospace } tt { font-family: 'monospace' } \
         .a { padding-top: 1px } .a.A { padding-top: 2px }",
    );
    let body = dom.body;
    let span = dom.add(body, "span", &[]);
    let lined = dom.add(body, "u", &[("style", "line-height: calc(10% - 20px)")]);
    let i = dom.add(body, "i", &[]);
    let b = dom.add(body, "b", &[]);
    let tt = dom.add(body, "tt", &[]);
    let classes = format!("a {}", "a ".repeat(20_000));
    let repeated = dom.add(body, "p", &[("class", &classes)]);
    let styles = dom.cascade(800.0);
    let style = |node| style_of(&styles, node);
    assert_eq!(style(span).vertical_align, VerticalAlign::Px(20.0));
    assert_eq!(style(lined).inherited.line_height, LineHeight::Px(0.0));
    assert_eq!(style(i).padding.left.px, 0.0);
    assert_eq!(style(i).width, px(0.0));
    assert_eq!(style(i).margin.left, px(-4.0), "margins may be negative");
    assert_eq!(style(b).inherited.font_size, 13.0, "the generic family");
    assert_eq!(
        style(tt).inherited.font_size,
        16.0,
        "a font named monospace"
    );
    assert_eq!(style(repeated).padding.top.px, 1.0);
}

#[test]
fn inline_gradients_are_not_confused() {
    let mut dom = TestDom::new();
    let body = dom.body;
    let colours = ["red, blue", "green, yellow", "red, blue"];
    let divs: Vec<NodeId> = colours
        .iter()
        .map(|c| {
            let css = format!("background: linear-gradient({c})");
            dom.add(body, "div", &[("style", &css)])
        })
        .collect();
    let styles = dom.cascade(800.0);
    let image = |node| {
        let id = style_of(&styles, node).background_image;
        id.and_then(|id| styles.backgrounds.get(id.0 as usize))
    };
    assert_ne!(image(divs[0]), image(divs[1]));
    assert_eq!(image(divs[0]), image(divs[2]));
}

#[test]
fn color_initial_is_the_schemes_text_colour() {
    let mut dom = TestDom::new();
    let head = dom.head;
    dom.add(
        head,
        "meta",
        &[("name", "color-scheme"), ("content", "dark")],
    );
    dom.sheet("p { color: red } span { color: initial }");
    let p = dom.add(dom.body, "p", &[]);
    let span = dom.add(p, "span", &[]);
    assert_eq!(dom.style(span).inherited.color, rgb(255, 255, 255));
}

#[test]
fn root_rem_and_inherited_currentcolor() {
    let mut dom = TestDom::new();
    dom.sheet(
        "html { font-size: 10px; padding-left: 2rem }          table { color: black; border: 1px solid } td { border-color: inherit; color: white }",
    );
    let table = dom.add(dom.body, "table", &[]);
    let cell = dom.add(table, "td", &[]);
    let styles = dom.cascade(800.0);
    let html = dom.document.document_element().unwrap_or(dom.body);
    assert_eq!(style_of(&styles, html).padding.left.px, 20.0);
    let cell = style_of(&styles, cell);
    assert_eq!(cell.border_color.top, rgb(255, 255, 255), "its own colour");
}
