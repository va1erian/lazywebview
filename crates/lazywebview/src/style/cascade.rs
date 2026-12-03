//! The cascade for one document: which declarations win for each element,
//! in CSS Cascade 5 order, handed to [`compute`](super::compute).
//!
//! Lowest to highest: UA normal, presentational hints, author normal,
//! `style=` normal, author `!important`, `style=` `!important`, UA
//! `!important`; within an origin, specificity then source order. The
//! winning value of each property is a reference into a rule, a hint or the
//! element's parsed `style=`, so nothing is cloned per element.

use crate::css::{Declaration, MediaEnvironment, ParseMode, Stylesheet, parse_declarations_in};
use crate::dom::{Document, Edge, Element, NodeData, NodeId, QuirksMode, known};
use crate::geom::Color;
use crate::limits::MAX_STYLE_ATTRIBUTE_BYTES;

use super::compute::{Context, DocumentColors, Tables, compute};
use super::font::{Families, SizeContext};
use super::hints::{self, Hint, HintNames};
use super::index::{Entry, RuleIndex};
use super::matching::Matcher;
use super::sheets::{author_sheets, prefix};
use super::values::Backgrounds;
use super::winners::Winners;
use super::{ComputedStyle, Styles, legacy, ua};

/// Per-element buffers, reused from one element to the next.
#[derive(Default)]
struct Buffers<'a> {
    ua: Vec<Entry<'a>>,
    author: Vec<Entry<'a>>,
    hints: Vec<Hint<'a>>,
    inline: Vec<Declaration>,
    scratch: Vec<Declaration>,
    key: String,
}

/// Everything about the document that does not change per element.
struct Resolver<'a> {
    document: &'a Document,
    mode: ParseMode,
    matcher: Matcher<'a>,
    ua: RuleIndex<'a>,
    author: RuleIndex<'a>,
    hint_names: HintNames,
    colors: DocumentColors,
}

/// Computes the style of every element of `document`.
pub fn run(document: &Document, media: &MediaEnvironment) -> Styles {
    let quirks = document.quirks_mode == QuirksMode::Quirks;
    let mode = ParseMode {
        quirks,
        ..ParseMode::STANDARDS
    };
    let sheets = author_sheets(document, media, mode);
    let mut styles = Styles::new(document.len());
    let resolver = Resolver::new(document, media, mode, &sheets);
    let mut families = Families::new(&styles);
    let mut backgrounds = Backgrounds::default();
    let mut buffers = Buffers::default();
    let mut root_font_size = ComputedStyle::INITIAL.inherited.font_size;
    for edge in document.traverse(document.root()) {
        let Edge::Open(node) = edge else {
            continue;
        };
        let parent = document.parent(node).and_then(|p| styles.of(p));
        match document.node(node).map(|n| &n.data) {
            Some(NodeData::Element(element)) => {
                let is_root = document.parent(node) == Some(document.root());
                let inherited = parent.map_or(ComputedStyle::INITIAL, |p| *styles.get(p));
                let mut tables = Tables {
                    styles: &mut styles,
                    families: &mut families,
                    backgrounds: &mut backgrounds,
                };
                let context = Context {
                    parent: &inherited,
                    is_root,
                    is_table: element.is_html(known::TABLE),
                    colors: resolver.colors,
                    size: SizeContext {
                        quirks,
                        root_font_size,
                        viewport: [media.width, media.height],
                    },
                };
                let style = resolver.style(node, element, &context, &mut buffers, &mut tables);
                if is_root {
                    root_font_size = style.inherited.font_size;
                }
                let id = styles.push(style);
                styles.assign(node, id);
            }
            Some(NodeData::Text(_)) => {
                if let Some(parent) = parent {
                    styles.assign(node, parent);
                }
            }
            _ => {}
        }
    }
    styles
}

impl<'a> Resolver<'a> {
    fn new(
        document: &'a Document,
        media: &'a MediaEnvironment,
        mode: ParseMode,
        sheets: &'a [Stylesheet],
    ) -> Self {
        let ua_sheets = ua::sheets();
        let mut ua = RuleIndex::new(false);
        ua.add(&ua_sheets.standards, media);
        if mode.quirks {
            ua.add(&ua_sheets.quirks, media);
        }
        let mut author = RuleIndex::new(mode.quirks);
        for sheet in sheets {
            author.add(sheet, media);
        }
        Resolver {
            document,
            mode,
            matcher: Matcher::new(document, mode.quirks),
            ua,
            author,
            hint_names: HintNames::new(&document.names),
            colors: document_colors(document),
        }
    }

    fn style(
        &self,
        node: NodeId,
        element: &'a Element,
        context: &Context<'_>,
        buffers: &mut Buffers<'a>,
        tables: &mut Tables<'_>,
    ) -> ComputedStyle {
        self.matching(&self.ua, node, element, &mut buffers.ua, &mut buffers.key);
        self.matching(
            &self.author,
            node,
            element,
            &mut buffers.author,
            &mut buffers.key,
        );
        buffers.hints.clear();
        hints::collect(
            self.document,
            &self.hint_names,
            node,
            element,
            &mut buffers.hints,
            &mut buffers.scratch,
        );
        buffers.inline.clear();
        let inline = element
            .attribute(known::STYLE)
            .map_or("", |css| prefix(css, MAX_STYLE_ATTRIBUTE_BYTES));
        if !inline.is_empty() {
            parse_declarations_in(inline, self.mode, &mut buffers.inline);
        }
        let mut winners = Winners::new();
        let rules = &mut Winners::rules;
        rules(&mut winners, &buffers.ua, false);
        for hint in &buffers.hints {
            winners.set(
                hint.declaration.property,
                &hint.declaration.value,
                hint.source,
            );
        }
        rules(&mut winners, &buffers.author, false);
        winners.declarations(&buffers.inline, inline, false);
        rules(&mut winners, &buffers.author, true);
        winners.declarations(&buffers.inline, inline, true);
        rules(&mut winners, &buffers.ua, true);
        compute(&winners, context, tables)
    }

    /// Fills `matched` with the entries of `index` that match, in cascade
    /// order.
    fn matching(
        &self,
        index: &RuleIndex<'a>,
        node: NodeId,
        element: &Element,
        matched: &mut Vec<Entry<'a>>,
        key: &mut String,
    ) {
        matched.clear();
        index.candidates(element, &self.document.names, key, &mut |entry| {
            if self.matcher.matches(entry.selector, node) {
                matched.push(*entry);
            }
        });
        matched.sort_unstable_by_key(|entry| (entry.specificity, entry.order));
    }
}

/// `<body text>` and `<body link>`, or Chrome's defaults.
fn document_colors(document: &Document) -> DocumentColors {
    let body = document
        .html_child(known::BODY)
        .and_then(|body| document.element(body));
    let attribute = |name| body.and_then(|b| b.attribute(name)).and_then(legacy::color);
    DocumentColors {
        text: attribute(known::TEXT).unwrap_or(Color {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        }),
        link: attribute(known::LINK).unwrap_or(Color {
            r: 0,
            g: 0,
            b: 238,
            a: 255,
        }),
    }
}
