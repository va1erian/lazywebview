//! The first pass: the fragment tree flattened, once, into an array in
//! document order with everything the painting passes inherit down it.
//!
//! One [`FragmentTree::walk`] fills [`Scene::nodes`]. A fragment linked from
//! two parents is visited (and so recorded) once per link, which is why the
//! array is indexed by visit and never by [`FragmentId`]. Each node knows
//! where its subtree ends (`end`), so a later pass skips a subtree by
//! jumping, and every pass over the array is an explicit loop: no recursion
//! over the page, whatever its depth.

use crate::dom::{Document, NodeId, known};
use crate::geom::{Color, Point, Rect, Size};
use crate::layout::fragment::{BoxEdges, Fragment, FragmentId};
use crate::layout::{FragmentKind, FragmentTree, Visit};
use crate::limits::clamp_px;
use crate::style::{ComputedStyle, Display, Float, Overflow, Position, Styles};

/// How a fragment takes part in the painting order of CSS 2.1 appendix E.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Flow {
    /// `display: none`: paints nothing, and neither does anything below it.
    Hidden,
    /// Painted whole, as if it were a stacking context, after the blocks
    /// around it and before the inline content.
    Float,
    /// An inline-block or inline-table: painted whole, in the inline layer.
    AtomicInline,
    /// An inline box piece (`<span>`, `<a>`, `<img>`).
    InlineBox,
    /// Any other box: blocks, table parts, list items.
    Block,
    Line,
    Text,
}

/// The `text-decoration` lines in effect over a fragment's content: the
/// colour of the ancestor that declared each (CSS Text Decoration 3 §2).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Decoration {
    pub underline: Option<Color>,
    pub overline: Option<Color>,
    pub line_through: Option<Color>,
}

impl Decoration {
    fn declared_by(self, style: &ComputedStyle) -> Decoration {
        let lines = style.text_decoration_line;
        let color = style.inherited.color;
        Decoration {
            underline: if lines.underline {
                Some(color)
            } else {
                self.underline
            },
            overline: if lines.overline {
                Some(color)
            } else {
                self.overline
            },
            line_through: if lines.line_through {
                Some(color)
            } else {
                self.line_through
            },
        }
    }
}

/// The union of some rectangles; empty ones do not count.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Extent(Option<Rect>);

impl Extent {
    fn of(rect: Rect) -> Extent {
        Extent((rect.width > 0.0 && rect.height > 0.0).then_some(rect))
    }

    fn union(self, other: Extent) -> Extent {
        match (self.0, other.0) {
            (Some(a), Some(b)) => {
                let left = a.x.min(b.x);
                let top = a.y.min(b.y);
                Extent(Some(Rect {
                    x: left,
                    y: top,
                    width: (a.x + a.width).max(b.x + b.width) - left,
                    height: (a.y + a.height).max(b.y + b.height) - top,
                }))
            }
            (one, other) => Extent(one.or(other)),
        }
    }

    /// Whether anything of it lies outside `inside`, by more than rounding.
    fn exceeds(self, inside: Rect) -> bool {
        const EPSILON: f32 = 0.01;
        self.0.is_some_and(|r| {
            r.x < inside.x - EPSILON
                || r.y < inside.y - EPSILON
                || r.x + r.width > inside.x + inside.width + EPSILON
                || r.y + r.height > inside.y + inside.height + EPSILON
        })
    }
}

/// One visit of the fragment tree.
#[derive(Debug, Clone, Copy)]
pub(super) struct Node<'a> {
    pub id: FragmentId,
    pub fragment: &'a Fragment,
    pub style: &'a ComputedStyle,
    /// The border box's top-left, in page coordinates.
    pub origin: Point,
    /// One past the last node of this subtree.
    pub end: usize,
    pub flow: Flow,
    /// Its content is painted inside a clip: `overflow` is not `visible`
    /// and something would show outside the padding box, or the corners are
    /// rounded. Such a box is painted whole, like a float, so that one clip
    /// brackets everything inside it.
    pub clipped: bool,
    /// A box with `position` other than `static`: painted whole, in the
    /// layer of positioned boxes ([`super::context`]).
    pub positioned: bool,
    /// The product of this box's and its ancestors' `opacity`.
    pub opacity: f32,
    /// The lines in effect over this node's content.
    pub decoration: Decoration,
    /// The `a[href]` element this node is inside, or is.
    pub link: Option<NodeId>,
    extent: Extent,
}

impl Node<'_> {
    pub fn size(&self) -> Size {
        self.fragment.size
    }

    pub fn border_rect(&self) -> Rect {
        Rect {
            x: self.origin.x,
            y: self.origin.y,
            width: self.fragment.size.width,
            height: self.fragment.size.height,
        }
    }

    /// The used margins, borders and paddings; zero for a line or text.
    pub fn edges(&self) -> BoxEdges {
        match self.fragment.kind {
            FragmentKind::Box { edges, .. } => edges,
            _ => BoxEdges::default(),
        }
    }

    pub fn is_box(&self) -> bool {
        matches!(self.fragment.kind, FragmentKind::Box { .. })
    }
}

/// Everything the painting passes read.
pub(super) struct Scene<'a> {
    pub document: &'a Document,
    pub styles: &'a Styles,
    pub fragments: &'a FragmentTree,
    /// The page's size: what the canvas background covers.
    pub page: Size,
    pub viewport: Size,
    pub nodes: Vec<Node<'a>>,
    /// Whether any box is positioned, so that painting need not look for
    /// them on a page with none.
    pub has_positioned: bool,
    /// The node whose background is the canvas's ([`super::canvas`]).
    pub canvas_source: Option<usize>,
}

impl<'a> Scene<'a> {
    pub fn new(
        document: &'a Document,
        styles: &'a Styles,
        fragments: &'a FragmentTree,
        page: Size,
        viewport: Size,
    ) -> Self {
        let nodes = collect(document, styles, fragments);
        Scene {
            document,
            styles,
            fragments,
            page,
            viewport,
            canvas_source: super::canvas::source(document, &nodes),
            has_positioned: nodes.iter().any(|node| node.positioned),
            nodes,
        }
    }

    pub fn node(&self, index: usize) -> Option<&Node<'a>> {
        self.nodes.get(index)
    }

    /// The font size `rem` means: the root element's.
    pub fn root_font_size(&self) -> f32 {
        self.node(0)
            .map_or(ComputedStyle::INITIAL.inherited.font_size, |root| {
                root.style.inherited.font_size
            })
    }
}

fn flow_of(fragment: &Fragment, style: &ComputedStyle) -> Flow {
    match fragment.kind {
        FragmentKind::Line { .. } => Flow::Line,
        FragmentKind::Text { .. } => Flow::Text,
        FragmentKind::Box { .. } => match style.display {
            Display::None => Flow::Hidden,
            _ if style.float != Float::None => Flow::Float,
            Display::InlineBlock | Display::InlineTable => Flow::AtomicInline,
            Display::Inline => Flow::InlineBox,
            _ => Flow::Block,
        },
    }
}

/// `overflow` applies to block containers, not to inline boxes.
pub(super) fn clips_overflow(style: &ComputedStyle) -> bool {
    style.display != Display::Inline
        && (style.overflow_x != Overflow::Visible || style.overflow_y != Overflow::Visible)
}

/// Whether the fragment is a box that clips what sticks out of it. A line
/// box or text carries its element's style but is not that box: with
/// `width: 0` the line is empty too, and counting it as the clip would hide
/// the text it holds from the real clip's test.
fn clips_content(node: &Node<'_>) -> bool {
    matches!(node.fragment.kind, FragmentKind::Box { .. }) && clips_overflow(node.style)
}

fn has_radius(style: &ComputedStyle) -> bool {
    style
        .border_radius
        .iter()
        .flatten()
        .any(|r| r.px > 0.0 || r.percent > 0.0)
}

/// The `href` of `node` if it is an `<a>` that has one.
fn link_target(document: &Document, node: Option<NodeId>) -> Option<NodeId> {
    let node = node?;
    let element = document.element(node)?;
    (element.is_html(known::A) && element.attribute(known::HREF).is_some()).then_some(node)
}

fn opacity_of(style: &ComputedStyle) -> f32 {
    if style.opacity.is_nan() {
        1.0
    } else {
        style.opacity.clamp(0.0, 1.0)
    }
}

fn enter<'a>(
    document: &Document,
    parent: Option<&Node<'a>>,
    id: FragmentId,
    fragment: &'a Fragment,
    style: &'a ComputedStyle,
    origin: Point,
) -> Node<'a> {
    let flow = flow_of(fragment, style);
    let is_box = matches!(fragment.kind, FragmentKind::Box { .. });
    let (opacity, decoration, link) = parent.map_or((1.0, Decoration::default(), None), |p| {
        (p.opacity, p.decoration, p.link)
    });
    // A text fragment's style is its parent's, so only boxes contribute their
    // own opacity and decorations; counting the text's would count them twice.
    let boundary = matches!(flow, Flow::Float | Flow::AtomicInline);
    let (opacity, decoration, link) = if is_box {
        let inherited = if boundary {
            Decoration::default()
        } else {
            decoration
        };
        (
            opacity * opacity_of(style),
            inherited.declared_by(style),
            link_target(document, fragment.node).or(link),
        )
    } else {
        (opacity, decoration, link)
    };
    Node {
        id,
        fragment,
        style,
        origin,
        end: 0,
        flow,
        clipped: false,
        positioned: is_box && flow != Flow::Hidden && style.position != Position::Static,
        opacity,
        decoration,
        link,
        extent: Extent(None),
    }
}

/// Fills in what is only known once a subtree is done: its end and whether
/// it needs its clip.
fn leave(node: &mut Node<'_>, index: usize, next: usize) {
    node.end = next;
    if !clips_content(node) || next == index + 1 {
        return;
    }
    let edges = node.edges().border;
    let inside = Rect {
        x: node.origin.x + edges.left,
        y: node.origin.y + edges.top,
        width: (node.fragment.size.width - edges.left - edges.right).max(0.0),
        height: (node.fragment.size.height - edges.top - edges.bottom).max(0.0),
    };
    node.clipped = has_radius(node.style) || node.extent.exceeds(inside);
}

fn collect<'a>(
    document: &Document,
    styles: &'a Styles,
    fragments: &'a FragmentTree,
) -> Vec<Node<'a>> {
    let mut nodes: Vec<Node<'a>> = Vec::with_capacity(fragments.len());
    // The index of each open fragment's node (`None` for one that was not
    // recorded, so that every `Leave` still has its `Enter`).
    let mut open: Vec<Option<usize>> = Vec::new();
    for visit in super::relative::walk(fragments, styles) {
        match visit {
            Visit::Enter(id, origin) => {
                let Some(fragment) = fragments.get(id) else {
                    open.push(None);
                    continue;
                };
                let origin = Point {
                    x: clamp_px(origin.x),
                    y: clamp_px(origin.y),
                };
                let parent = open
                    .last()
                    .copied()
                    .flatten()
                    .and_then(|index| nodes.get(index));
                let style = styles.get(fragment.style);
                let node = enter(document, parent, id, fragment, style, origin);
                open.push(Some(nodes.len()));
                nodes.push(node);
            }
            Visit::Leave(_) => {
                let Some(Some(index)) = open.pop() else {
                    continue;
                };
                let next = nodes.len();
                let Some(node) = nodes.get_mut(index) else {
                    continue;
                };
                leave(node, index, next);
                // A clipping box shows only its own rectangle to the boxes
                // around it: what overflows it is cut off.
                let own = Extent::of(node.border_rect());
                let shown = if clips_content(node) {
                    own
                } else {
                    own.union(node.extent)
                };
                let parent = open.last().copied().flatten();
                if let Some(parent) = parent.and_then(|index| nodes.get_mut(index)) {
                    parent.extent = parent.extent.union(shown);
                }
            }
        }
    }
    nodes
}
