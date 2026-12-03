//! Table layout tests: DOMs built by hand, with the styles Chrome's
//! cascade gives them written out (the cascade is a stub until track B
//! lands), cell content from `stand_in.rs`, and expected boxes copied from
//! Chrome: the `corpus/micro/ref/table-*.fixed.json` references, or scratch
//! pages measured the same way where a test says "probed".

mod collapse;
mod fixed;
mod fixtures;
mod fixup;
mod probed;
mod rendered;
mod rows;
mod stress;

pub use rendered::{Rendered, assert_box, assert_word};

use std::collections::HashMap;

use super::stand_in::{Piece, StandIn};
use crate::dom::{Attribute, Document, LocalName, Namespace, NodeId, known};
use crate::geom::{Edges, Point, Size};
use crate::host::{FontId, FontMetrics, FontRequest, Host};
use crate::layout::context::{LayoutContext, Sizing, Space};
use crate::layout::fragment::{BoxEdges, Child, FragmentKind};
use crate::layout::tree::{BoxId, BoxKind, BoxTree};
use crate::style::computed::{LengthAuto, LengthPercentage, VerticalAlign};
use crate::style::{BorderCollapse, BoxSizing, ComputedStyle, Display, LineStyle, StyleId, Styles};

/// The harness's fixed font: every character 1em.
struct FixedHost;

impl Host for FixedHost {
    fn font(&mut self, _: &FontRequest<'_>) -> FontId {
        FontId(0)
    }

    fn font_metrics(&mut self, _: FontId, size: f32) -> FontMetrics {
        FontMetrics {
            ascent: 0.8 * size,
            descent: 0.2 * size,
            line_gap: 0.0,
            x_height: 0.5 * size,
        }
    }

    fn text_width(&mut self, _: FontId, size: f32, text: &str) -> f32 {
        text.chars().count() as f32 * size
    }

    fn image_size(&mut self, _: &str) -> Option<Size> {
        None
    }
}

/// Style shorthands for what the cascade will emit.
pub trait StyleExt: Sized {
    fn with(self, change: impl FnOnce(&mut ComputedStyle)) -> Self;

    fn border(self, width: f32) -> Self {
        self.with(|s| {
            s.border_width = edges(width);
            s.border_style = edges(if width > 0.0 {
                LineStyle::Solid
            } else {
                LineStyle::None
            });
        })
    }
    fn padding(self, px: f32) -> Self {
        self.with(|s| s.padding = edges(LengthPercentage::px(px)))
    }
    fn spacing(self, px: f32) -> Self {
        self.with(|s| s.inherited.border_spacing = [px, px])
    }
    fn width(self, px: f32) -> Self {
        self.with(|s| s.width = LengthAuto::Length(LengthPercentage::px(px)))
    }
    fn width_percent(self, percent: f32) -> Self {
        self.with(|s| {
            s.width = LengthAuto::Length(LengthPercentage { px: 0.0, percent });
        })
    }
    fn height(self, px: f32) -> Self {
        self.with(|s| s.height = LengthAuto::Length(LengthPercentage::px(px)))
    }
    fn valign(self, align: VerticalAlign) -> Self {
        self.with(|s| s.vertical_align = align)
    }
    fn collapse(self) -> Self {
        self.with(|s| s.inherited.border_collapse = BorderCollapse::Collapse)
    }
    fn font_size(self, px: f32) -> Self {
        self.with(|s| s.inherited.font_size = px)
    }
}

impl StyleExt for ComputedStyle {
    fn with(mut self, change: impl FnOnce(&mut ComputedStyle)) -> Self {
        change(&mut self);
        self
    }
}

pub fn edges<T: Copy>(value: T) -> Edges<T> {
    Edges {
        top: value,
        right: value,
        bottom: value,
        left: value,
    }
}

pub fn display(display: Display) -> ComputedStyle {
    ComputedStyle {
        display,
        ..ComputedStyle::INITIAL
    }
}

/// Chrome's UA table: border-box, 2 px spacing.
pub fn table() -> ComputedStyle {
    display(Display::Table)
        .with(|s| s.box_sizing = BoxSizing::BorderBox)
        .spacing(2.0)
}

/// `tbody`/`tr`: `vertical-align: middle`, which `td` inherits.
pub fn group() -> ComputedStyle {
    display(Display::TableRowGroup).valign(VerticalAlign::Middle)
}

pub fn row() -> ComputedStyle {
    display(Display::TableRow).valign(VerticalAlign::Middle)
}

/// `td` with Chrome's 1 px padding.
pub fn cell() -> ComputedStyle {
    display(Display::TableCell)
        .valign(VerticalAlign::Middle)
        .padding(1.0)
}

pub fn block() -> ComputedStyle {
    display(Display::Block)
}

/// Words of the fixed font at 16 px; `\n` is a forced break.
pub fn words(text: &str) -> StandIn {
    sized_words(&[(text, 16.0)])
}

/// Runs of words at their sizes, one space between runs.
pub fn sized_words(runs: &[(&str, f32)]) -> StandIn {
    let mut pieces = Vec::new();
    for &(text, size) in runs {
        for (index, line) in text.split('\n').enumerate() {
            if index > 0 {
                pieces.push(Piece::Break);
            }
            for word in line.split(' ').filter(|w| !w.is_empty()) {
                let chars = u32::try_from(word.chars().count()).unwrap_or(0);
                pieces.push(Piece::Word { chars, size });
            }
        }
    }
    StandIn::Text(pieces)
}

/// Whose content a stand-in describes.
#[derive(Clone, Copy)]
pub enum Target {
    Node(NodeId),
    /// The anonymous box `fix_up` put around this element.
    ParentOf(NodeId),
    /// The nearest table box around this element.
    TableOf(NodeId),
}

impl Target {
    fn resolve(self, tree: &BoxTree, boxes: &HashMap<NodeId, BoxId>) -> Option<BoxId> {
        match self {
            Target::Node(node) => boxes.get(&node).copied(),
            Target::ParentOf(node) => boxes.get(&node).and_then(|&b| tree.parent(b)),
            Target::TableOf(node) => {
                let mut id = *boxes.get(&node)?;
                while tree.get(id)?.kind != BoxKind::Table {
                    id = tree.parent(id)?;
                }
                Some(id)
            }
        }
    }
}

/// A document under construction.
pub struct Page {
    pub doc: Document,
    styles: Vec<(NodeId, ComputedStyle)>,
    content: Vec<(Target, StandIn)>,
    /// Cells holding nothing but a table: (cell, table).
    nested: Vec<(NodeId, NodeId)>,
    pub body: NodeId,
}

impl Page {
    pub fn new() -> Page {
        let mut page = Page {
            doc: Document::new(),
            styles: Vec::new(),
            content: Vec::new(),
            nested: Vec::new(),
            body: NodeId(0),
        };
        let root = page.doc.root();
        let html = page.element(root, known::HTML, &[], block());
        page.body = page.element(html, known::BODY, &[], block());
        page
    }

    pub fn element(
        &mut self,
        parent: NodeId,
        name: LocalName,
        attributes: &[(LocalName, &str)],
        style: ComputedStyle,
    ) -> NodeId {
        let attributes = attributes
            .iter()
            .map(|&(name, value)| Attribute {
                name,
                value: value.to_owned(),
            })
            .collect();
        let node = self
            .doc
            .create_element(name, Namespace::Html, attributes)
            .unwrap_or(NodeId(0));
        self.doc.append(parent, node);
        self.styles.push((node, style));
        node
    }

    pub fn text(&mut self, parent: NodeId, text: &str) {
        self.doc.append_text(parent, text);
    }

    /// A cell holding `content`.
    pub fn cell(
        &mut self,
        row: NodeId,
        attributes: &[(LocalName, &str)],
        style: ComputedStyle,
        content: StandIn,
    ) -> NodeId {
        let cell = self.element(row, known::TD, attributes, style);
        self.content.push((Target::Node(cell), content));
        cell
    }

    pub fn content(&mut self, target: Target, content: StandIn) {
        self.content.push((target, content));
    }

    /// A cell holding only a table, which the caller fills.
    pub fn nesting_cell(
        &mut self,
        row: NodeId,
        style: ComputedStyle,
        table: ComputedStyle,
    ) -> (NodeId, NodeId) {
        let cell = self.element(row, known::TD, &[], style);
        let inner = self.element(cell, known::TABLE, &[], table);
        self.nested.push((cell, inner));
        (cell, inner)
    }

    /// A row group and a row in it.
    pub fn group_and_row(&mut self, table: NodeId) -> (NodeId, NodeId) {
        let tbody = self.element(table, known::TBODY, &[], group());
        let tr = self.element(tbody, known::TR, &[], row());
        (tbody, tr)
    }

    /// Lays out each of `tables` at `(8 + its margin, y)` in an 800 px wide
    /// page with 8 px body margins, as the fixtures are.
    pub fn render(&self, tables: &[(NodeId, f32)]) -> Rendered {
        self.render_in(tables, 784.0)
    }

    /// The same in a body `width` wide (464 for the 480 px references).
    pub fn render_in(&self, tables: &[(NodeId, f32)], width: f32) -> Rendered {
        let at: Vec<_> = tables
            .iter()
            .map(|&(table, y)| (Target::Node(table), Point { x: 8.0, y }))
            .collect();
        self.render_at(&at, width)
    }

    /// The page's styles (text styled like its parent) and its box tree,
    /// fixed up.
    pub fn tree(&self) -> (Styles, BoxTree) {
        let mut styles = Styles::new(self.doc.len());
        for &(node, style) in &self.styles {
            let id = styles.push(style);
            styles.assign(node, id);
        }
        for node in self.doc.descendants(self.doc.root()) {
            if self.doc.text(node).is_some()
                && let Some(parent) = self.doc.parent(node).and_then(|p| styles.of(p))
            {
                styles.assign(node, parent);
            }
        }
        let tree = crate::layout::tree::build::build(&self.doc, &mut styles);
        (styles, tree)
    }

    /// Lays out each table at its point (plus its left margin) in a
    /// containing block `width` wide.
    pub fn render_at(&self, tables: &[(Target, Point)], width: f32) -> Rendered {
        let (styles, tree) = self.tree();
        let boxes = node_boxes(&tree);
        let mut host = FixedHost;
        let viewport = Size {
            width: width + 16.0,
            height: 800.0,
        };
        let mut cx = LayoutContext::new(&self.doc, &styles, &tree, &mut host, viewport);
        for (target, content) in &self.content {
            if let Some(id) = target.resolve(&tree, &boxes) {
                cx.table_cache.stand_ins.content.insert(id, content.clone());
            }
        }
        for &(cell, table) in &self.nested {
            if let (Some(&cell), Some(&table)) = (boxes.get(&cell), boxes.get(&table)) {
                cx.table_cache
                    .stand_ins
                    .content
                    .insert(cell, StandIn::Table(table));
            }
        }
        let mut kids = Vec::new();
        let mut laid = Vec::new();
        for &(target, at) in tables {
            let Some(id) = target.resolve(&tree, &boxes) else {
                continue;
            };
            let result = cx.layout(id, space(width));
            kids.push(Child {
                offset: Point {
                    x: at.x + result.margin.left,
                    y: at.y,
                },
                fragment: result.fragment,
            });
            laid.push(result);
        }
        let page = cx.fragments.push(
            FragmentKind::Box {
                layout_box: BoxId(u32::MAX),
                edges: BoxEdges::default(),
            },
            None,
            StyleId(0),
            viewport,
            &kids,
        );
        cx.fragments.set_root(Child {
            offset: Point::default(),
            fragment: page,
        });
        let layouts = std::mem::take(&mut cx.table_cache.stand_ins.layouts);
        let fragments = std::mem::take(&mut cx.fragments);
        Rendered::gather(&fragments, layouts, laid)
    }
}

/// The space a block lays a table child out in.
pub fn space(width: f32) -> Space {
    Space {
        containing_width: width,
        available_width: width,
        containing_height: None,
        sizing: Sizing::Stretch,
    }
}

pub fn box_of(tree: &BoxTree, node: NodeId) -> Option<BoxId> {
    node_boxes(tree).get(&node).copied()
}

/// Each element's box, so a test with thousands of cells finds them in
/// constant time.
fn node_boxes(tree: &BoxTree) -> HashMap<NodeId, BoxId> {
    (0..tree.len())
        .map(|i| BoxId(u32::try_from(i).unwrap_or(u32::MAX)))
        .filter_map(|id| Some((tree.get(id)?.node?, id)))
        .collect()
}
