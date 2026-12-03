//! Table painting order (CSS 2.1 §17.5.1): the table's background, then
//! those of its column groups, columns, row groups, rows and cells, each
//! layer over the one before. Walking the tree would paint a row's cells
//! before the next row's background, which a cell that spans rows must not
//! be painted under.

use super::own::{decorate, is_table_part};
use super::painter::Painter;
use crate::style::Display;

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

/// Paints the parts of the table at node `table`, one layer at a time.
///
/// It looks only at the table's own structure: the content of a cell, a
/// caption, or another table inside a cell is skipped here and painted when
/// the walk gets there.
pub(super) fn paint_layers(painter: &mut Painter<'_>, table: usize) {
    let scene = painter.scene;
    let Some(end) = scene.node(table).map(|node| node.end) else {
        return;
    };
    for layer in LAYERS {
        let mut index = table + 1;
        while index < end {
            let Some(part) = scene.node(index) else {
                break;
            };
            if !is_table_part(part.style.display) {
                index = part.end.max(index + 1);
                continue;
            }
            if layer.contains(&part.style.display) {
                decorate(painter, index);
            }
            // Cells hold content, not structure.
            index = if part.style.display == Display::TableCell {
                part.end.max(index + 1)
            } else {
                index + 1
            };
        }
    }
}
