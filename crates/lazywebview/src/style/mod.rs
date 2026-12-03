//! The cascade (PLAN.md, track B): from a document and its style sheets to
//! one [`ComputedStyle`] per element.
//!
//! The contract is [`cascade`] and [`Styles`]. Styles live in one `Vec`,
//! addressed by [`StyleId`]; an element's id is found through its
//! [`NodeId`], a text node answers its parent's, and the box tree adds
//! styles for the anonymous boxes it creates ([`Styles::anonymous`]). Every
//! element gets a style, `display: none` subtrees included, because Chrome's
//! `getComputedStyle` reports one for them and the dump compares it.
//!
//! Track B owns this directory: the UA style sheets (standards and quirks),
//! presentational attributes as zero-specificity author rules, selector
//! matching, `!important`, inheritance and computing values (including
//! `currentcolor`, `em`, blockification, border widths that compute to 0
//! under `border-style: none`). Until it lands, [`cascade`] gives every
//! element initial values and a `display` from the minimal tag table in
//! `ua.rs`.

pub mod computed;
pub mod keywords;
mod ua;

pub use computed::{BackgroundId, ComputedStyle, FontFamilyId};
pub use keywords::*;

use crate::css::MediaEnvironment;
use crate::css::value::Gradient;
use crate::dom::{Document, Edge, NodeData, NodeId};

/// An index into [`Styles`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StyleId(pub u32);

/// A `background-image` layer.
#[derive(Debug, Clone, PartialEq)]
pub enum BackgroundImage {
    /// The URL as written; paint hands it to the host through the display
    /// list's image table.
    Url(Box<str>),
    LinearGradient(Gradient),
}

/// Every computed style of a document.
#[derive(Debug)]
pub struct Styles {
    styles: Vec<ComputedStyle>,
    /// Per [`NodeId`]: the element's style, or for a text node its parent's.
    by_node: Vec<Option<StyleId>>,
    /// `font-family` lists, as [`crate::FontRequest::families`] wants them.
    families: Vec<Box<str>>,
    backgrounds: Vec<BackgroundImage>,
}

impl Styles {
    /// Room for a document of `nodes` nodes, with the initial font family.
    pub fn new(nodes: usize) -> Self {
        Styles {
            styles: Vec::with_capacity(nodes),
            by_node: vec![None; nodes],
            // The initial `font-family`; the host maps generic names to
            // faces (Chrome on Windows: `serif` is Times New Roman).
            families: vec!["serif".into()],
            backgrounds: Vec::new(),
        }
    }

    /// The style `id`; the initial style for an id that does not exist, so
    /// a bad id cannot become a panic.
    pub fn get(&self, id: StyleId) -> &ComputedStyle {
        self.styles
            .get(id.0 as usize)
            .unwrap_or(&ComputedStyle::INITIAL)
    }

    /// The style of `node`: its own for an element, its parent's for a text
    /// node; `None` for a node outside the document.
    pub fn of(&self, node: NodeId) -> Option<StyleId> {
        self.by_node.get(node.index()).copied().flatten()
    }

    /// Adds a style and returns its id.
    pub fn push(&mut self, style: ComputedStyle) -> StyleId {
        let id = StyleId(u32::try_from(self.styles.len()).unwrap_or(u32::MAX));
        self.styles.push(style);
        id
    }

    /// Records `style` as `node`'s.
    pub fn assign(&mut self, node: NodeId, style: StyleId) {
        if let Some(slot) = self.by_node.get_mut(node.index()) {
            *slot = Some(style);
        }
    }

    /// The style of an anonymous box (CSS 2.1 §9.2.1.1, §17.2.1) inside a
    /// box styled `parent`: inherited properties from it, the rest initial.
    pub fn anonymous(&mut self, parent: StyleId, display: Display) -> StyleId {
        let style = ComputedStyle {
            display,
            ..ComputedStyle::inheriting(self.get(parent))
        };
        self.push(style)
    }

    /// The `font-family` list `id` names.
    pub fn family(&self, id: FontFamilyId) -> &str {
        self.families.get(id.0 as usize).map_or("serif", |f| f)
    }

    pub fn background(&self, id: BackgroundId) -> Option<&BackgroundImage> {
        self.backgrounds.get(id.0 as usize)
    }
}

/// Computes the style of every element of `document` for a viewport.
pub fn cascade(document: &Document, media: &MediaEnvironment) -> Styles {
    let _ = media;
    let mut styles = Styles::new(document.len());
    for edge in document.traverse(document.root()) {
        let Edge::Open(node) = edge else {
            continue;
        };
        let parent = document.parent(node).and_then(|p| styles.of(p));
        match document.node(node).map(|n| &n.data) {
            Some(NodeData::Element(element)) => {
                let inherited = parent.map_or(ComputedStyle::INITIAL, |p| *styles.get(p));
                let style = ComputedStyle {
                    display: ua::display(element),
                    ..ComputedStyle::inheriting(&inherited)
                };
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ColorScheme;
    use crate::dom::known;

    const MEDIA: MediaEnvironment = MediaEnvironment {
        width: 800.0,
        height: 800.0,
        color_scheme: ColorScheme::Light,
    };

    #[test]
    fn every_element_has_a_style_and_text_shares_its_parent() {
        let mut document = crate::html::parse("");
        let body = document.html_child(known::BODY).unwrap_or(document.root());
        document.append_text(body, "hello");
        let styles = cascade(&document, &MEDIA);
        let head = document.html_child(known::HEAD).unwrap_or(document.root());
        let text = document.first_child(body).unwrap_or(document.root());
        assert_eq!(
            styles.of(head).map(|s| styles.get(s).display),
            Some(Display::None)
        );
        assert_eq!(
            styles.of(body).map(|s| styles.get(s).display),
            Some(Display::Block)
        );
        assert_eq!(styles.of(text), styles.of(body));
        assert_eq!(styles.of(document.root()), None);
    }

    #[test]
    fn anonymous_styles_inherit_and_take_their_display() {
        let mut styles = Styles::new(0);
        let mut parent = ComputedStyle::INITIAL;
        parent.inherited.font_size = 30.0;
        parent.margin.top = computed::LengthAuto::Auto;
        let parent = styles.push(parent);
        let cell = styles.anonymous(parent, Display::TableCell);
        assert_eq!(styles.get(cell).display, Display::TableCell);
        assert_eq!(styles.get(cell).inherited.font_size, 30.0);
        assert_eq!(styles.get(cell).margin, ComputedStyle::INITIAL.margin);
    }

    #[test]
    fn unknown_ids_read_as_initial() {
        let styles = Styles::new(0);
        assert_eq!(styles.get(StyleId(7)), &ComputedStyle::INITIAL);
        assert_eq!(styles.family(FontFamilyId(9)), "serif");
    }
}
