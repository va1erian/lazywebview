use super::*;
use crate::css::MediaEnvironment;
use crate::dom::Namespace;
use crate::layout::block::fixture::{Page, px, some};
use crate::style::cascade;

const MEDIA: MediaEnvironment = MediaEnvironment {
    width: 800.0,
    height: 800.0,
    color_scheme: crate::ColorScheme::Light,
};

fn tree_of(page: &Page) -> BoxTree {
    let mut styles = page.styles();
    build(&page.document, &mut styles)
}

/// The children of `id`: their kind, element and `inline_content`.
fn kids(tree: &BoxTree, id: BoxId) -> Vec<(BoxKind, Option<NodeId>, bool)> {
    tree.children(id)
        .filter_map(|child| tree.get(child))
        .map(|b| (b.kind, b.node, b.inline_content))
        .collect()
}

fn body_box(tree: &BoxTree, page: &Page) -> BoxId {
    crate::layout::block::fixture::box_of(tree, page.body)
}

#[test]
fn display_none_subtrees_get_no_boxes() {
    let document = crate::html::parse("");
    let mut styles = cascade(&document, &MEDIA);
    let tree = build(&document, &mut styles);
    let root = tree.root();
    assert!(root.is_some());
    let kids: Vec<_> = root.into_iter().flat_map(|r| tree.children(r)).collect();
    assert_eq!(kids.len(), 1, "head has no box, body has one");
    let body = kids.first().and_then(|&b| tree.get(b));
    assert_eq!(body.and_then(|b| b.node), document.html_child(known::BODY));
}

#[test]
fn noscript_gets_no_box() {
    let document = crate::html::parse("<p>a<noscript>b</noscript>c</p>");
    let mut styles = cascade(&document, &MEDIA);
    let tree = build(&document, &mut styles);
    let texts = (0..tree.len())
        .filter_map(|index| tree.get(BoxId(index as u32)))
        .filter(|b| b.kind == BoxKind::Text)
        .count();
    assert_eq!(texts, 2, "only a and c get a box");
}

#[test]
fn nesting_beyond_the_limit_gets_no_boxes() {
    let mut document = crate::html::parse("");
    let mut parent = document.html_child(known::BODY).unwrap_or(document.root());
    for _ in 0..MAX_BOX_DEPTH * 2 {
        let Some(div) = document.create_element(known::DIV, Namespace::Html, Vec::new()) else {
            break;
        };
        document.append(parent, div);
        parent = div;
    }
    let mut styles = cascade(&document, &MEDIA);
    let tree = build(&document, &mut styles);
    let mut depth = 0;
    let mut next = tree.root();
    while let Some(id) = next {
        depth += 1;
        next = tree.first_child(id);
    }
    assert_eq!(depth, MAX_BOX_DEPTH);
}

#[test]
fn inline_runs_among_blocks_get_anonymous_blocks() {
    let mut page = Page::new();
    let body = page.body;
    page.text(body, "\n  ");
    let div = page.element(body, known::DIV, |_| {});
    let text = page.text(div, "all inline");
    let span = page.element(body, known::SPAN, |_| {});
    page.text(span, "between");
    let float = page.element(body, known::DIV, |s| s.float = Float::Left);
    let last = page.element(body, known::P, |_| {});
    let lone_float = page.element(body, known::DIV, |s| s.float = Float::Right);
    let tree = tree_of(&page);
    let body_box = body_box(&tree, &page);
    assert!(!some(tree.get(body_box)).inline_content);
    assert_eq!(
        kids(&tree, body_box),
        [
            (BoxKind::Block, None, true),
            (BoxKind::Block, Some(div), true),
            (BoxKind::Block, None, true),
            (BoxKind::Block, Some(last), false),
            (BoxKind::Block, Some(lone_float), false),
        ]
    );
    let div_box = crate::layout::block::fixture::box_of(&tree, div);
    assert_eq!(kids(&tree, div_box), [(BoxKind::Text, Some(text), false)]);
    let run = some(tree.children(body_box).nth(2));
    let run: Vec<_> = kids(&tree, run)
        .into_iter()
        .map(|(_, node, _)| node)
        .collect();
    assert_eq!(run, [Some(span), Some(float)], "the float joins the run");
}

/// A text node answers its parent's style, `float` included: the text of
/// a float is still the float's inline content (`block-float`).
#[test]
fn the_text_of_a_float_is_its_inline_content() {
    let mut page = Page::new();
    let float = page.element(page.body, known::DIV, |s| s.float = Float::Left);
    let text = page.text(float, "L");
    let tree = tree_of(&page);
    let float_box = crate::layout::block::fixture::box_of(&tree, float);
    assert!(some(tree.get(float_box)).inline_content);
    assert_eq!(kids(&tree, float_box), [(BoxKind::Text, Some(text), false)]);
}

#[test]
fn a_block_inside_an_inline_splits_it() {
    let mut page = Page::new();
    let body = page.body;
    let outer = page.element(body, known::SPAN, |_| {});
    let inner = page.element(outer, known::B, |_| {});
    page.text(inner, "before");
    let block = page.element(inner, known::DIV, |_| {});
    page.text(block, "inside");
    page.text(inner, "after");
    page.text(outer, "tail");
    let tree = tree_of(&page);
    let body_box = body_box(&tree, &page);
    let children: Vec<BoxId> = tree.children(body_box).collect();
    assert_eq!(
        kids(&tree, body_box),
        [
            (BoxKind::Block, None, true),
            (BoxKind::Block, Some(outer), false),
            (BoxKind::Block, None, true),
        ]
    );
    // The block sits in a wrapper per inline it left, outermost first.
    let outer_wrapper = some(children.get(1).copied());
    assert_eq!(
        kids(&tree, outer_wrapper),
        [(BoxKind::Block, Some(inner), false)]
    );
    let inner_wrapper = some(tree.first_child(outer_wrapper));
    assert_eq!(
        kids(&tree, inner_wrapper),
        [(BoxKind::Block, Some(block), true)]
    );
    let after = some(children.get(2).copied());
    let continued = some(tree.first_child(after));
    assert_eq!(some(tree.get(continued)).node, Some(outer));
    assert_eq!(
        kids(&tree, continued),
        [
            (BoxKind::Inline, Some(inner), false),
            (BoxKind::Text, page.document.last_child(outer), false),
        ]
    );
}

#[test]
fn blocks_in_a_row_share_their_wrapper_and_empty_inlines_end_after_them() {
    let mut page = Page::new();
    let body = page.body;
    let outer = page.element(body, known::B, |_| {});
    let inner = page.element(outer, known::A, |_| {});
    let first = page.element(inner, known::DIV, |_| {});
    let second = page.element(inner, known::DIV, |_| {});
    let tree = tree_of(&page);
    let mut styles = page.styles();
    let body_box = body_box(&tree, &page);
    // Neither inline had content before the first block: no piece before
    // it. Both end, empty, after the blocks (`inline-box-around-empty-block`).
    assert_eq!(
        kids(&tree, body_box),
        [
            (BoxKind::Block, Some(outer), false),
            (BoxKind::Block, None, true),
        ]
    );
    let after = some(tree.children(body_box).nth(1));
    let continued = some(tree.first_child(after));
    assert_eq!(some(tree.get(continued)).node, Some(outer));
    assert_eq!(
        kids(&tree, continued),
        [(BoxKind::Inline, Some(inner), false)]
    );
    let outer_wrapper = some(tree.first_child(body_box));
    let inner_wrapper = some(tree.first_child(outer_wrapper));
    assert_eq!(
        kids(&tree, inner_wrapper),
        [
            (BoxKind::Block, Some(first), false),
            (BoxKind::Block, Some(second), false),
        ]
    );
    let tree = build(&page.document, &mut styles);
    let wrapper_style = styles.get(some(tree.get(inner_wrapper)).style);
    assert_eq!(wrapper_style.display, Display::Block);
    assert_ne!(Some(some(tree.get(inner_wrapper)).style), styles.of(inner));
}

#[test]
fn images_are_replaced_whatever_their_display() {
    let mut page = Page::new();
    let body = page.body;
    let inline = page.element(body, known::IMG, |_| {});
    let block = page.element(body, known::IMG, |s| s.display = Display::Block);
    let tree = tree_of(&page);
    let body_box = body_box(&tree, &page);
    assert_eq!(
        kids(&tree, body_box),
        [
            (BoxKind::Block, None, true),
            (BoxKind::Replaced, Some(block), false),
        ]
    );
    let anonymous = some(tree.first_child(body_box));
    assert_eq!(
        kids(&tree, anonymous),
        [(BoxKind::Replaced, Some(inline), false)]
    );
}

#[test]
fn list_items_get_a_marker_with_their_ordinal() {
    let mut page = Page::new();
    let body = page.body;
    let list = page.element(body, known::OL, |_| {});
    let item = page.element(list, known::LI, |s| {
        s.height = px(16.0);
        s.inherited.list_style_type = crate::style::keywords::ListStyleType::Decimal;
    });
    page.text(item, "one");
    let tree = tree_of(&page);
    let item_box = crate::layout::block::fixture::box_of(&tree, item);
    let markers: Vec<&str> = tree
        .children(item_box)
        .filter_map(|child| match some(tree.get(child)).kind {
            BoxKind::Marker(text) => Some(tree.marker_text(text)),
            _ => None,
        })
        .collect();
    assert_eq!(markers, ["1. "]);
}

#[test]
fn deep_inlines_split_by_many_blocks_stay_bounded() {
    let mut page = Page::new();
    let mut parent = page.body;
    for _ in 0..MAX_BOX_DEPTH - 8 {
        parent = page.element(parent, known::SPAN, |_| {});
    }
    for _ in 0..200 {
        page.element(parent, known::DIV, |_| {});
        page.text(parent, "x");
    }
    let tree = tree_of(&page);
    // Each text after a block continues the ~250 cut inlines: boxes grow as
    // blocks times depth, which the continuation budget bounds.
    assert!(tree.len() <= page.document.len() + MAX_NODES + 400);
    assert!(tree.len() > 200 * 200);
}

#[test]
fn a_block_that_cannot_leave_its_inline_gets_an_inline_block() {
    let mut page = Page::new();
    let body = page.body;
    let table = page.element(body, known::TABLE, |_| {});
    let span = page.element(table, known::SPAN, |_| {});
    page.text(span, "a");
    let block = page.element(span, known::DIV, |_| {});
    let tree = tree_of(&page);
    let span_box = crate::layout::block::fixture::box_of(&tree, span);
    let wrapper = some(tree.children(span_box).nth(1));
    assert_eq!(kids(&tree, wrapper), [(BoxKind::Block, Some(block), false)]);
    assert_eq!(some(tree.get(wrapper)).node, None);
    let mut styles = page.styles();
    let tree = build(&page.document, &mut styles);
    let wrapper = some(tree.children(span_box).nth(1));
    assert_eq!(
        styles.get(some(tree.get(wrapper)).style).display,
        Display::InlineBlock
    );
}

#[test]
fn a_dropped_inline_is_continued_after_its_block() {
    let mut page = Page::new();
    let body = page.body;
    let bold = page.element(body, known::B, |_| {});
    let block = page.element(bold, known::DIV, |_| {});
    page.text(bold, "x");
    let tree = tree_of(&page);
    let body_box = body_box(&tree, &page);
    assert_eq!(
        kids(&tree, body_box),
        [
            (BoxKind::Block, Some(bold), false),
            (BoxKind::Block, None, true)
        ]
    );
    let wrapper = some(tree.first_child(body_box));
    assert_eq!(kids(&tree, wrapper), [(BoxKind::Block, Some(block), false)]);
    let after = some(tree.children(body_box).nth(1));
    let continued = some(tree.first_child(after));
    assert_eq!(
        kids(&tree, continued),
        [(BoxKind::Text, page.document.last_child(bold), false)]
    );
}
