//! `<img>`: the picture inside the content box, placed by `object-fit`.

use super::geometry::{BoxGeometry, fit_proportionally, is_square};
use super::painter::{Painter, alpha_of};
use crate::display_list::Item;
use crate::dom::known;
use crate::geom::{Radii, Rect, Size};
use crate::style::{ObjectFit, Visibility};

/// Paints the image of node `index` if it is an `<img>` with a `src`.
pub(super) fn paint(painter: &mut Painter<'_>, index: usize) {
    let scene = painter.scene;
    let Some(node) = scene.node(index) else {
        return;
    };
    let Some(element) = node.fragment.node.and_then(|id| scene.document.element(id)) else {
        return;
    };
    let Some(src) = element
        .is_html(known::IMG)
        .then(|| element.attribute(known::SRC))
        .flatten()
    else {
        return;
    };
    // An image that is not there yet (or never will be) is not drawn, and a
    // host draws nothing for an id it has no pixels for; the `alt` text
    // beside it is ordinary text.
    let depends = node
        .fragment
        .node
        .is_some_and(|id| scene.fragments.depends_on_image(id));
    let image = painter.list.image(src, depends);
    if node.style.inherited.visibility != Visibility::Visible {
        return;
    }
    let geometry = BoxGeometry::of(node);
    let alpha = alpha_of(node.opacity);
    let natural = match node.style.object_fit {
        ObjectFit::Fill => None,
        _ => painter.resources.natural_size(src),
    };
    let dest = fit(node.style.object_fit, geometry.content, natural);
    let rounded = !is_square(&geometry.content_radii);
    if dest == geometry.content {
        painter.push(Item::Image {
            image,
            dest,
            radii: geometry.content_radii,
            alpha,
        });
        return;
    }
    let inside = contains(geometry.content, dest);
    if inside && !rounded {
        painter.push(Item::Image {
            image,
            dest,
            radii: Radii::default(),
            alpha,
        });
        return;
    }
    let clip = painter.push(Item::PushClip {
        rect: geometry.content,
        radii: geometry.content_radii,
    });
    // An empty content box clips everything away.
    if clip.is_none() {
        return;
    }
    painter.push(Item::Image {
        image,
        dest,
        radii: Radii::default(),
        alpha,
    });
    painter.push(Item::PopClip);
}

/// Where the picture goes in `content` (CSS Images 3 §5.5), centred as
/// `object-position`'s initial value says. Without the natural size every
/// value but `fill` is unknowable, so the picture fills the box.
fn fit(fit: ObjectFit, content: Rect, natural: Option<Size>) -> Rect {
    let Some(natural) = natural.filter(|n| n.width > 0.0 && n.height > 0.0) else {
        return content;
    };
    let content_size = Size {
        width: content.width,
        height: content.height,
    };
    let size = match fit {
        ObjectFit::Fill => return content,
        ObjectFit::Contain => fit_proportionally(natural, content_size, false).unwrap_or(natural),
        ObjectFit::Cover => fit_proportionally(natural, content_size, true).unwrap_or(natural),
        ObjectFit::None => natural,
        ObjectFit::ScaleDown => {
            let contained = fit_proportionally(natural, content_size, false).unwrap_or(natural);
            if contained.width < natural.width {
                contained
            } else {
                natural
            }
        }
    };
    Rect {
        x: content.x + (content.width - size.width) / 2.0,
        y: content.y + (content.height - size.height) / 2.0,
        width: size.width,
        height: size.height,
    }
}

fn contains(outer: Rect, inner: Rect) -> bool {
    const EPSILON: f32 = 0.01;
    inner.x >= outer.x - EPSILON
        && inner.y >= outer.y - EPSILON
        && inner.x + inner.width <= outer.x + outer.width + EPSILON
        && inner.y + inner.height <= outer.y + outer.height + EPSILON
}
