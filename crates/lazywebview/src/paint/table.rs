//! Table painting order (CSS 2.1 §17.5.1): the table's background, then
//! those of its column groups, columns, row groups, rows and cells, each
//! layer over the one before; then, in a collapsed table, the borders.
//! Walking the tree would paint a row's cells before the next row's
//! background, which a cell that spans rows must not be painted under.

use super::collapsed;
use super::own::{decorate, is_table_part};
use super::painter::Painter;
use super::scene::{Node, Scene};
use crate::dom::NodeData;
use crate::style::{BorderCollapse, Display, EmptyCells, WhiteSpace};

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

/// Whether `empty-cells: hide` keeps the cell `node` from drawing its
/// background and border: a cell with nothing to show in a table with
/// separated borders (CSS 2.1 §17.6.1.1). Chrome counts an element as
/// something, even an empty `span` or a `div` (`paint-empty-cells-hide`),
/// and text unless it is white space that collapses.
pub(super) fn is_hidden_empty_cell(scene: &Scene<'_>, node: &Node<'_>) -> bool {
    let inherited = &node.style.inherited;
    node.style.display == Display::TableCell
        && inherited.empty_cells == EmptyCells::Hide
        && inherited.border_collapse == BorderCollapse::Separate
        && node.fragment.node.is_some_and(|cell| {
            scene
                .document
                .children(cell)
                .all(|child| !has_content(scene, child, inherited.white_space))
        })
}

fn has_content(scene: &Scene<'_>, child: crate::dom::NodeId, white_space: WhiteSpace) -> bool {
    match scene.document.node(child).map(|node| &node.data) {
        Some(NodeData::Element(_)) => scene
            .styles
            .of(child)
            .is_none_or(|style| scene.styles.get(style).display != Display::None),
        Some(NodeData::Text(text)) => {
            let preserved = match white_space {
                WhiteSpace::Pre | WhiteSpace::PreWrap | WhiteSpace::BreakSpaces => true,
                WhiteSpace::PreLine => text.contains('\n'),
                WhiteSpace::Normal | WhiteSpace::Nowrap => false,
            };
            preserved || text.chars().any(|c| !c.is_ascii_whitespace())
        }
        _ => false,
    }
}
