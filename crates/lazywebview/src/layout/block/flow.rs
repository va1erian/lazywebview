//! A block container's content: its in-flow block children stacked with
//! their margins collapsed ([`collapse`](super::collapse)), or its line
//! boxes from `inline::layout`.
//!
//! In-flow blocks that do not establish a formatting context are laid out
//! here, recursively, because they share their parent's margin collapsing
//! and floats; the recursion is bounded by the box tree's depth
//! ([`MAX_BOX_DEPTH`](crate::limits::MAX_BOX_DEPTH)). Every other child
//! (tables, images, floats, blocks that establish a formatting context) is
//! laid out through [`LayoutContext::layout`] and only placed here.

use super::collapse::{Above, Cursor, Placed, Strut};
use super::containing;
use super::floats::{self, release};
use super::marker;
use super::positioned;
use super::sizing::{self, Frame};
use super::{
    children_containing_height, establishes_formatting_context, is_quirky_container, quirks_fill,
};
use crate::geom::{Point, Size};
use crate::layout::context::{Baselines, LayoutContext, Sizing, Space};
use crate::layout::float::FloatContext;
use crate::layout::fragment::{Child, FragmentId, FragmentKind};
use crate::layout::inline::{self, Lines};
use crate::layout::tree::{BoxId, BoxKind};
use crate::limits::clamp_px;
use crate::style::{Clear, ComputedStyle, Float, StyleId};

/// A block container whose content is being laid out.
pub(super) struct Container {
    pub id: BoxId,
    pub frame: Frame,
    /// Formatting-context x of its content box.
    pub x: f32,
    /// What percentage heights inside it resolve against.
    pub containing_height: Option<f32>,
    /// The body or a table cell in quirks mode, whose edges drop quirky
    /// margins ([`Strut`]).
    pub quirky: bool,
}

impl Container {
    /// The distance the margins below its last child make inside it.
    pub fn end(&self, pending: Strut) -> f32 {
        if self.quirky {
            pending.without_quirky().resolve()
        } else {
            pending.resolve()
        }
    }

    /// The formatting-context top-left of its border box, when its content
    /// box's top is at `content_top`.
    pub fn corner(&self, content_top: f32) -> Point {
        let origin = self.frame.content_origin();
        Point {
            x: clamp_px(self.x - origin.x),
            y: clamp_px(content_top - origin.y),
        }
    }
}

/// A container's first and last baselines, from its border-box top.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct BaselineSpan(Option<Baselines>);

impl BaselineSpan {
    fn add(&mut self, at: f32, child: Option<Baselines>) {
        let Some(child) = child else {
            return;
        };
        let first = clamp_px(at + child.first);
        let last = clamp_px(at + child.last);
        self.0 = Some(Baselines {
            first: self.0.map_or(first, |known| known.first),
            last,
        });
    }

    pub fn get(self) -> Option<Baselines> {
        self.0
    }
}

/// An in-flow block laid out, for its parent to place.
pub(super) struct Flowed {
    pub fragment: FragmentId,
    pub placed: Placed,
    pub margin_left: f32,
    pub baselines: Option<Baselines>,
}

/// Lays out `container`'s content, pushing links to its children (offsets
/// from its border box) onto `kids`.
pub(super) fn content(
    cx: &mut LayoutContext<'_>,
    container: &Container,
    cursor: &mut Cursor,
    floats: &mut FloatContext,
    kids: &mut Vec<Child>,
) -> Option<Baselines> {
    let inline_content = cx.boxes.get(container.id).is_some_and(|b| b.inline_content);
    if inline_content {
        return lines(cx, container, cursor, floats, kids);
    }
    let boxes = cx.boxes;
    let styles = cx.styles;
    let mut baselines = BaselineSpan::default();
    let origin = container.frame.content_origin();
    for child in boxes.children(container.id) {
        let Some(child_box) = boxes.get(child) else {
            continue;
        };
        let style = styles.get(child_box.style);
        let was_open = cursor.is_open();
        let (y, child_baselines) = match child_box.kind {
            // Outside markers are placed after the content (`marker.rs`);
            // inline-level kinds never reach a container of blocks (the
            // builder wraps them).
            BoxKind::Marker(_)
            | BoxKind::Inline
            | BoxKind::Text
            | BoxKind::LineBreak
            | BoxKind::TableColumn
            | BoxKind::TableColumnGroup => continue,
            _ if positioned::is_out_of_flow(style) => {
                positioned::anchor(cx, child, child_box.style, container, cursor, kids);
                continue;
            }
            _ if style.float != Float::None => {
                floats::float(cx, child, style, container, cursor, floats, kids);
                continue;
            }
            BoxKind::Block if !establishes_formatting_context(style) => {
                let at = floats::clearance(cx, child, style, cursor, floats, container, kids);
                let above = at.map_or_else(|| cursor.above(), cleared_above);
                let flowed = in_flow(cx, child, container, above, floats, kids);
                let y = match at {
                    Some(at) => {
                        cursor.place_cleared(at, flowed.placed.height, flowed.placed.bottom)
                    }
                    None => cursor.place(flowed.placed),
                };
                kids.push(Child {
                    offset: Point {
                        x: clamp_px(origin.x + flowed.margin_left),
                        y: clamp_px(origin.y + y),
                    },
                    fragment: flowed.fragment,
                });
                (y, flowed.baselines)
            }
            kind => floats::independent(cx, child, kind, style, container, cursor, floats, kids),
        };
        // Floats waiting for a top go where the child that resolved it
        // starts, or after a child that collapsed through, where it is.
        if !cursor.is_open() {
            let top = if was_open {
                cursor.content_top()
            } else {
                cursor.position()
            };
            release(floats, top, container.corner(cursor.content_top()), kids);
        }
        baselines.add(origin.y + y, child_baselines);
    }
    baselines.get()
}

/// The pending margins replaced by clearance: the child's border box
/// starts at the cleared position `at`.
fn cleared_above(at: f32) -> Above {
    Above {
        strut: Strut::default(),
        edge: at,
        pin: Some(at),
    }
}

/// The top margins that would collapse into `id`'s through its open top:
/// its first in-flow child's, that child's first child's, and so on, read
/// from styles without laying anything out. Percentages resolve against
/// `base`, an approximation below the first level; a first child that
/// would collapse through ends the walk early.
pub(super) fn leading_margins(cx: &LayoutContext<'_>, id: BoxId, base: f32) -> Strut {
    let (boxes, styles) = (cx.boxes, cx.styles);
    let mut strut = Strut::default();
    let mut parent = id;
    while let Some(parent_box) = boxes.get(parent) {
        let style = styles.get(parent_box.style);
        let open = sizing::border(style).top == 0.0 && sizing::padding(style, base).top == 0.0;
        let contained = parent_box.kind != BoxKind::Block || establishes_formatting_context(style);
        if parent_box.inline_content || !open || contained {
            break;
        }
        let first = boxes.children(parent).find(|&child| {
            boxes.get(child).is_some_and(|b| {
                let style = styles.get(b.style);
                !matches!(b.kind, BoxKind::Marker(_))
                    && style.float == Float::None
                    && !positioned::is_out_of_flow(style)
            })
        });
        let Some((child, child_box)) = first.and_then(|c| Some((c, boxes.get(c)?))) else {
            break;
        };
        let child_style = styles.get(child_box.style);
        if child_style.clear != Clear::None {
            break;
        }
        let margin = sizing::length_or_zero(child_style.margin.top, base);
        strut = strut.join(Strut::top(child_style, margin));
        parent = child;
    }
    strut
}

/// Lays out the in-flow block `id`, which does not establish a formatting
/// context, inside `parent`, with `above` pending over it.
pub(super) fn in_flow(
    cx: &mut LayoutContext<'_>,
    id: BoxId,
    parent: &Container,
    above: Above,
    floats: &mut FloatContext,
    kids: &mut Vec<Child>,
) -> Flowed {
    let width = parent.frame.content_width();
    let space = Space {
        containing_width: width,
        available_width: width,
        containing_height: parent.containing_height,
        sizing: Sizing::Stretch,
    };
    let frame = sizing::frame(cx, id, space);
    let styles = cx.styles;
    let (node, style_id) = cx
        .boxes
        .get(id)
        .map_or((None, StyleId(0)), |b| (b.node, b.style));
    let style = styles.get(style_id);
    let extras = frame.vertical_extras();
    let fill = quirks_fill(cx, id, parent.containing_height, &frame);
    let origin = frame.content_origin();
    let container = Container {
        id,
        x: clamp_px(parent.x + frame.margin.left + origin.x),
        containing_height: children_containing_height(
            cx,
            id,
            style,
            parent.containing_height,
            extras,
            fill,
        ),
        quirky: is_quirky_container(cx, id),
        frame,
    };
    let start = kids.len();
    let mut cursor = if origin.y == 0.0 {
        Cursor::open(above, Strut::top(style, frame.margin.top))
    } else {
        let top = above.strut.join(Strut::top(style, frame.margin.top));
        // Its border box is where the margins above resolve: the top of
        // the open containers around it.
        let border_top = above.resolved(top);
        release(
            floats,
            border_top,
            container.corner(border_top + origin.y),
            kids,
        );
        Cursor::closed(clamp_px(border_top + origin.y), top)
    };
    if container.quirky {
        cursor.start_quirky();
    }
    let baselines = content(cx, &container, &mut cursor, floats, kids);
    let baselines = marker::place(cx, &container, &mut cursor, floats, baselines, kids);
    let (height, placed) = finish(style, &container, parent.containing_height, &cursor, fill);
    if cursor.is_open() && !placed.through {
        // Its height resolved its top; one that collapses through leaves
        // its floats waiting for the margins below.
        let top = cursor.position();
        release(floats, top, container.corner(top), kids);
    }
    let size = Size {
        width: frame.width,
        height,
    };
    containing::resolve(cx, id, &frame, size, kids, start);
    let fragment = cx.fragments.push(
        FragmentKind::Box {
            layout_box: id,
            edges: frame.edges(),
        },
        node,
        style_id,
        size,
        kids.get(start..).unwrap_or(&[]),
    );
    kids.truncate(start);
    Flowed {
        fragment,
        placed,
        margin_left: frame.margin.left,
        baselines,
    }
}

/// An in-flow block's height and margins once its content is laid out:
/// whether its bottom margin collapses with its last child's, or with its
/// own top margin when nothing in it resolved one. `containing_height` is
/// what its own percentage heights resolve against.
fn finish(
    style: &ComputedStyle,
    container: &Container,
    containing_height: Option<f32>,
    cursor: &Cursor,
    fill: Option<f32>,
) -> (f32, Placed) {
    let frame = &container.frame;
    let extras = frame.vertical_extras();
    let height_of = |content: f32| {
        sizing::used_height(style, containing_height, extras, content).max(fill.unwrap_or(0.0))
    };
    let own_bottom = Strut::bottom(style, frame.margin.bottom);
    let bottom_closed = frame.border.bottom != 0.0 || frame.padding.bottom != 0.0;
    if cursor.is_open() {
        let height = height_of(0.0);
        let through = height <= 0.0 && !bottom_closed;
        let placed = Placed {
            top: cursor.top(),
            height,
            bottom: own_bottom,
            through,
        };
        return (height, placed);
    }
    let content = cursor.content_bottom();
    let open_height = height_of(content);
    let auto = sizing::definite_height(style, containing_height, extras).is_none();
    // Open only if nothing (min-height, the quirks fill) made it taller.
    let bottom_open = !bottom_closed && auto && open_height == clamp_px(content.max(0.0) + extras);
    let (height, bottom) = if bottom_open {
        (open_height, cursor.pending().join(own_bottom))
    } else {
        (
            height_of(clamp_px(content + container.end(cursor.pending()))),
            own_bottom,
        )
    };
    let placed = Placed {
        top: cursor.top(),
        height,
        bottom,
        through: false,
    };
    (height, placed)
}

/// Lays out an inline-content container's line boxes (C2's
/// `inline::layout`). Lines resolve the margins above them only if there is
/// one: a container of collapsed white space collapses through.
fn lines(
    cx: &mut LayoutContext<'_>,
    container: &Container,
    cursor: &mut Cursor,
    floats: &mut FloatContext,
    kids: &mut Vec<Child>,
) -> Option<Baselines> {
    let start = kids.len();
    // Floats waiting for the top go on the first line, if there is one;
    // with none, this content's own floats wait too.
    let hold =
        cursor.is_open() && !inline::has_line(cx, container.id, container.frame.content_width());
    if !hold {
        // Offsets from the content box, which the loop below moves.
        let top = cursor.position();
        let corner = Point {
            x: container.x,
            y: top,
        };
        release(floats, top, corner, kids);
    }
    let lines = Lines {
        container: container.id,
        width: container.frame.content_width(),
        origin: Point {
            x: container.x,
            y: cursor.position(),
        },
        containing_height: container.containing_height,
        hold,
        floats,
    };
    let laid = inline::layout(cx, lines, kids);
    let has_lines = laid.baselines.is_some() || laid.height > 0.0;
    let y = if has_lines {
        cursor.place(Placed {
            top: cursor.pending(),
            height: laid.height,
            bottom: Strut::default(),
            through: false,
        })
    } else {
        0.0
    };
    let origin = container.frame.content_origin();
    let dy = clamp_px(origin.y + y);
    for kid in kids.get_mut(start..).unwrap_or(&mut []) {
        kid.offset.x = clamp_px(kid.offset.x + origin.x);
        kid.offset.y = clamp_px(kid.offset.y + dy);
    }
    let mut baselines = BaselineSpan::default();
    baselines.add(dy, laid.baselines);
    baselines.get()
}
