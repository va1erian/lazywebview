//! A box's own decoration: its background and its border.

use super::background::{self, Area};
use super::border;
use super::geometry::BoxGeometry;
use super::painter::Painter;
use super::scene::Node;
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
/// table does that), then a table's parts.
pub(super) fn paint(painter: &mut Painter<'_>, index: usize) {
    paint_self(painter, index);
    paint_parts(painter, index);
}

/// The node's own background and border only.
pub(super) fn paint_self(painter: &mut Painter<'_>, index: usize) {
    let Some(node) = painter.scene.node(index) else {
        return;
    };
    if !node.is_box() || is_table_part(node.style.display) {
        return;
    }
    decorate(painter, index);
}

/// A table's parts, in layers over its own decoration. Split from
/// [`paint`] so that a clipping table can draw them inside its clip.
pub(super) fn paint_parts(painter: &mut Painter<'_>, index: usize) {
    let is_table = painter
        .scene
        .node(index)
        .is_some_and(|node| matches!(node.style.display, Display::Table | Display::InlineTable));
    if is_table {
        table::paint_layers(painter, index);
    }
}

/// Whether the box draws anything of its own: most blocks of a mail do not,
/// and need no geometry worked out.
fn has_decoration(node: &Node<'_>) -> bool {
    let border = node.edges().border;
    node.style.background_color.a > 0
        || node.style.background_image.is_some()
        || border.top > 0.0
        || border.right > 0.0
        || border.bottom > 0.0
        || border.left > 0.0
}

/// The background and border of node `index`, whatever it is.
pub(super) fn decorate(painter: &mut Painter<'_>, index: usize) {
    let scene = painter.scene;
    let Some(node) = scene.node(index) else {
        return;
    };
    if node.style.inherited.visibility != Visibility::Visible
        || !has_decoration(node)
        || table::is_hidden_empty_cell(scene, node)
    {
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
