//! A test page built through the `dom` API with computed styles set by
//! hand, so layout can be checked against Chrome's numbers before the HTML
//! parser and the cascade exist. Used by the tests of `block/`,
//! `replaced.rs` and the box tree builder.
//!
//! Inline layout is C2's and a stub until it lands, so a line of text
//! has no height here; tests give a leaf block `height: 16px` where Chrome
//! has one line of 16 px LwFixed text.

use crate::dom::{Attribute, Document, LocalName, Namespace, NodeId, QuirksMode, known};
use crate::geom::{Edges, Rect, Size};
use crate::host::{FontId, FontMetrics, FontRequest, Host};
use crate::layout::context::LayoutContext;
use crate::layout::fragment::{FragmentKind, FragmentTree, Visit};
use crate::layout::tree::build::build;
use crate::layout::tree::{BoxId, BoxTree};
use crate::style::computed::{LengthAuto, LengthPercentage};
use crate::style::{ComputedStyle, Display, Styles};

/// `px` as a computed length.
pub fn px(value: f32) -> LengthAuto {
    LengthAuto::Length(LengthPercentage::px(value))
}

/// `percent%` as a computed length.
pub fn percent(value: f32) -> LengthAuto {
    LengthAuto::Length(LengthPercentage {
        px: 0.0,
        percent: value,
    })
}

/// The same value on every side.
pub fn sides<T: Copy>(value: T) -> Edges<T> {
    Edges {
        top: value,
        right: value,
        bottom: value,
        left: value,
    }
}

/// The value or a test failure (the workspace denies `unwrap`).
pub fn some<T>(value: Option<T>) -> T {
    match value {
        Some(value) => value,
        None => panic!("expected a value"),
    }
}

/// A document and a computed style per element.
pub struct Page {
    pub document: Document,
    styles: Vec<Option<ComputedStyle>>,
    pub html: NodeId,
    pub body: NodeId,
}

impl Page {
    /// `html > body`, in no-quirks mode, with body's UA margin of 8 px.
    pub fn new() -> Page {
        let mut page = Page {
            document: Document::new(),
            styles: Vec::new(),
            html: NodeId(0),
            body: NodeId(0),
        };
        let root = page.document.root();
        page.html = page.element(root, known::HTML, |_| {});
        page.body = page.element(page.html, known::BODY, |s| s.margin = sides(px(8.0)));
        page
    }

    pub fn quirks(mut self) -> Page {
        self.document.quirks_mode = QuirksMode::Quirks;
        self
    }

    /// Appends element `name` to `parent`, styled by its UA `display` and
    /// then `style`.
    pub fn element(
        &mut self,
        parent: NodeId,
        name: LocalName,
        style: impl FnOnce(&mut ComputedStyle),
    ) -> NodeId {
        self.element_with(parent, name, &[], style)
    }

    /// [`element`](Self::element) with attributes.
    pub fn element_with(
        &mut self,
        parent: NodeId,
        name: LocalName,
        attributes: &[(LocalName, &str)],
        style: impl FnOnce(&mut ComputedStyle),
    ) -> NodeId {
        let attributes = attributes
            .iter()
            .map(|&(name, value)| Attribute {
                name,
                value: value.to_owned(),
            })
            .collect();
        let node = some(
            self.document
                .create_element(name, Namespace::Html, attributes),
        );
        self.document.append(parent, node);
        let inherited = self.style_of(parent).unwrap_or(ComputedStyle::INITIAL);
        let mut computed = ComputedStyle {
            display: ua_display(name),
            ..ComputedStyle::inheriting(&inherited)
        };
        style(&mut computed);
        self.set_style(node, computed);
        node
    }

    /// Changes `node`'s style (its descendants keep what they inherited).
    pub fn restyle(&mut self, node: NodeId, style: impl FnOnce(&mut ComputedStyle)) {
        let mut computed = self.style_of(node).unwrap_or(ComputedStyle::INITIAL);
        style(&mut computed);
        self.set_style(node, computed);
    }

    pub fn text(&mut self, parent: NodeId, text: &str) -> NodeId {
        let node = some(self.document.create_text(text));
        self.document.append(parent, node);
        node
    }

    fn style_of(&self, node: NodeId) -> Option<ComputedStyle> {
        self.styles.get(node.index()).copied().flatten()
    }

    fn set_style(&mut self, node: NodeId, style: ComputedStyle) {
        if self.styles.len() <= node.index() {
            self.styles.resize(node.index() + 1, None);
        }
        if let Some(slot) = self.styles.get_mut(node.index()) {
            *slot = Some(style);
        }
    }

    /// The styles as the cascade would hand them over.
    pub fn styles(&self) -> Styles {
        let mut styles = Styles::new(self.document.len());
        for node in self.document.descendants(self.document.root()) {
            if let Some(style) = self.style_of(node) {
                let id = styles.push(style);
                styles.assign(node, id);
            } else if let Some(parent) = self.document.parent(node).and_then(|p| styles.of(p)) {
                styles.assign(node, parent);
            }
        }
        styles
    }

    /// Builds the box tree and lays it out in a `width` × 800 viewport.
    pub fn lay_out(&self, width: f32) -> Layout {
        self.lay_out_with(width, &mut TestHost::default())
    }

    /// Builds the box tree and hands `test` a layout context for an
    /// 800 × 800 viewport, to call layout functions on single boxes (see
    /// [`box_of`]).
    pub fn with_context<R>(
        &self,
        host: &mut TestHost,
        test: impl FnOnce(&mut LayoutContext<'_>) -> R,
    ) -> R {
        let mut styles = self.styles();
        let boxes = build(&self.document, &mut styles);
        let viewport = Size {
            width: 800.0,
            height: 800.0,
        };
        let mut cx = LayoutContext::new(&self.document, &styles, &boxes, host, viewport);
        test(&mut cx)
    }

    pub fn lay_out_with(&self, width: f32, host: &mut TestHost) -> Layout {
        let mut styles = self.styles();
        let boxes = build(&self.document, &mut styles);
        let viewport = Size {
            width,
            height: 800.0,
        };
        let mut cx = LayoutContext::new(&self.document, &styles, &boxes, host, viewport);
        cx.layout_root();
        Layout::of(&self.document, cx.fragments, boxes)
    }
}

/// The first box generated for `node`.
pub fn box_of(boxes: &BoxTree, node: NodeId) -> BoxId {
    let index = (0..boxes.len()).find(|&index| {
        let id = BoxId(u32::try_from(index).unwrap_or(u32::MAX));
        boxes.get(id).is_some_and(|b| b.node == Some(node))
    });
    BoxId(u32::try_from(some(index)).unwrap_or(u32::MAX))
}

/// The UA sheet's `display` for the elements tests use.
fn ua_display(name: LocalName) -> Display {
    match name {
        known::HTML
        | known::BODY
        | known::DIV
        | known::P
        | known::CENTER
        | known::UL
        | known::OL
        | known::HR => Display::Block,
        known::LI => Display::ListItem,
        known::TABLE => Display::Table,
        known::TR => Display::TableRow,
        known::TD => Display::TableCell,
        _ => Display::Inline,
    }
}

/// LwFixed's metrics (every code point 1em, ascent 0.8, descent 0.2), and
/// the images it knows the size of.
#[derive(Debug, Default)]
pub struct TestHost {
    pub images: Vec<(&'static str, Size)>,
    /// How many times layout asked for an image's size.
    pub image_queries: usize,
}

impl Host for TestHost {
    fn font(&mut self, _request: &FontRequest<'_>) -> FontId {
        FontId(0)
    }

    fn font_metrics(&mut self, _font: FontId, size: f32) -> FontMetrics {
        FontMetrics {
            ascent: size * 0.8,
            descent: size * 0.2,
            line_gap: 0.0,
            x_height: size * 0.5,
        }
    }

    fn text_width(&mut self, _font: FontId, size: f32, text: &str) -> f32 {
        text.chars().count() as f32 * size
    }

    fn image_size(&mut self, url: &str) -> Option<Size> {
        self.image_queries += 1;
        self.images
            .iter()
            .find(|(known, _)| *known == url)
            .map(|&(_, size)| size)
    }
}

/// What a layout gave: each element's border box (the union of its box
/// fragments, as the dump reports it) and the trees.
pub struct Layout {
    rects: Vec<Option<Rect>>,
    pub fragments: FragmentTree,
    pub boxes: BoxTree,
}

impl Layout {
    fn of(document: &Document, fragments: FragmentTree, boxes: BoxTree) -> Layout {
        let mut rects = vec![None; document.len()];
        for visit in fragments.walk() {
            let Visit::Enter(id, origin) = visit else {
                continue;
            };
            let Some(fragment) = fragments.get(id) else {
                continue;
            };
            let (FragmentKind::Box { .. }, Some(node)) = (&fragment.kind, fragment.node) else {
                continue;
            };
            let rect = Rect {
                x: origin.x,
                y: origin.y,
                width: fragment.size.width,
                height: fragment.size.height,
            };
            if let Some(slot) = rects.get_mut(node.index()) {
                *slot = Some(slot.map_or(rect, |known| union(known, rect)));
            }
        }
        Layout {
            rects,
            fragments,
            boxes,
        }
    }

    /// `node`'s border box as `[x, y, width, height]`, `None` without one.
    pub fn rect(&self, node: NodeId) -> Option<[f32; 4]> {
        let rect = self.rects.get(node.index()).copied().flatten()?;
        Some([rect.x, rect.y, rect.width, rect.height])
    }

    /// Asserts `node`'s border box, within Chrome's 0.5 px tolerance.
    #[track_caller]
    pub fn assert_box(&self, node: NodeId, expected: [f32; 4]) {
        let Some(actual) = self.rect(node) else {
            panic!("node {node:?} has no box, expected {expected:?}");
        };
        let close = actual
            .iter()
            .zip(expected)
            .all(|(a, e)| (a - e).abs() <= 0.5);
        assert!(close, "node {node:?}: {actual:?}, expected {expected:?}");
    }
}

fn union(a: Rect, b: Rect) -> Rect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    Rect {
        x,
        y,
        width: (a.x + a.width).max(b.x + b.width) - x,
        height: (a.y + a.height).max(b.y + b.height) - y,
    }
}

/// Runs `test` on a thread with the stack a host gives `render`, as deep
/// layouts need.
pub fn on_render_stack(test: impl FnOnce() + Send) {
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new()
            .stack_size(crate::RENDER_STACK_BYTES)
            .spawn_scoped(scope, test);
        match thread.map(|t| t.join()) {
            Ok(Ok(())) => {}
            Ok(Err(panic)) => std::panic::resume_unwind(panic),
            Err(error) => panic!("no thread: {error}"),
        }
    });
}
