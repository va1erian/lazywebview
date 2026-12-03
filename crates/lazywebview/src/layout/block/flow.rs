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
use super::sizing::{self, Frame};
use super::{children_containing_height, establishes_formatting_context, quirks_fill};
use crate::geom::{Point, Size};
use crate::layout::context::{Baselines, LayoutContext, Sizing, Space};
use crate::layout::float::{FloatContext, Room};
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
    /// The content width of its formatting context's root: where a float
    /// context's room ends when no float is in the way.
    pub root_width: f32,
    /// What percentage heights inside it resolve against.
    pub containing_height: Option<f32>,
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
        let (y, child_baselines) = match child_box.kind {
            // Outside markers are placed by `list.rs`; inline-level kinds
            // never reach a container of blocks (the builder wraps them).
            BoxKind::Marker(_)
            | BoxKind::Inline
            | BoxKind::Text
            | BoxKind::LineBreak
            | BoxKind::TableColumn
            | BoxKind::TableColumnGroup => continue,
            _ if style.float != Float::None => {
                float(cx, child, style, container, cursor, floats, kids);
                continue;
            }
            BoxKind::Block if !establishes_formatting_context(style) => {
                let at = clearance(cx, child, style, cursor, floats, container);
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
            kind => independent(cx, child, kind, style, container, cursor, floats, kids),
        };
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

fn top_margin(style: &ComputedStyle, container: &Container) -> f32 {
    sizing::length_or_zero(style.margin.top, container.frame.content_width())
}

/// Where a child with `clear` must start, if the floats push it below where
/// it would otherwise be (§9.5.2): its border-box top, in formatting-context
/// coordinates. `None` when it has no clearance.
fn clearance(
    cx: &LayoutContext<'_>,
    id: BoxId,
    style: &ComputedStyle,
    cursor: &Cursor,
    floats: &FloatContext,
    container: &Container,
) -> Option<f32> {
    if style.clear == Clear::None {
        return None;
    }
    let above = cursor.above();
    let base = container.frame.content_width();
    let own = Strut::of(top_margin(style, container)).join(leading_margins(cx, id, base));
    let hypothetical = above.resolved(above.strut.join(own));
    let cleared = floats.clear(style.clear, hypothetical);
    (cleared > hypothetical).then_some(cleared)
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
                !matches!(b.kind, BoxKind::Marker(_)) && styles.get(b.style).float == Float::None
            })
        });
        let Some((child, child_box)) = first.and_then(|c| Some((c, boxes.get(c)?))) else {
            break;
        };
        let child_style = styles.get(child_box.style);
        if child_style.clear != Clear::None {
            break;
        }
        strut = strut.join(Strut::of(sizing::length_or_zero(
            child_style.margin.top,
            base,
        )));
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
        root_width: parent.root_width,
        containing_height: children_containing_height(
            cx,
            id,
            style,
            parent.containing_height,
            extras,
            fill,
        ),
        frame,
    };
    let mut cursor = if origin.y == 0.0 {
        Cursor::open(above, frame.margin.top)
    } else {
        let top = above.strut.join(Strut::of(frame.margin.top));
        Cursor::closed(clamp_px(above.resolved(top) + origin.y), top)
    };
    let start = kids.len();
    let baselines = content(cx, &container, &mut cursor, floats, kids);
    let (height, placed) = finish(style, &container, parent.containing_height, &cursor, fill);
    let fragment = cx.fragments.push(
        FragmentKind::Box {
            layout_box: id,
            edges: frame.edges(),
        },
        node,
        style_id,
        Size {
            width: frame.width,
            height,
        },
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
    let own_bottom = Strut::of(frame.margin.bottom);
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
            height_of(clamp_px(content + cursor.pending().resolve())),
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
    let lines = Lines {
        container: container.id,
        width: container.frame.content_width(),
        origin: Point {
            x: container.x,
            y: cursor.position(),
        },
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

/// Lays out and places a child that establishes its own formatting context
/// (a table, an image, a cell, a block with `overflow` or `flow-root`):
/// its margins collapse with its siblings' but not with its children's, and
/// it is narrowed by the floats beside it. Returns its border-box top from
/// the content box and its baselines.
#[allow(clippy::too_many_arguments)]
fn independent(
    cx: &mut LayoutContext<'_>,
    id: BoxId,
    kind: BoxKind,
    style: &ComputedStyle,
    container: &Container,
    cursor: &mut Cursor,
    floats: &mut FloatContext,
    kids: &mut Vec<Child>,
) -> (f32, Option<Baselines>) {
    let width = container.frame.content_width();
    let cleared = clearance(cx, id, style, cursor, floats, container);
    let top = cleared.unwrap_or_else(|| {
        let above = cursor.above();
        above.resolved(above.strut.join(Strut::of(top_margin(style, container))))
    });
    let (shift, available) = beside_floats(container, floats.room(top, 0.0));
    let sizing = if kind == BoxKind::Table {
        Sizing::FitContent
    } else {
        Sizing::Stretch
    };
    let laid = cx.layout(
        id,
        Space {
            containing_width: width,
            available_width: available,
            containing_height: container.containing_height,
            sizing,
        },
    );
    let y = match cleared {
        Some(at) => cursor.place_cleared(at, laid.size.height, Strut::of(laid.margin.bottom)),
        None => cursor.place(Placed {
            top: cursor.pending().join(Strut::of(laid.margin.top)),
            height: laid.size.height,
            bottom: Strut::of(laid.margin.bottom),
            through: false,
        }),
    };
    let origin = container.frame.content_origin();
    kids.push(Child {
        offset: Point {
            x: clamp_px(origin.x + shift + laid.margin.left),
            y: clamp_px(origin.y + y),
        },
        fragment: laid.fragment,
    });
    (y, laid.baselines)
}

/// How far floats push a box that establishes a formatting context right
/// of the container's content-box left edge, and the width they leave it.
/// Where no float intrudes the room reaches the root's edge, which must not
/// narrow a container wider than the root.
fn beside_floats(container: &Container, room: Room) -> (f32, f32) {
    let width = container.frame.content_width();
    let left = if room.left > 0.0 {
        clamp_px(room.left - container.x).max(0.0).min(width)
    } else {
        0.0
    };
    let room_right = clamp_px(room.left + room.width);
    let right = if room_right < container.root_width {
        clamp_px(room_right - container.x).min(width)
    } else {
        width
    };
    (left, (right - left).max(0.0))
}

/// Lays out a float found among blocks and has the float context place it
/// where the next block would start. While the container's top margin is
/// still open that is a guess: a larger margin collapsing in later moves
/// the content down but not the float's record in the context (Chrome
/// defers placing such floats; left for C4 with the real float context).
fn float(
    cx: &mut LayoutContext<'_>,
    id: BoxId,
    style: &ComputedStyle,
    container: &Container,
    cursor: &Cursor,
    floats: &mut FloatContext,
    kids: &mut Vec<Child>,
) {
    let width = container.frame.content_width();
    let laid = cx.layout(
        id,
        Space {
            containing_width: width,
            available_width: width,
            containing_height: container.containing_height,
            sizing: Sizing::FitContent,
        },
    );
    let margin_box = Size {
        width: clamp_px(laid.size.width + laid.margin.left + laid.margin.right).max(0.0),
        height: clamp_px(laid.size.height + laid.margin.top + laid.margin.bottom).max(0.0),
    };
    let at = floats.place(style.float, margin_box, cursor.position());
    // `place` knows the root's edges, not the container's: keep the float
    // inside its containing block.
    let x = clamp_px(at.x - container.x)
        .min(width - margin_box.width)
        .max(0.0);
    let origin = container.frame.content_origin();
    kids.push(Child {
        offset: Point {
            x: clamp_px(origin.x + x + laid.margin.left),
            y: clamp_px(origin.y + at.y - cursor.content_top() + laid.margin.top),
        },
        fragment: laid.fragment,
    });
}
