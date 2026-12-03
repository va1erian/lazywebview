//! Foreign content: `<svg>` and `<math>`, handled only far enough that what
//! follows them is not misplaced. Their attributes are not case-adjusted
//! (nothing reads them), but SVG's camel-case element names are, because the
//! dump compares tag names.

use super::{Builder, Open, Start, Tok};
use crate::dom::{LocalName, Namespace, known};

/// SVG element names that are not all lower case.
const SVG_TAG_NAMES: &[&str] = &[
    "altGlyph",
    "altGlyphDef",
    "altGlyphItem",
    "animateColor",
    "animateMotion",
    "animateTransform",
    "clipPath",
    "feBlend",
    "feColorMatrix",
    "feComponentTransfer",
    "feComposite",
    "feConvolveMatrix",
    "feDiffuseLighting",
    "feDisplacementMap",
    "feDistantLight",
    "feDropShadow",
    "feFlood",
    "feFuncA",
    "feFuncB",
    "feFuncG",
    "feFuncR",
    "feGaussianBlur",
    "feImage",
    "feMerge",
    "feMergeNode",
    "feMorphology",
    "feOffset",
    "fePointLight",
    "feSpecularLighting",
    "feSpotLight",
    "feTile",
    "feTurbulence",
    "foreignObject",
    "glyphRef",
    "linearGradient",
    "radialGradient",
    "textPath",
];

fn is_mathml_text_integration_point(node: Open) -> bool {
    node.namespace == Namespace::MathMl
        && matches!(
            node.name,
            known::MI | known::MO | known::MN | known::MS | known::MTEXT
        )
}

/// Start tags that end foreign content: they are HTML, written by someone
/// who forgot to close the `<svg>`.
fn breaks_out_of_foreign_content(start: &Start) -> bool {
    match start.name {
        known::FONT => [known::COLOR, known::FACE, known::SIZE]
            .iter()
            .any(|&name| start.attribute(name).is_some()),
        name => matches!(
            name,
            known::B
                | known::BIG
                | known::BLOCKQUOTE
                | known::BODY
                | known::BR
                | known::CENTER
                | known::CODE
                | known::DD
                | known::DIV
                | known::DL
                | known::DT
                | known::EM
                | known::EMBED
                | known::H1
                | known::H2
                | known::H3
                | known::H4
                | known::H5
                | known::H6
                | known::HEAD
                | known::HR
                | known::I
                | known::IMG
                | known::LI
                | known::LISTING
                | known::MENU
                | known::META
                | known::NOBR
                | known::OL
                | known::P
                | known::PRE
                | known::RUBY
                | known::S
                | known::SMALL
                | known::SPAN
                | known::STRONG
                | known::STRIKE
                | known::SUB
                | known::SUP
                | known::TABLE
                | known::TT
                | known::U
                | known::UL
                | known::VAR
        ),
    }
}

impl Builder<'_> {
    fn is_html_integration_point(&self, node: Open) -> bool {
        match node.namespace {
            Namespace::Svg => {
                matches!(node.name, known::FOREIGNOBJECT | known::DESC | known::TITLE)
            }
            Namespace::MathMl if node.name == known::ANNOTATION_XML => self
                .doc
                .names
                .lookup("encoding")
                .and_then(|name| self.doc.attribute(node.id, name))
                .is_some_and(|value| {
                    value.eq_ignore_ascii_case("text/html")
                        || value.eq_ignore_ascii_case("application/xhtml+xml")
                }),
            _ => false,
        }
    }

    /// Whether `token` is handled by the foreign content rules rather than
    /// by the current insertion mode (the tree construction dispatcher).
    pub(super) fn in_foreign_content(&self, token: &Tok) -> bool {
        let Some(node) = self.stack.last().copied() else {
            return false;
        };
        if node.namespace == Namespace::Html {
            return false;
        }
        let start_name = match token {
            Tok::Start(start) => Some(start.name),
            _ => None,
        };
        let is_text = matches!(token, Tok::Space(_) | Tok::Text(_));
        if is_mathml_text_integration_point(node)
            && (is_text || start_name.is_some_and(|n| n != known::MGLYPH && n != known::MALIGNMARK))
        {
            return false;
        }
        if node.namespace == Namespace::MathMl
            && node.name == known::ANNOTATION_XML
            && start_name == Some(known::SVG)
        {
            return false;
        }
        if self.is_html_integration_point(node) && (is_text || start_name.is_some()) {
            return false;
        }
        !matches!(token, Tok::Eof)
    }

    /// `<svg>` and `<math>` met in body.
    pub(super) fn foreign_root_start(&mut self, start: Start, namespace: Namespace) {
        self.reconstruct_formatting();
        let self_closing = start.self_closing;
        if self
            .insert_element(start.name, namespace, start.attributes)
            .is_some()
            && self_closing
        {
            self.pop();
        }
    }

    pub(super) fn foreign(&mut self, token: Tok) {
        match token {
            Tok::Space(text) => self.insert_text(text),
            Tok::Text(text) => {
                self.insert_text(text);
                self.frameset_ok = false;
            }
            Tok::Comment => self.insert_comment(),
            Tok::Doctype(_) | Tok::Eof => {}
            Tok::Start(start) => self.foreign_start(start),
            Tok::End(name) => self.foreign_end(name),
        }
    }

    /// Pops foreign elements until HTML content (or an integration point,
    /// which holds it) is current again.
    fn leave_foreign_content(&mut self) {
        while let Some(node) = self.current() {
            if node.namespace == Namespace::Html
                || is_mathml_text_integration_point(node)
                || self.is_html_integration_point(node)
            {
                break;
            }
            self.pop();
        }
    }

    fn foreign_start(&mut self, start: Start) {
        if breaks_out_of_foreign_content(&start) {
            self.leave_foreign_content();
            self.route(Tok::Start(start));
            return;
        }
        let namespace = self
            .current()
            .map_or(Namespace::Html, |node| node.namespace);
        let name = if namespace == Namespace::Svg {
            self.adjust_svg_name(start.name)
        } else {
            start.name
        };
        let self_closing = start.self_closing;
        if self
            .insert_element(name, namespace, start.attributes)
            .is_some()
            && self_closing
        {
            self.pop();
        }
    }

    fn adjust_svg_name(&mut self, name: LocalName) -> LocalName {
        let adjusted = {
            let text = self.doc.names.text(name);
            SVG_TAG_NAMES
                .iter()
                .find(|candidate| candidate.eq_ignore_ascii_case(text))
        };
        match adjusted {
            Some(adjusted) => self.doc.names.intern(adjusted),
            None => name,
        }
    }

    fn foreign_end(&mut self, name: LocalName) {
        if matches!(name, known::P | known::BR) {
            self.leave_foreign_content();
            // Through the mode, not `route`: inside a MathML text
            // integration point an end tag would come back here forever.
            self.process(self.mode, Tok::End(name));
            return;
        }
        let wanted = self.doc.names.text(name).to_owned();
        let mut index = self.stack.len();
        while let Some(above) = index.checked_sub(1) {
            index = above;
            let Some(node) = self.stack.get(index).copied() else {
                return;
            };
            if index == 0 {
                return;
            }
            let matches = self.doc.names.text(node.name).eq_ignore_ascii_case(&wanted);
            if matches {
                self.stack.truncate(index);
                return;
            }
            let below_is_html = index
                .checked_sub(1)
                .and_then(|i| self.stack.get(i))
                .is_some_and(|below| below.namespace == Namespace::Html);
            if below_is_html {
                self.process(self.mode, Tok::End(name));
                return;
            }
        }
    }
}
