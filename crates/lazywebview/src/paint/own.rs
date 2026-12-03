//! A box's own decoration: its background and its border.

use super::background::{self, Area};
use super::border;
use super::geometry::BoxGeometry;
use super::painter::Painter;
use super::table;
use crate::style::Display;
use crate::style::Visibility;

/// Whether `display` is a part of a table that the table paints, in layers
/// (CSS 2.1 §17.5.1), rather than where the walk meets it.
pub(super) fn is_table_part(display: Display) -> bool {
    matches!(
        display,
        Display::TableRowGroup
            | Display::TableHeaderGroup
            | Display::TableFooterGroup
            | Display::TableRow
            | Display::TableColumnGroup
            | Display::TableColumn
            | Display::TableCell
    )
}

/// Paints node `index`'s own decoration, unless it is a table part (its
/// table does that). A table paints its parts' decoration right after its
/// own.
pub(super) fn paint(painter: &mut Painter<'_>, index: usize) {
    let Some(node) = painter.scene.node(index) else {
        return;
    };
    if !node.is_box() || is_table_part(node.style.display) {
        return;
    }
    decorate(painter, index);
    if matches!(node.style.display, Display::Table | Display::InlineTable) {
        table::paint_layers(painter, index);
    }
}

/// The background and border of node `index`, whatever it is.
pub(super) fn decorate(painter: &mut Painter<'_>, index: usize) {
    let scene = painter.scene;
    let Some(node) = scene.node(index) else {
        return;
    };
    if node.style.inherited.visibility != Visibility::Visible {
        return;
    }
    let geometry = BoxGeometry::of(node);
    // The canvas has this box's background already.
    if scene.canvas_source != Some(index) {
        let area = Area {
            positioned: geometry.padding,
            painted: geometry.border,
            radii: geometry.radii,
        };
        background::paint(painter, node.style, area, node.opacity);
    }
    border::paint(painter, index, &geometry);
}
