//! Table painting order (CSS 2.1 §17.5.1): the table's background, then
//! those of its column groups, columns, row groups, rows and cells, each
//! layer over the one before; then, in a collapsed table, the borders.
//! Walking the tree would paint a row's cells before the next row's
//! background, which a cell that spans rows must not be painted under.

use super::collapsed;
use super::own::{decorate, is_table_part};
use super::painter::Painter;
use super::scene::{Node, Scene};
use crate::style::{BorderCollapse, Display};

/// The layers, bottom first; each names the parts it paints.
const LAYERS: [&[Display]; 5] = [
    &[Display::TableColumnGroup],
    &[Display::TableColumn],
    &[
        Display::TableRowGroup,
        Display::TableHeaderGroup,
        Display::TableFooterGroup,
    ],
    &[Display::TableRow],
    &[Display::TableCell],
];

/// The parts of the table at node `table` (with their node index), in
/// order. It looks only at the table's own structure: the content of a
/// cell, a caption, or another table inside a cell is skipped here and
/// painted when the walk gets there.
pub(super) fn parts<'a>(
    scene: &'a Scene<'a>,
    table: usize,
) -> impl Iterator<Item = (usize, &'a Node<'a>)> {
    let end = scene.node(table).map_or(0, |node| node.end);
    let mut index = table + 1;
    std::iter::from_fn(move || {
        while index < end {
            let at = index;
            let part = scene.node(at)?;
            if !is_table_part(part.style.display) {
                index = part.end.max(at + 1);
                continue;
            }
            // Cells hold content, not structure.
            index = if part.style.display == Display::TableCell {
                part.end.max(at + 1)
            } else {
                at + 1
            };
            return Some((at, part));
        }
        None
    })
}

/// Paints the parts of the table at node `table`, one layer at a time.
pub(super) fn paint_layers(painter: &mut Painter<'_>, table: usize) {
    let scene = painter.scene;
    for layer in LAYERS {
        for (index, part) in parts(scene, table) {
            if layer.contains(&part.style.display) {
                decorate(painter, index);
            }
        }
    }
    if collapses(scene, table) {
        collapsed::paint(painter, table);
    }
}

/// Whether node `index` is a table that has `border-collapse: collapse`
/// and cells: its borders, and its cells', are drawn by [`collapsed`],
/// not by the boxes.
pub(super) fn draws_collapsed_borders(scene: &Scene<'_>, index: usize) -> bool {
    let Some(node) = scene.node(index) else {
        return false;
    };
    node.style.inherited.border_collapse == BorderCollapse::Collapse
        && match node.style.display {
            Display::TableCell => true,
            Display::Table | Display::InlineTable => collapses(scene, index),
            _ => false,
        }
}

fn collapses(scene: &Scene<'_>, table: usize) -> bool {
    scene
        .node(table)
        .is_some_and(|node| node.style.inherited.border_collapse == BorderCollapse::Collapse)
        && parts(scene, table).any(|(_, part)| part.style.display == Display::TableCell)
}
