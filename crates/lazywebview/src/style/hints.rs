//! Presentational attributes (`bgcolor`, `width`, `align`, `<font>`…) as
//! the declarations Chrome maps them to: author-level hints with zero
//! specificity, which every author rule overrides. Each element's mapping
//! follows its Blink class (`HTMLTableCellElement` and so on).

use crate::css::value::{Keyword, SpecifiedLength, TextRange, Value};
use crate::css::{Declaration, ParseMode, PropertyId, parse_value};
use crate::dom::{Document, Element, LocalName, Names, Namespace, NodeId, known};

use super::Direction;
use super::legacy::{self, Dimension};
use super::table_hints;

use Keyword as K;
use PropertyId as P;

/// One hint and the text its value's ranges index.
#[derive(Debug, Clone)]
pub struct Hint<'d> {
    pub declaration: Declaration,
    pub source: &'d str,
}

/// The attribute names hints read that are not in [`known`], resolved once
/// per document (`None`: no element uses the name).
#[derive(Debug, Clone, Copy)]
pub struct HintNames {
    pub noshade: Option<LocalName>,
    pub marginwidth: Option<LocalName>,
    pub marginheight: Option<LocalName>,
    pub leftmargin: Option<LocalName>,
    pub topmargin: Option<LocalName>,
    pub bordercolor: Option<LocalName>,
    pub clear: Option<LocalName>,
    pub contenteditable: Option<LocalName>,
}

impl HintNames {
    pub fn new(names: &Names) -> Self {
        HintNames {
            noshade: names.lookup("noshade"),
            marginwidth: names.lookup("marginwidth"),
            marginheight: names.lookup("marginheight"),
            leftmargin: names.lookup("leftmargin"),
            topmargin: names.lookup("topmargin"),
            bordercolor: names.lookup("bordercolor"),
            clear: names.lookup("clear"),
            contenteditable: names.lookup("contenteditable"),
        }
    }
}

/// Appends `element`'s hints to `out`; `scratch` is a reused buffer.
pub fn collect<'d>(
    document: &'d Document,
    names: &HintNames,
    node: NodeId,
    element: &'d Element,
    out: &mut Vec<Hint<'d>>,
    scratch: &mut Vec<Declaration>,
) {
    if element.namespace != Namespace::Html {
        return;
    }
    let mut emit = Emitter { out, scratch };
    for attribute in &element.attributes {
        emit.attribute(names, element, attribute.name, &attribute.value);
    }
    if let Some(dir) = element.attribute(known::DIR) {
        direction(&mut emit, document, node, dir);
    }
    match element.name {
        known::TABLE => table_hints::table(&mut emit, names, element),
        known::CAPTION => table_hints::caption(&mut emit, element),
        known::TD | known::TH => table_hints::cell(&mut emit, document, names, node),
        _ => {}
    }
}

/// A valid `dir` value: `Some(None)` for `auto`.
fn dir_value(value: &str) -> Option<Option<Direction>> {
    if value.eq_ignore_ascii_case("ltr") {
        Some(Some(Direction::Ltr))
    } else if value.eq_ignore_ascii_case("rtl") {
        Some(Some(Direction::Rtl))
    } else if value.eq_ignore_ascii_case("auto") {
        Some(None)
    } else {
        None
    }
}

/// `dir`: `ltr` and `rtl` as written, `auto` from the element's text.
fn direction(emit: &mut Emitter<'_, '_>, document: &Document, node: NodeId, value: &str) {
    let direction = match dir_value(value) {
        Some(Some(direction)) => direction,
        Some(None) => auto_direction(document, node),
        None => return,
    };
    let keyword = match direction {
        Direction::Ltr => K::Ltr,
        Direction::Rtl => K::Rtl,
    };
    emit.set(P::Direction, Value::Keyword(keyword));
}

/// The direction of the first strong character in `root`'s text, skipping
/// the elements that set their own (HTML's "auto directionality"); `ltr`
/// when there is none. Those skipped include every nested `dir=auto`, so
/// each text node is read for one element at most.
fn auto_direction(document: &Document, root: NodeId) -> Direction {
    let mut next = document.first_child(root);
    while let Some(node) = next {
        if let Some(found) = document
            .text(node)
            .and_then(|text| text.chars().find_map(Direction::of_char))
        {
            return found;
        }
        let skip = document.element(node).is_some_and(|element| {
            matches!(
                element.name,
                known::BDI | known::SCRIPT | known::STYLE | known::TEXTAREA
            ) || element.attribute(known::DIR).and_then(dir_value).is_some()
        });
        next = if skip {
            None
        } else {
            document.first_child(node)
        };
        let mut at = node;
        while next.is_none() && at != root {
            next = document.next_sibling(at);
            at = document.parent(at).unwrap_or(root);
        }
    }
    Direction::Ltr
}

/// Builds hints.
pub struct Emitter<'a, 'd> {
    out: &'a mut Vec<Hint<'d>>,
    scratch: &'a mut Vec<Declaration>,
}

impl<'d> Emitter<'_, 'd> {
    pub fn set(&mut self, property: PropertyId, value: Value) {
        self.out.push(Hint {
            declaration: Declaration::new(property, value),
            source: "",
        });
    }

    pub fn px(&mut self, property: PropertyId, px: f32) {
        self.set(property, Value::Length(SpecifiedLength::px(px)));
    }

    /// A length attribute; `zero` says whether 0 counts.
    pub fn length(&mut self, properties: &[PropertyId], value: &str, percent: bool, zero: bool) {
        let length = match legacy::dimension(value) {
            Some(d) if d.is_zero() && !zero => return,
            Some(Dimension::Px(px)) => SpecifiedLength::px(px),
            Some(Dimension::Percent(p)) if percent => SpecifiedLength::percent(p),
            _ => return,
        };
        for &property in properties {
            self.set(property, Value::Length(length));
        }
    }

    pub fn color(&mut self, properties: &[PropertyId], value: &str) {
        if let Some(color) = legacy::color(value) {
            for &property in properties {
                self.set(property, Value::Color(color));
            }
        }
    }

    /// A value given in CSS syntax (`<font face>`, `valign="text-top"`).
    pub fn css(&mut self, property: &str, value: &'d str) {
        self.scratch.clear();
        if parse_value(property, value, ParseMode::STANDARDS, self.scratch) {
            for declaration in self.scratch.drain(..) {
                self.out.push(Hint {
                    declaration,
                    source: value,
                });
            }
        }
    }

    /// `background="url"`: the attribute is the URL itself.
    pub fn background(&mut self, value: &'d str) {
        let url = value.trim_matches(|c: char| c.is_ascii_whitespace());
        if let Some(range) = TextRange::within(value, url).filter(|_| !url.is_empty()) {
            self.out.push(Hint {
                declaration: Declaration::new(P::BackgroundImage, Value::Url(range)),
                source: value,
            });
        }
    }

    /// `align` on blocks and table parts.
    fn text_align(&mut self, value: &'d str) {
        let keyword = match value.to_ascii_lowercase().as_str() {
            "center" | "middle" => K::WebkitCenter,
            "absmiddle" => K::Center,
            "left" => K::WebkitLeft,
            "right" => K::WebkitRight,
            _ => return self.css("text-align", value),
        };
        self.set(P::TextAlign, Value::Keyword(keyword));
    }

    /// `valign` on table parts.
    fn valign(&mut self, value: &'d str) {
        let keyword = [K::Top, K::Middle, K::Bottom, K::Baseline]
            .into_iter()
            .find(|k| value.eq_ignore_ascii_case(k.name()));
        match keyword {
            Some(keyword) => self.set(P::VerticalAlign, Value::Keyword(keyword)),
            None => self.css("vertical-align", value),
        }
    }

    /// `align` on images and other replaced elements.
    fn image_align(&mut self, value: &str) {
        let (float, vertical) = match value.to_ascii_lowercase().as_str() {
            "absmiddle" | "abscenter" => (None, K::Middle),
            "absbottom" => (None, K::Bottom),
            "left" => (Some(K::Left), K::Top),
            "right" => (Some(K::Right), K::Top),
            "top" => (None, K::Top),
            // Chrome treats `center` as `middle` (fixture `css-img-align-values`).
            "middle" | "center" => (None, K::WebkitBaselineMiddle),
            "bottom" => (None, K::Baseline),
            "texttop" => (None, K::TextTop),
            _ => return,
        };
        if let Some(float) = float {
            self.set(P::Float, Value::Keyword(float));
        }
        self.set(P::VerticalAlign, Value::Keyword(vertical));
    }

    fn attribute(&mut self, names: &HintNames, element: &Element, name: LocalName, value: &'d str) {
        use known::*;
        let table_part = matches!(
            element.name,
            TR | TD | TH | THEAD | TBODY | TFOOT | COL | COLGROUP
        );
        let replaced = matches!(element.name, IMG | OBJECT | EMBED | IFRAME | VIDEO | CANVAS)
            || (element.name == INPUT
                && element
                    .attribute(TYPE)
                    .is_some_and(|t| t.eq_ignore_ascii_case("image")));
        match (element.name, name) {
            (_, HIDDEN) => self.set(P::Display, Value::Keyword(K::None)),
            (_, _) if Some(name) == names.contenteditable => {
                let editable = ["", "true", "plaintext-only"];
                if editable.iter().any(|e| value.eq_ignore_ascii_case(e)) {
                    self.set(P::WhiteSpace, Value::Keyword(K::PreWrap));
                    self.set(P::OverflowWrap, Value::Keyword(K::BreakWord));
                }
            }
            (BODY | TABLE, BGCOLOR) => self.color(&[P::BackgroundColor], value),
            (BODY | TABLE, BACKGROUND) => self.background(value),
            (BODY, TEXT) => self.color(&[P::Color], value),
            (BODY, _) if Some(name) == names.marginwidth || Some(name) == names.leftmargin => {
                self.length(&[P::MarginRight, P::MarginLeft], value, true, true);
            }
            (BODY, _) if Some(name) == names.marginheight || Some(name) == names.topmargin => {
                self.length(&[P::MarginBottom, P::MarginTop], value, true, true);
            }
            (TD | TH, WIDTH) => self.length(&[P::Width], value, true, false),
            (TD | TH, HEIGHT) => self.length(&[P::Height], value, true, false),
            (TD | TH, NOWRAP) => self.set(P::WhiteSpace, Value::Keyword(K::Nowrap)),
            (COL | COLGROUP, WIDTH) => self.length(&[P::Width], value, true, true),
            (_, BGCOLOR) if table_part => self.color(&[P::BackgroundColor], value),
            (_, BACKGROUND) if table_part => self.background(value),
            (_, VALIGN) if table_part => self.valign(value),
            (_, ALIGN) if table_part => self.text_align(value),
            (_, HEIGHT) if table_part && !value.is_empty() => {
                self.length(&[P::Height], value, true, true);
            }
            (DIV | P, ALIGN) => self.text_align(value),
            // Headings take the value as written, `center` rather than
            // `-webkit-center`; only `middle` is translated.
            (H1 | H2 | H3 | H4 | H5 | H6, ALIGN) if value.eq_ignore_ascii_case("middle") => {
                self.set(P::TextAlign, Value::Keyword(K::Center));
            }
            (H1 | H2 | H3 | H4 | H5 | H6, ALIGN) => self.css("text-align", value),
            (_, WIDTH) if replaced => self.length(&[P::Width], value, true, true),
            (_, HEIGHT) if replaced => self.length(&[P::Height], value, true, true),
            (_, ALIGN) if replaced => self.image_align(value),
            (IMG, VALIGN) => self.css("vertical-align", value),
            (IMG | OBJECT, BORDER) => {
                let width = legacy::non_negative_integer(value).unwrap_or(0);
                self.px(P::BorderTopWidth, width as f32);
                self.px(P::BorderRightWidth, width as f32);
                self.px(P::BorderBottomWidth, width as f32);
                self.px(P::BorderLeftWidth, width as f32);
                self.css("border-style", "solid");
            }
            (IMG | OBJECT | EMBED, VSPACE) => {
                self.length(&[P::MarginTop, P::MarginBottom], value, true, true);
            }
            (IMG | OBJECT | EMBED, HSPACE) => {
                self.length(&[P::MarginLeft, P::MarginRight], value, true, true);
            }
            (FONT, COLOR) => self.color(&[P::Color], value),
            (FONT, FACE) => self.css("font-family", value),
            (FONT, SIZE) => font_size(self, value),
            (UL | OL | LI, TYPE) => list_type(self, element.name, value),
            (BR, _) if Some(name) == names.clear && !value.is_empty() => {
                if value.eq_ignore_ascii_case("all") {
                    self.set(P::Clear, Value::Keyword(K::Both));
                } else {
                    self.css("clear", value);
                }
            }
            (HR, _) => hr_attribute(self, names, element, name, value),
            _ => {}
        }
    }
}

fn font_size(emit: &mut Emitter<'_, '_>, value: &str) {
    let keyword = match legacy::font_size(value) {
        Some(1) => K::XSmall,
        Some(2) => K::Small,
        Some(3) => K::Medium,
        Some(4) => K::Large,
        Some(5) => K::XLarge,
        Some(6) => K::XxLarge,
        Some(7) => K::WebkitXxxLarge,
        _ => return,
    };
    emit.set(P::FontSize, Value::Keyword(keyword));
}

/// `<ul type>` is ASCII case-insensitive; `<ol type>` tells `a` from `A`.
fn list_type(emit: &mut Emitter<'_, '_>, element: LocalName, value: &str) {
    let ordered = match value {
        "1" => Some(K::Decimal),
        "a" => Some(K::LowerAlpha),
        "A" => Some(K::UpperAlpha),
        "i" => Some(K::LowerRoman),
        "I" => Some(K::UpperRoman),
        _ => None,
    };
    let bullet = [K::Disc, K::Circle, K::Square, K::None]
        .into_iter()
        .find(|k| value.eq_ignore_ascii_case(k.name()));
    let keyword = match element {
        known::UL => bullet,
        known::OL => ordered,
        _ => ordered.or(bullet),
    };
    if let Some(keyword) = keyword {
        emit.set(P::ListStyleType, Value::Keyword(keyword));
    }
}

fn hr_attribute(
    emit: &mut Emitter<'_, '_>,
    names: &HintNames,
    element: &Element,
    name: LocalName,
    value: &str,
) {
    let auto = || Value::Keyword(K::Auto);
    let zero = || Value::Length(SpecifiedLength::px(0.0));
    match name {
        known::ALIGN => {
            let (left, right) = if value.eq_ignore_ascii_case("left") {
                (zero(), auto())
            } else if value.eq_ignore_ascii_case("right") {
                (auto(), zero())
            } else {
                (auto(), auto())
            };
            emit.set(P::MarginLeft, left);
            emit.set(P::MarginRight, right);
        }
        known::WIDTH if legacy::strict_integer(value) == Some(0) => emit.px(P::Width, 1.0),
        known::WIDTH => emit.length(&[P::Width], value, true, true),
        known::COLOR => {
            if legacy::color(value).is_some() {
                emit.css("border-style", "solid");
                emit.color(
                    &[
                        P::BorderTopColor,
                        P::BorderRightColor,
                        P::BorderBottomColor,
                        P::BorderLeftColor,
                        P::BackgroundColor,
                    ],
                    value,
                );
            }
        }
        known::SIZE => match legacy::strict_integer(value).unwrap_or(0) {
            size if size <= 1 => emit.px(P::BorderBottomWidth, 0.0),
            size => emit.px(P::Height, (size - 2) as f32),
        },
        _ if Some(name) == names.noshade && element.attribute(known::COLOR).is_none() => {
            emit.css("border-style", "solid");
            emit.css("border-color", "gray");
            emit.css("background-color", "gray");
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_dom::TestDom;
    use super::*;

    #[test]
    fn dir_sets_an_inherited_direction_that_css_overrides() {
        let mut dom = TestDom::new();
        dom.sheet(".ltr { direction: ltr } .bad { direction: auto }");
        let body = dom.body;
        let rtl = dom.add(body, "div", &[("dir", "RTL")]);
        let child = dom.add(rtl, "span", &[]);
        let styled = dom.add(rtl, "p", &[("class", "ltr"), ("dir", "rtl")]);
        let invalid = dom.add(rtl, "p", &[("dir", "up"), ("class", "bad")]);
        let auto_rtl = dom.add(body, "p", &[("dir", "auto")]);
        let skipped = dom.add(auto_rtl, "b", &[("dir", "ltr")]);
        dom.text(skipped, "aaaa");
        dom.text(auto_rtl, "12 \u{05D0}");
        let auto_empty = dom.add(rtl, "p", &[("dir", "auto")]);
        dom.text(auto_empty, "12 !");
        let auto_through = dom.add(body, "p", &[("dir", "auto")]);
        let invalid_inside = dom.add(auto_through, "b", &[("dir", "up")]);
        dom.text(invalid_inside, "\u{05D0}");
        let inline = dom.add(body, "p", &[("style", "direction: rtl")]);
        let direction = |node| dom.style(node).inherited.direction;
        assert_eq!(direction(body), Direction::Ltr);
        assert_eq!(direction(rtl), Direction::Rtl);
        assert_eq!(direction(child), Direction::Rtl);
        assert_eq!(direction(styled), Direction::Ltr);
        assert_eq!(direction(invalid), Direction::Rtl);
        assert_eq!(direction(auto_rtl), Direction::Rtl);
        assert_eq!(direction(skipped), Direction::Ltr);
        assert_eq!(direction(auto_empty), Direction::Ltr);
        assert_eq!(direction(auto_through), Direction::Rtl);
        assert_eq!(direction(inline), Direction::Rtl);
    }

    #[test]
    fn strong_characters() {
        assert_eq!(Direction::of_char('a'), Some(Direction::Ltr));
        assert_eq!(Direction::of_char('\u{05D0}'), Some(Direction::Rtl));
        assert_eq!(Direction::of_char('\u{0627}'), Some(Direction::Rtl));
        assert_eq!(Direction::of_char('\u{0661}'), None);
        assert_eq!(Direction::of_char('1'), None);
        assert_eq!(Direction::of_char(' '), None);
        assert_eq!(Direction::of_char('\u{FFFC}'), None);
        assert_eq!(Direction::of_char('\u{FEFF}'), None);
    }

    /// Nested `dir=auto` with no strong character anywhere: each walk
    /// stops at the next `dir`, so the cascade stays linear.
    #[test]
    fn deep_dir_auto_is_linear() {
        let mut dom = TestDom::new();
        let mut parent = dom.body;
        for _ in 0..2_000 {
            parent = dom.add(parent, "span", &[("dir", "auto")]);
            dom.text(parent, "12 ");
        }
        let started = std::time::Instant::now();
        assert_eq!(dom.style(parent).inherited.direction, Direction::Ltr);
        assert!(started.elapsed().as_secs() < 10, "{:?}", started.elapsed());
    }
}
