//! The collapsed edges as paint draws them: one rectangle per winning
//! edge segment, at the winner's full width, centred on its grid line
//! (the cells' boxes meet on the grid lines, see the module's header).

use super::Parts;
use super::edge::Edge;
use crate::geom::{Color, Rect};
use crate::style::LineStyle;

/// One edge segment between two slots (or a slot and the table's edge).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Segment {
    pub rect: Rect,
    pub horizontal: bool,
    pub line: LineStyle,
    pub color: Color,
}

/// The visible segments of `parts`' grid, whose column `c` runs from
/// `xs[c]` to `xs[c + 1]` and row `r` from `ys[r]` to `ys[r + 1]`.
/// A horizontal segment reaches half the width of the verticals it meets
/// past each end, so a corner is filled.
/// The thickest segments come last, so at a joint the wider edge is on top
/// (probed on `table-collapse-cellspacing`: a 10 px grey edge cuts a 6 px
/// red one short); of equal ones, a horizontal's colour wins.
pub(crate) fn segments(parts: &Parts<'_>, xs: &[f32], ys: &[f32]) -> Vec<Segment> {
    let rows = ys.len().saturating_sub(1);
    let columns = xs.len().saturating_sub(1);
    let vertical: Vec<Option<Edge>> = (0..rows)
        .flat_map(|row| (0..=columns).map(move |column| (row, column)))
        .map(|(row, column)| parts.vertical(row, column).filter(|e| e.drawn().is_some()))
        .collect();
    let horizontal: Vec<Option<Edge>> = (0..=rows)
        .flat_map(|row| (0..columns).map(move |column| (row, column)))
        .map(|(row, column)| {
            parts
                .horizontal(row, column)
                .filter(|e| e.drawn().is_some())
        })
        .collect();
    let width = |edges: &[Option<Edge>], index: Option<usize>| {
        index
            .and_then(|i| edges.get(i))
            .copied()
            .flatten()
            .map_or(0.0, Edge::width)
    };
    // The vertical edges of line `column` in rows `row - 1` and `row`, and
    // the horizontal edges of row line `row` in columns `column - 1` and
    // `column`: the widest of the pair.
    let across = |row: usize, column: usize| {
        let at = |r: Option<usize>| width(&vertical, r.map(|r| r * (columns + 1) + column));
        at(row.checked_sub(1)).max(at(Some(row))) / 2.0
    };
    let down = |row: usize, column: usize| {
        let at = |c: Option<usize>| {
            width(
                &horizontal,
                c.filter(|&c| c < columns).map(|c| row * columns + c),
            )
        };
        at(column.checked_sub(1)).max(at(Some(column))) / 2.0
    };
    let mut out = Vec::new();
    for (index, edge) in vertical.iter().enumerate() {
        let (row, column) = (index / (columns + 1), index % (columns + 1));
        let (Some(edge), Some(&x), Some(&top), Some(&bottom)) =
            (edge, xs.get(column), ys.get(row), ys.get(row + 1))
        else {
            continue;
        };
        let (Some((line, color)), edge_width) = (edge.drawn(), edge.width()) else {
            continue;
        };
        // A vertical edge continues into the next row's; only at the
        // table's top and bottom does it have to cover the joint itself
        // (`table-collapse-part-borders`: a 3 px column border over the
        // table's 2 px bottom edge; where the edge above is hidden, Chrome
        // does not reach up).
        let before = if row == 0 { down(row, column) } else { 0.0 };
        let after = if row + 1 == rows {
            down(row + 1, column)
        } else {
            0.0
        };
        out.push(Segment {
            rect: Rect {
                x: x - edge_width / 2.0,
                y: top - before,
                width: edge_width,
                height: bottom - top + before + after,
            },
            horizontal: false,
            line,
            color,
        });
    }
    for (index, edge) in horizontal.iter().enumerate() {
        let (row, column) = (index / columns.max(1), index % columns.max(1));
        let (Some(edge), Some(&left), Some(&right), Some(&y)) =
            (edge, xs.get(column), xs.get(column + 1), ys.get(row))
        else {
            continue;
        };
        let (Some((line, color)), edge_width) = (edge.drawn(), edge.width()) else {
            continue;
        };
        let (before, after) = (across(row, column), across(row, column + 1));
        out.push(Segment {
            rect: Rect {
                x: left - before,
                y: y - edge_width / 2.0,
                width: right - left + before + after,
                height: edge_width,
            },
            horizontal: true,
            line,
            color,
        });
    }
    out.sort_by(|a, b| thickness(a).total_cmp(&thickness(b)));
    out
}

fn thickness(segment: &Segment) -> f32 {
    if segment.horizontal {
        segment.rect.height
    } else {
        segment.rect.width
    }
}
