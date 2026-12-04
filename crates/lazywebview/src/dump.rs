//! The DOM / style / geometry dump the harness compares with Chrome's
//! (`tools/probe.js` writes the reference in the same shape; docs/DUMP.md).
//!
//! [`render`](crate::render) builds it (`dump/build.rs`) from the DOM, the
//! computed styles and the fragment tree, so no track touches the dump: an
//! element is dumped with Chrome's spelling of its style, its box is the
//! union of its fragments, a text node's rectangles are its text
//! fragments (`text_rects.rs`), and elements carrying a `data-lw` attribute (the harness's
//! own) are left out with their subtree.

mod build;
mod geometry;
mod list_text;
mod style;
mod text_rects;

use std::fmt::Write;

pub(crate) use build::build;
pub use list_text::display_list_text;

/// One computed style value, as the reference spells it.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// A keyword (`block`, `normal`) or anything else kept as text.
    Keyword(String),
    /// A length in CSS pixels.
    Px(f32),
    /// A colour, written `#rrggbbaa`.
    Color(crate::Color),
}

/// A DOM node with what the engine computed for it.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Element {
        /// The lower-case tag name.
        tag: String,
        id: Option<String>,
        class: Option<String>,
        /// The properties listed in docs/DUMP.md, in any order.
        style: Vec<(&'static str, Value)>,
        /// The border box `[x, y, width, height]`: the union of the
        /// element's fragments, or `None` when it generates no box.
        rect: Option<[f32; 4]>,
        kids: Vec<Node>,
    },
    Text {
        /// The text node's data, before white-space collapsing.
        text: String,
        /// One `[x, y, width, height]` per line the text ends up on.
        lines: Vec<[f32; 4]>,
    },
}

/// A whole page's dump.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Dump {
    /// The viewport the page was laid out in, `[width, height]`.
    pub viewport: [f32; 2],
    /// The page's scrollable size.
    pub size: [f32; 2],
    pub quirks: bool,
    /// The doctype's name, public id and system id, if there is one.
    pub doctype: Option<[String; 3]>,
    /// The `<html>` element.
    pub root: Option<Node>,
}

impl Dump {
    /// The dump as the JSON `tools/lw.py` reads.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        let _ = write!(
            out,
            "{{\"version\":1,\"viewport\":[{},{}],\"size\":[{},{}],\"quirks\":{},\"doctype\":",
            num(self.viewport[0]),
            num(self.viewport[1]),
            num(self.size[0]),
            num(self.size[1]),
            self.quirks
        );
        match &self.doctype {
            Some(parts) => {
                out.push('[');
                for (i, part) in parts.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    string(&mut out, part);
                }
                out.push(']');
            }
            None => out.push_str("null"),
        }
        out.push_str(",\"root\":");
        match &self.root {
            Some(root) => node(&mut out, root),
            None => out.push_str("null"),
        }
        out.push('}');
        out
    }
}

/// Recursion here is bounded: the builder stops at
/// [`MAX_DOM_DEPTH`](crate::limits::MAX_DOM_DEPTH).
fn node(out: &mut String, n: &Node) {
    match n {
        Node::Text { text, lines } => {
            out.push_str("{\"text\":");
            string(out, text);
            out.push_str(",\"lines\":[");
            for (i, line) in lines.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                rect(out, line);
            }
            out.push_str("]}");
        }
        Node::Element {
            tag,
            id,
            class,
            style,
            rect: bounds,
            kids,
        } => {
            out.push_str("{\"tag\":");
            string(out, tag);
            for (key, value) in [("id", id), ("class", class)] {
                if let Some(value) = value {
                    let _ = write!(out, ",\"{key}\":");
                    string(out, value);
                }
            }
            out.push_str(",\"style\":{");
            for (i, (key, value)) in style.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                let _ = write!(out, "\"{key}\":");
                match value {
                    Value::Keyword(word) => string(out, word),
                    Value::Px(px) => out.push_str(&num(*px)),
                    Value::Color(c) => {
                        let _ = write!(out, "\"#{:02x}{:02x}{:02x}{:02x}\"", c.r, c.g, c.b, c.a);
                    }
                }
            }
            out.push_str("},\"box\":");
            match bounds {
                Some(bounds) => rect(out, bounds),
                None => out.push_str("null"),
            }
            if !kids.is_empty() {
                out.push_str(",\"kids\":[");
                for (i, kid) in kids.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    node(out, kid);
                }
                out.push(']');
            }
            out.push('}');
        }
    }
}

fn rect(out: &mut String, r: &[f32; 4]) {
    let _ = write!(
        out,
        "[{},{},{},{}]",
        num(r[0]),
        num(r[1]),
        num(r[2]),
        num(r[3])
    );
}

/// Two decimals, like the reference; never `NaN` or `inf`, which JSON lacks.
fn num(value: f32) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let rounded = (f64::from(value) * 100.0).round() / 100.0;
    format!("{rounded}")
}

fn string(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests;

/// The dump of `html` laid out in 800 × 600 with every code point 1 em wide.
#[cfg(test)]
fn build_for_test(html: &str) -> Dump {
    let options = crate::RenderOptions::new(800.0, 600.0);
    crate::render(html, &mut tests::FixedHost, &options).dump
}
