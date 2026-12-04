//! Documents built by hand for the cascade's tests, through the DOM's
//! mutation API, so they do not depend on the HTML parser.

use crate::ColorScheme;
use crate::css::MediaEnvironment;
use crate::dom::{Attribute, Document, Namespace, NodeId, QuirksMode};

use super::{ComputedStyle, Styles, cascade};

pub struct TestDom {
    pub document: Document,
    pub head: NodeId,
    pub body: NodeId,
}

impl TestDom {
    /// `<html><head></head><body></body></html>`.
    pub fn new() -> Self {
        let mut document = Document::new();
        let root = document.root();
        let html = element(&mut document, "html", &[]);
        document.append(root, html);
        let head = element(&mut document, "head", &[]);
        document.append(html, head);
        let body = element(&mut document, "body", &[]);
        document.append(html, body);
        TestDom {
            document,
            head,
            body,
        }
    }

    pub fn quirks(mut self) -> Self {
        self.document.quirks_mode = QuirksMode::Quirks;
        self
    }

    /// Appends `<tag attributes…>` to `parent`.
    pub fn add(&mut self, parent: NodeId, tag: &str, attributes: &[(&str, &str)]) -> NodeId {
        let node = element(&mut self.document, tag, attributes);
        self.document.append(parent, node);
        node
    }

    pub fn text(&mut self, parent: NodeId, text: &str) {
        self.document.append_text(parent, text);
    }

    /// Appends `<style>css</style>` to the head.
    pub fn sheet(&mut self, css: &str) {
        let head = self.head;
        let style = self.add(head, "style", &[]);
        self.text(style, css);
    }

    /// Sets an attribute of the `<body>` element.
    pub fn body_attribute(&mut self, name: &str, value: &str) {
        let attribute = Attribute {
            name: self.document.names.intern(name),
            value: value.to_owned(),
        };
        let body = self.body;
        self.document.add_missing_attributes(body, vec![attribute]);
    }

    pub fn cascade(&self, width: f32) -> Styles {
        let media = MediaEnvironment {
            width,
            height: 600.0,
            color_scheme: ColorScheme::Light,
        };
        cascade(&self.document, &media)
    }

    /// The computed style of `node` at 800px.
    pub fn style(&self, node: NodeId) -> ComputedStyle {
        let styles = self.cascade(800.0);
        style_of(&styles, node)
    }
}

pub fn style_of(styles: &Styles, node: NodeId) -> ComputedStyle {
    styles
        .of(node)
        .map_or(ComputedStyle::INITIAL, |id| *styles.get(id))
}

fn element(document: &mut Document, tag: &str, attributes: &[(&str, &str)]) -> NodeId {
    let name = document.names.intern(tag);
    let attributes = attributes
        .iter()
        .map(|&(name, value)| Attribute {
            name: document.names.intern(name),
            value: value.to_owned(),
        })
        .collect();
    let fallback = document.root();
    let namespace = if tag == "svg" {
        Namespace::Svg
    } else {
        Namespace::Html
    };
    document
        .create_element(name, namespace, attributes)
        .unwrap_or(fallback)
}
