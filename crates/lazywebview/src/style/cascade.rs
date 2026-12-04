//! The cascade for one document: which declarations win for each element,
//! in CSS Cascade 5 order, handed to [`compute`](super::compute).
//!
//! Lowest to highest: UA normal, presentational hints, author normal,
//! `style=` normal, author `!important`, `style=` `!important`, UA
//! `!important`; within an origin, specificity then source order. The
//! winning value of each property is a reference into a rule, a hint or the
//! element's parsed `style=`, so nothing is cloned per element.

use crate::ColorScheme;
use crate::css::{Declaration, MediaEnvironment, ParseMode, Stylesheet, parse_declarations_in};
use crate::dom::{Document, Edge, Element, NodeData, NodeId, QuirksMode, known};
use crate::geom::Color;
use crate::limits::MAX_STYLE_ATTRIBUTE_BYTES;

use super::compute::{Context, DocumentColors, Tables, compute};
use super::font::{Families, SizeContext};
use super::hints::{self, Hint, HintNames};
use super::index::{Entry, RuleIndex, Scratch};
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
    index: Scratch,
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
    let mut colors = resolver.colors;
    let mut initial = ComputedStyle::INITIAL;
    initial.inherited.color = colors.initial;
    let body = document.html_child(known::BODY);
    for edge in document.traverse(document.root()) {
        let Edge::Open(node) = edge else {
            continue;
        };
        let parent = document.parent(node).and_then(|p| styles.of(p));
        match document.node(node).map(|n| &n.data) {
            Some(NodeData::Element(element)) => {
                let is_root = document.parent(node) == Some(document.root());
                let inherited = parent.map_or(initial, |p| *styles.get(p));
                let mut tables = Tables {
                    styles: &mut styles,
                    families: &mut families,
                    backgrounds: &mut backgrounds,
                };
                let context = Context {
                    parent: &inherited,
                    is_root,
                    is_table: element.is_html(known::TABLE),
                    colors,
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
                // Quirks mode's tables reset `color` to the body's.
                if Some(node) == body {
                    colors.text = style.inherited.color;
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
        ua.add(&ua_sheets.quirky_margins, media);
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
            colors: document_colors(document, media),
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
        self.matching(&self.ua, node, element, &mut buffers.ua, &mut buffers.index);
        self.matching(
            &self.author,
            node,
            element,
            &mut buffers.author,
            &mut buffers.index,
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
        let mut winners = Winners::new(&buffers.ua);
        winners.rules(&buffers.ua, false);
        for hint in &buffers.hints {
            winners.set(
                hint.declaration.property,
                &hint.declaration.value,
                hint.source,
            );
        }
        winners.rules(&buffers.author, false);
        winners.declarations(&buffers.inline, inline, false);
        winners.rules(&buffers.author, true);
        winners.declarations(&buffers.inline, inline, true);
        winners.rules(&buffers.ua, true);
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
        scratch: &mut Scratch,
    ) {
        matched.clear();
        index.candidates(element, &self.document.names, scratch, &mut |entry| {
            if self.matcher.matches(entry.selector, node) {
                matched.push(*entry);
            }
        });
        matched.sort_unstable_by_key(|entry| (entry.specificity, entry.order));
    }
}

/// The page's text and link colours before `<body>` sets its own: Chrome's
/// defaults, or their dark forms when `<meta name=color-scheme>` makes the
/// page dark. `<body link>` overrides the link colour in either scheme.
fn document_colors(document: &Document, media: &MediaEnvironment) -> DocumentColors {
    let opaque = |r, g, b| Color { r, g, b, a: 255 };
    let (text, link) = if dark(document, media) {
        (opaque(255, 255, 255), opaque(0x9e, 0x9e, 0xff))
    } else {
        (opaque(0, 0, 0), opaque(0, 0, 238))
    };
    let custom = document
        .html_child(known::BODY)
        .and_then(|body| document.element(body))
        .and_then(|body| body.attribute(known::LINK))
        .and_then(legacy::color);
    DocumentColors {
        initial: text,
        text,
        link: custom.unwrap_or(link),
    }
}

/// Whether the first `<meta name=color-scheme>` picks the dark scheme: it
/// lists `dark`, and either not `light` or the user prefers dark.
fn dark(document: &Document, media: &MediaEnvironment) -> bool {
    let meta = document.descendants(document.root()).find_map(|node| {
        let element = document.element(node)?;
        let named = element
            .attribute(known::NAME)
            .is_some_and(|name| name.trim().eq_ignore_ascii_case("color-scheme"));
        (element.is_html(known::META) && named).then(|| element.attribute(known::CONTENT))?
    });
    let Some(content) = meta else {
        return false;
    };
    let has = |scheme: &str| {
        content
            .split(|c: char| c.is_ascii_whitespace() || c == ',')
            .any(|word| word.eq_ignore_ascii_case(scheme))
    };
    has("dark") && (!has("light") || media.color_scheme == ColorScheme::Dark)
}
