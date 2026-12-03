//! Test-only cell content, until block and inline layout exist: what a
//! cell holds is described here, and the hooks in `cell.rs` answer from
//! it instead of asking the layout context. It does what block layout will
//! do for such content — border and padding from the cell's style around
//! lines of fixed-pitch words (the harness's fixed mode: every character
//! 1em, ascent 0.8em, descent 0.2em), or a nested table laid out through
//! the context — and counts how often each cell is laid out.

use std::collections::HashMap;

use crate::geom::{Edges, Point, Size};
use crate::host::FontId;
use crate::layout::context::{Baselines, IntrinsicWidths, Laid, LayoutContext, Sizing, Space};
use crate::layout::fragment::{BoxEdges, Child, FragmentKind};
use crate::layout::tree::BoxId;
use crate::style::computed::LengthAuto;
use crate::style::{ComputedStyle, StyleId};

/// A piece of a line: a word of `chars` characters at `size` px, or a
/// forced break.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Piece {
    Word { chars: u32, size: f32 },
    Break,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StandIn {
    /// Words separated by one space of the preceding word's size.
    Text(Vec<Piece>),
    /// Content of a fixed size whatever its width (inline-blocks, blocks).
    Fixed {
        min: f32,
        max: f32,
        height: f32,
        baseline: Option<f32>,
    },
    /// Nothing but a table, laid out as block layout lays out a block-level
    /// table child: through the context, in the cell's content box.
    Table(BoxId),
    /// An empty block `percent`% of the cell's content-box height when the
    /// cell has a definite one (its second layout), then `text`.
    Below { percent: f32, text: Vec<Piece> },
}

#[derive(Debug, Default)]
pub struct StandIns {
    pub content: HashMap<BoxId, StandIn>,
    pub layouts: HashMap<BoxId, usize>,
}

fn style<'a>(cx: &LayoutContext<'a>, id: BoxId) -> &'a ComputedStyle {
    let styles = cx.styles;
    cx.boxes
        .get(id)
        .map_or(&ComputedStyle::INITIAL, |b| styles.get(b.style))
}

/// Border plus padding, percentages of `base`.
fn frame(style: &ComputedStyle, base: f32) -> Edges<f32> {
    let b = style.border_width;
    let p = style.padding;
    Edges {
        top: b.top + p.top.resolve(base),
        right: b.right + p.right.resolve(base),
        bottom: b.bottom + p.bottom.resolve(base),
        left: b.left + p.left.resolve(base),
    }
}

fn word_width(chars: u32, size: f32) -> f32 {
    chars as f32 * size
}

pub fn intrinsic_widths(cx: &mut LayoutContext<'_>, id: BoxId) -> Option<IntrinsicWidths> {
    let content = cx.table_cache.stand_ins.content.get(&id)?.clone();
    let style = style(cx, id);
    let frame = frame(style, 0.0);
    let (min, max) = match content {
        StandIn::Text(pieces) | StandIn::Below { text: pieces, .. } => text_widths(&pieces),
        StandIn::Fixed { min, max, .. } => (min, max),
        StandIn::Table(table) => {
            let inner = cx.intrinsic_widths(table);
            match self::style(cx, table).width {
                LengthAuto::Length(w) if w.is_absolute() => {
                    let w = w.px.max(inner.min);
                    (w, w)
                }
                _ => (inner.min, inner.max),
            }
        }
    };
    Some(IntrinsicWidths {
        min: min + frame.left + frame.right,
        max: max + frame.left + frame.right,
    })
}

fn text_widths(pieces: &[Piece]) -> (f32, f32) {
    let mut min = 0.0_f32;
    let mut max = 0.0_f32;
    let mut line = 0.0_f32;
    let mut gap = 0.0;
    for piece in pieces {
        match *piece {
            Piece::Word { chars, size } => {
                let width = word_width(chars, size);
                min = min.max(width);
                line += gap + width;
                gap = size;
            }
            Piece::Break => {
                max = max.max(line);
                line = 0.0;
                gap = 0.0;
            }
        }
    }
    (min, max.max(line))
}

pub fn layout(cx: &mut LayoutContext<'_>, id: BoxId, space: Space) -> Option<Laid> {
    let content = cx.table_cache.stand_ins.content.get(&id)?.clone();
    *cx.table_cache.stand_ins.layouts.entry(id).or_insert(0) += 1;
    let style = style(cx, id);
    let frame = frame(style, space.containing_width);
    let width = match space.sizing {
        Sizing::Exact(width) => width,
        _ => space.available_width,
    };
    let inner = (width - frame.left - frame.right).max(0.0);
    let mut kids = Vec::new();
    let (height, baseline) = match content {
        StandIn::Text(pieces) => text_lines(cx, id, &pieces, inner, frame, &mut kids),
        StandIn::Fixed {
            height, baseline, ..
        } => (height, baseline),
        StandIn::Below { percent, text } => {
            let block = space.containing_height.map_or(0.0, |h| {
                (h - frame.top - frame.bottom).max(0.0) * percent / 100.0
            });
            let below = Edges {
                top: frame.top + block,
                ..frame
            };
            let (height, baseline) = text_lines(cx, id, &text, inner, below, &mut kids);
            (block + height, baseline.map(|b| b + block))
        }
        StandIn::Table(table) => {
            let laid = cx.layout(
                table,
                Space {
                    containing_width: inner,
                    available_width: inner,
                    containing_height: None,
                    sizing: Sizing::Stretch,
                },
            );
            kids.push(Child {
                offset: Point {
                    x: frame.left + laid.margin.left,
                    y: frame.top + laid.margin.top,
                },
                fragment: laid.fragment,
            });
            let height = laid.margin.top + laid.size.height + laid.margin.bottom;
            (height, laid.baselines.map(|b| b.first + laid.margin.top))
        }
    };
    let size = Size {
        width,
        height: height + frame.top + frame.bottom,
    };
    let edges = BoxEdges {
        margin: Edges::default(),
        border: style.border_width,
        padding: Edges {
            top: frame.top - style.border_width.top,
            right: frame.right - style.border_width.right,
            bottom: frame.bottom - style.border_width.bottom,
            left: frame.left - style.border_width.left,
        },
    };
    let node = cx.boxes.get(id).and_then(|b| b.node);
    let box_style = cx.boxes.get(id).map(|b| b.style).unwrap_or(StyleId(0));
    let fragment = cx.fragments.push(
        FragmentKind::Box {
            layout_box: id,
            edges,
        },
        node,
        box_style,
        size,
        &kids,
    );
    Some(Laid {
        fragment,
        size,
        margin: Edges::default(),
        baselines: baseline.map(|b| Baselines {
            first: b + frame.top,
            last: b + frame.top,
        }),
    })
}

/// Greedy line breaking of `pieces` into `width`; one text fragment per
/// word, placed on its line's baseline. Returns the content height and
/// first baseline.
fn text_lines(
    cx: &mut LayoutContext<'_>,
    id: BoxId,
    pieces: &[Piece],
    width: f32,
    frame: Edges<f32>,
    kids: &mut Vec<Child>,
) -> (f32, Option<f32>) {
    let strut = style(cx, id).inherited.font_size;
    let mut lines: Vec<Vec<(f32, f32, f32)>> = vec![Vec::new()];
    let mut line_width = 0.0;
    let mut gap = 0.0;
    for piece in pieces {
        let (chars, size) = match *piece {
            Piece::Word { chars, size } => (chars, size),
            Piece::Break => {
                lines.push(Vec::new());
                line_width = 0.0;
                gap = 0.0;
                continue;
            }
        };
        let word = word_width(chars, size);
        let fits = lines.last().is_none_or(Vec::is_empty) || line_width + gap + word <= width;
        if !fits {
            lines.push(Vec::new());
            line_width = 0.0;
            gap = 0.0;
        }
        let x = line_width + gap;
        if let Some(line) = lines.last_mut() {
            line.push((x, size, word));
        }
        line_width = x + word;
        gap = size;
    }
    if pieces.is_empty() {
        return (0.0, None);
    }
    let style_id = cx.boxes.get(id).map(|b| b.style).unwrap_or(StyleId(0));
    let mut top = 0.0;
    let mut first = None;
    for line in &lines {
        let ascent = line.iter().map(|w| w.1 * 0.8).fold(strut * 0.8, f32::max);
        let descent = line.iter().map(|w| w.1 * 0.2).fold(strut * 0.2, f32::max);
        first.get_or_insert(top + ascent);
        for &(x, size, word) in line {
            let fragment = cx.fragments.push(
                FragmentKind::Text {
                    text: 0..0,
                    font: FontId(0),
                    font_size: size,
                    baseline: size * 0.8,
                    justify: 0.0,
                },
                None,
                style_id,
                Size {
                    width: word,
                    height: size,
                },
                &[],
            );
            kids.push(Child {
                offset: Point {
                    x: frame.left + x,
                    y: frame.top + top + ascent - size * 0.8,
                },
                fragment,
            });
        }
        top += ascent + descent;
    }
    (top, first)
}
