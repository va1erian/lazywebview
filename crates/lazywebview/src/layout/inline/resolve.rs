//! What one layout of a container's lines resolves for each item before
//! breaking them: inline boxes' edges against the containing width, and
//! atomic inlines, inside list markers and floats laid out.

use super::Prepared;
use super::items::ItemKind;
use crate::geom::{Edges, Size};
use crate::layout::block::sizing;
use crate::layout::context::{Baselines, Laid, LayoutContext, Sizing, Space};
use crate::layout::fragment::BoxEdges;
use crate::layout::list::marker;
use crate::layout::tree::{BoxId, BoxKind};
use crate::limits::clamp_px;
use crate::style::ComputedStyle;

/// Per item, what this layout resolved.
pub struct Resolved {
    /// See [`wrap::Context::widths`](super::wrap::Context).
    pub widths: Vec<f32>,
    /// An inline box's used edges, on its `Open` item.
    pub edges: Vec<BoxEdges>,
    /// An atomic inline's, inside marker's or float's layout.
    pub atoms: Vec<Option<Laid>>,
}

/// Resolves every item of `prepared` in a container `base` px wide whose
/// percentage heights resolve against `containing_height`.
pub fn resolve(
    cx: &mut LayoutContext<'_>,
    prepared: &Prepared,
    base: f32,
    containing_height: Option<f32>,
) -> Resolved {
    let count = prepared.items.items.len();
    let mut resolved = Resolved {
        widths: vec![0.0; count],
        edges: vec![BoxEdges::default(); count],
        atoms: vec![None; count],
    };
    let styles = cx.styles;
    for (index, item) in prepared.items.items.iter().enumerate() {
        let style = styles.get(item.style);
        let (width, edges, atom) = match item.kind {
            ItemKind::Open | ItemKind::Close => {
                let edges = inline_edges(style, base);
                let width = if item.kind == ItemKind::Open {
                    edges.margin.left + edges.border.left + edges.padding.left
                } else {
                    edges.margin.right + edges.border.right + edges.padding.right
                };
                (clamp_px(width), edges, None)
            }
            ItemKind::Atomic | ItemKind::Float => {
                let laid = match inside_marker(cx, item.layout_box) {
                    Some(laid) => laid,
                    None => cx.layout(
                        item.layout_box,
                        Space {
                            containing_width: base,
                            available_width: base,
                            containing_height,
                            sizing: Sizing::FitContent,
                        },
                    ),
                };
                let width = clamp_px(laid.margin.left + laid.size.width + laid.margin.right);
                (width, BoxEdges::default(), Some(laid))
            }
            _ => (0.0, BoxEdges::default(), None),
        };
        if let Some(slot) = resolved.widths.get_mut(index) {
            *slot = width;
        }
        if let Some(slot) = resolved.edges.get_mut(index) {
            *slot = edges;
        }
        if let Some(slot) = resolved.atoms.get_mut(index) {
            *slot = atom;
        }
    }
    resolved
}

/// An inside list marker laid out as an atomic inline: its fragment where
/// [`marker::layout`] puts it in the room it takes, which its margins
/// fill. `None` for any other box.
fn inside_marker(cx: &mut LayoutContext<'_>, id: BoxId) -> Option<Laid> {
    if !matches!(cx.boxes.get(id)?.kind, BoxKind::Marker(_)) {
        return None;
    }
    let laid = marker::layout(cx, id)?;
    Some(Laid {
        fragment: laid.fragment,
        size: Size {
            width: laid.width,
            height: laid.height,
        },
        margin: Edges {
            left: laid.x,
            right: clamp_px(laid.advance - laid.x - laid.width),
            ..Edges::default()
        },
        baselines: Some(Baselines {
            first: laid.baseline,
            last: laid.baseline,
        }),
    })
}

/// An inline box's margins, borders and paddings, percentages of `base`.
fn inline_edges(style: &ComputedStyle, base: f32) -> BoxEdges {
    let margin = |m| sizing::length_or_zero(m, base);
    BoxEdges {
        margin: Edges {
            top: margin(style.margin.top),
            right: margin(style.margin.right),
            bottom: margin(style.margin.bottom),
            left: margin(style.margin.left),
        },
        border: sizing::border(style),
        padding: sizing::padding(style, base),
    }
}
