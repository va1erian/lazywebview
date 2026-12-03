//! A fragment tree and styles built by hand, and the display list they paint
//! to as compact text.
//!
//! The text is `display_list_text` with the verbose `Debug` of rectangles,
//! sizes, points, edges and colours folded onto one short form each, so a
//! snapshot can be reviewed line by line:
//!
//! - `[x y w h]` a rectangle, `WxH` a size, `(x,y)` a point;
//! - `<top right bottom left>` four edges;
//! - `#rrggbbaa` a colour.

use std::collections::HashMap;

use crate::display_list::{DisplayList, Item};
use crate::dom::{Attribute, Document, LocalName, Namespace, NodeId, known};
use crate::dump::display_list_text;
use crate::geom::{Edges, Point, Size};
use crate::host::FontId;
use crate::layout::fragment::{BoxEdges, Child, FragmentId};
use crate::layout::tree::BoxId;
use crate::layout::{FragmentKind, FragmentTree};
use crate::paint::{Resources, paint_with};
use crate::style::{
    BackgroundId, BackgroundImage, ComputedStyle, Display, FontFamilyId, StyleId, Styles,
};

pub(super) const VIEWPORT: Size = Size {
    width: 800.0,
    height: 600.0,
};

/// What a test feeds paint besides the fragments.
#[derive(Default)]
pub(super) struct TestResources {
    backgrounds: Vec<BackgroundImage>,
    natural_sizes: HashMap<String, Size>,
}

impl Resources for TestResources {
    fn background(&self, id: BackgroundId) -> Option<&BackgroundImage> {
        self.backgrounds.get(id.0 as usize)
    }

    fn natural_size(&mut self, url: &str) -> Option<Size> {
        self.natural_sizes.get(url).copied()
    }
}

pub(super) struct TestPage {
    pub document: Document,
    pub styles: Styles,
    pub fragments: FragmentTree,
    pub resources: TestResources,
    pub html: NodeId,
    pub body: NodeId,
}

impl TestPage {
    pub fn new() -> TestPage {
        let mut document = Document::new();
        let root = document.root();
        let html = element(&mut document, root, known::HTML, &[]);
        let body = element(&mut document, html, known::BODY, &[]);
        TestPage {
            document,
            styles: Styles::new(64),
            fragments: FragmentTree::default(),
            resources: TestResources::default(),
            html,
            body,
        }
    }

    /// A new element under `parent`.
    pub fn element(
        &mut self,
        parent: NodeId,
        name: LocalName,
        attributes: &[(LocalName, &str)],
    ) -> NodeId {
        element(&mut self.document, parent, name, attributes)
    }

    /// A style: initial values and `display: block`, then `change`.
    pub fn style(&mut self, change: impl FnOnce(&mut ComputedStyle)) -> StyleId {
        let mut style = ComputedStyle::INITIAL;
        style.display = Display::Block;
        style.inherited.font_family = FontFamilyId(0);
        change(&mut style);
        self.styles.push(style)
    }

    /// A style with only `display` set.
    pub fn display(&mut self, display: Display) -> StyleId {
        self.style(|s| s.display = display)
    }

    /// Registers a background image layer; the style points at it.
    pub fn background(&mut self, layer: BackgroundImage) -> BackgroundId {
        self.resources.backgrounds.push(layer);
        BackgroundId(u32::try_from(self.resources.backgrounds.len() - 1).unwrap_or(0))
    }

    /// Tells paint the natural size of an image.
    pub fn natural_size(&mut self, url: &str, width: f32, height: f32) {
        self.resources
            .natural_sizes
            .insert(url.to_owned(), Size { width, height });
    }

    /// A box fragment of `width` x `height`.
    pub fn boxed(
        &mut self,
        node: Option<NodeId>,
        style: StyleId,
        (width, height): (f32, f32),
        kids: &[Child],
    ) -> FragmentId {
        self.boxed_with(node, style, (width, height), BoxEdges::default(), kids)
    }

    pub fn boxed_with(
        &mut self,
        node: Option<NodeId>,
        style: StyleId,
        (width, height): (f32, f32),
        edges: BoxEdges,
        kids: &[Child],
    ) -> FragmentId {
        let kind = FragmentKind::Box {
            layout_box: BoxId(0),
            edges,
        };
        self.fragments
            .push(kind, node, style, Size { width, height }, kids)
    }

    /// A line box of `width` x 16.
    pub fn line(
        &mut self,
        style: StyleId,
        width: f32,
        forced_break: bool,
        kids: &[Child],
    ) -> FragmentId {
        let kind = FragmentKind::Line {
            baseline: 12.8,
            forced_break,
        };
        let size = Size {
            width,
            height: 16.0,
        };
        self.fragments.push(kind, None, style, size, kids)
    }

    /// Text in a 16 px face with ascent 12.8: one em per character wide.
    pub fn text(&mut self, style: StyleId, string: &str) -> FragmentId {
        self.text_sized(style, string, 16.0)
    }

    pub fn text_sized(&mut self, style: StyleId, string: &str, font_size: f32) -> FragmentId {
        self.text_justified(style, string, font_size, 0.0)
    }

    pub fn text_justified(
        &mut self,
        style: StyleId,
        string: &str,
        font_size: f32,
        justify: f32,
    ) -> FragmentId {
        let text = self.fragments.push_text(string);
        let kind = FragmentKind::Text {
            text,
            font: FontId(7),
            font_size,
            baseline: font_size * 0.8,
            justify,
        };
        let size = Size {
            width: font_size * string.chars().count() as f32,
            height: font_size,
        };
        self.fragments.push(kind, None, style, size, &[])
    }

    /// Paints with `root` at the page's origin, and returns the list.
    pub fn list(&mut self, root: FragmentId) -> DisplayList {
        self.fragments.set_root(at(0.0, 0.0, root));
        paint_with(
            &self.document,
            &self.styles,
            &self.fragments,
            &mut self.resources,
            VIEWPORT,
        )
    }

    /// The list as compact text.
    pub fn render(&mut self, root: FragmentId) -> String {
        compact(&display_list_text(&self.list(root)))
    }
}

fn element(
    document: &mut Document,
    parent: NodeId,
    name: LocalName,
    attributes: &[(LocalName, &str)],
) -> NodeId {
    let attributes = attributes
        .iter()
        .map(|(name, value)| Attribute {
            name: *name,
            value: (*value).to_owned(),
        })
        .collect();
    let node = document
        .create_element(name, Namespace::Html, attributes)
        .unwrap_or(parent);
    document.append(parent, node);
    node
}

pub(super) fn at(x: f32, y: f32, fragment: FragmentId) -> Child {
    Child {
        offset: Point { x, y },
        fragment,
    }
}

pub(super) fn edges(width: f32) -> Edges<f32> {
    Edges {
        top: width,
        right: width,
        bottom: width,
        left: width,
    }
}

/// The items' kinds, in order: `Rect`, `Text`, `PushClip`...
pub(super) fn kinds(list: &DisplayList) -> Vec<&'static str> {
    list.items()
        .iter()
        .map(|item| match item {
            Item::Rect { .. } => "Rect",
            Item::Border { .. } => "Border",
            Item::Text { .. } => "Text",
            Item::Image { .. } => "Image",
            Item::Tiles { .. } => "Tiles",
            Item::Gradient { .. } => "Gradient",
            Item::PushClip { .. } => "PushClip",
            Item::PopClip => "PopClip",
        })
        .collect()
}

/// Folds `Name { first: a, second: b }` into `render(["a", "b"])`.
fn fold(text: &str, name: &str, fields: &[&str], render: fn(&[&str]) -> String) -> String {
    let open = format!("{name} {{ {}: ", fields.first().copied().unwrap_or(""));
    let mut out = String::new();
    let mut rest = text;
    'scan: while let Some(start) = rest.find(&open) {
        out.push_str(rest.get(..start).unwrap_or(""));
        let mut cursor = start + open.len();
        let mut values: Vec<&str> = Vec::new();
        for (i, _) in fields.iter().enumerate() {
            let delimiter = match fields.get(i + 1) {
                Some(next) => format!(", {next}: "),
                None => " }".to_owned(),
            };
            let tail = rest.get(cursor..).unwrap_or("");
            let Some(length) = tail.find(&delimiter) else {
                out.push_str(&open);
                rest = rest.get(start + open.len()..).unwrap_or("");
                continue 'scan;
            };
            values.push(tail.get(..length).unwrap_or(""));
            cursor += length + delimiter.len();
        }
        out.push_str(&render(&values));
        rest = rest.get(cursor..).unwrap_or("");
    }
    out.push_str(rest);
    out
}

fn compact(text: &str) -> String {
    let text = fold(text, "Color", &["r", "g", "b", "a"], |v| {
        let byte = |s: &str| s.parse::<u8>().unwrap_or(0);
        format!(
            "#{:02x}{:02x}{:02x}{:02x}",
            byte(v[0]),
            byte(v[1]),
            byte(v[2]),
            byte(v[3])
        )
    });
    let text = fold(&text, "Rect", &["x", "y", "width", "height"], |v| {
        format!("[{} {} {} {}]", v[0], v[1], v[2], v[3])
    });
    let text = fold(&text, "Size", &["width", "height"], |v| {
        format!("{}x{}", v[0], v[1])
    });
    let text = fold(&text, "Point", &["x", "y"], |v| {
        format!("({},{})", v[0], v[1])
    });
    let text = fold(&text, "Edges", &["top", "right", "bottom", "left"], |v| {
        format!("<{} {} {} {}>", v[0], v[1], v[2], v[3])
    });
    trim_zero_fractions(&text)
}

/// `10.0` as `10`.
fn trim_zero_fractions(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (i, &c) in chars.iter().enumerate() {
        let after_digit = i > 0 && chars.get(i - 1).is_some_and(char::is_ascii_digit);
        let zero_fraction = c == '.'
            && after_digit
            && chars.get(i + 1) == Some(&'0')
            && !chars.get(i + 2).is_some_and(char::is_ascii_digit);
        if zero_fraction {
            continue;
        }
        let dropped_zero = c == '0'
            && i >= 2
            && chars.get(i - 1) == Some(&'.')
            && chars.get(i - 2).is_some_and(char::is_ascii_digit)
            && !chars.get(i + 1).is_some_and(char::is_ascii_digit);
        if !dropped_zero {
            out.push(c);
        }
    }
    out
}

/// The expected text: `lines` joined, one per line, newline last.
pub(super) fn lines(lines: &[&str]) -> String {
    let mut text = lines.join("\n");
    text.push('\n');
    text
}
