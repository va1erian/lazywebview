//! Anonymous block boxes (CSS 2.1 §9.2.1.1): a block container's children
//! become all block-level or all inline-level.
//!
//! A container with no block-level child holds an inline formatting
//! context ([`LayoutBox::inline_content`]). One with both wraps each run of
//! non-block children that holds inline-level content in an anonymous
//! block. Floats join the run around them; a run of floats alone, and an
//! outside list marker, stay block children (block layout places floats,
//! `list.rs` the marker).
//!
//! [`LayoutBox::inline_content`]: crate::layout::tree::LayoutBox

use crate::layout::tree::{BoxId, BoxKind, BoxTree, LayoutBox};
use crate::style::{Display, Float, ListStylePosition, Styles};

/// How a child takes part in its container's content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    Inline,
    Block,
    /// A float: it goes where the content around it goes.
    Float,
    /// An outside marker: it stays a child of its list item.
    Marker,
}

/// Wraps inline runs among blocks, in every block container of `tree`.
/// Costs the number of boxes: each child is classified once and moved at
/// most once.
pub fn wrap_inline_runs(tree: &mut BoxTree, styles: &mut Styles) {
    let mut children = Vec::new();
    // Anonymous blocks pushed by this loop already have their flag set.
    for index in 0..tree.len() {
        let id = BoxId(u32::try_from(index).unwrap_or(u32::MAX));
        let Some(container) = tree.get(id) else {
            continue;
        };
        if !matches!(
            container.kind,
            BoxKind::Block | BoxKind::TableCell | BoxKind::TableCaption
        ) {
            continue;
        }
        let style = container.style;
        children.clear();
        children.extend(
            tree.children(id)
                .map(|child| (child, level(tree, styles, child))),
        );
        let has = |wanted| children.iter().any(|&(_, level)| level == wanted);
        let (inline, block) = (has(Level::Inline), has(Level::Block));
        if !block {
            if let Some(container) = tree.get_mut(id) {
                container.inline_content = inline;
            }
            continue;
        }
        if inline {
            wrap_runs(tree, styles, id, style, &children);
        }
    }
}

/// Wraps each maximal run of inline and float children that holds an
/// inline one.
fn wrap_runs(
    tree: &mut BoxTree,
    styles: &mut Styles,
    container: BoxId,
    style: crate::style::StyleId,
    children: &[(BoxId, Level)],
) {
    let mut run: Option<(BoxId, BoxId, bool)> = None;
    // One style serves every anonymous block of this container.
    let mut anonymous = None;
    for &(child, level) in children {
        match level {
            Level::Inline | Level::Float => {
                let inline = level == Level::Inline;
                run = Some(match run {
                    Some((first, _, any)) => (first, child, any || inline),
                    None => (child, child, inline),
                });
            }
            Level::Block | Level::Marker => {
                wrap(tree, styles, container, style, &mut anonymous, run.take());
            }
        }
    }
    wrap(tree, styles, container, style, &mut anonymous, run);
}

fn wrap(
    tree: &mut BoxTree,
    styles: &mut Styles,
    container: BoxId,
    style: crate::style::StyleId,
    anonymous_style: &mut Option<crate::style::StyleId>,
    run: Option<(BoxId, BoxId, bool)>,
) {
    let Some((first, last, true)) = run else {
        return;
    };
    let anonymous_style =
        *anonymous_style.get_or_insert_with(|| styles.anonymous(style, Display::Block));
    let mut anonymous = LayoutBox::new(BoxKind::Block, None, anonymous_style);
    anonymous.inline_content = true;
    let anonymous = tree.push(anonymous);
    tree.wrap(container, first, last, anonymous);
}

fn level(tree: &BoxTree, styles: &Styles, child: BoxId) -> Level {
    let Some(child) = tree.get(child) else {
        return Level::Marker;
    };
    let style = styles.get(child.style);
    match child.kind {
        BoxKind::Marker(_) if style.inherited.list_style_position == ListStylePosition::Inside => {
            Level::Inline
        }
        BoxKind::Marker(_) => Level::Marker,
        // Before the float test: a text box has its parent's style, so the
        // text of a float would otherwise float too.
        BoxKind::Text => Level::Inline,
        _ if style.float != Float::None => Level::Float,
        BoxKind::Inline | BoxKind::LineBreak => Level::Inline,
        BoxKind::Block | BoxKind::Table | BoxKind::Replaced if style.display.is_inline_level() => {
            Level::Inline
        }
        _ => Level::Block,
    }
}
