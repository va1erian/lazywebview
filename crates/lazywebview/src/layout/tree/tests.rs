use super::*;

fn new_box(tree: &mut BoxTree, kind: BoxKind) -> BoxId {
    tree.push(LayoutBox::new(kind, None, StyleId(0)))
}

fn kids(tree: &BoxTree, id: BoxId) -> Vec<BoxId> {
    tree.children(id).collect()
}

#[test]
fn append_links_children_in_order_once() {
    let mut tree = BoxTree::default();
    let root = new_box(&mut tree, BoxKind::Block);
    tree.set_root(root);
    let a = new_box(&mut tree, BoxKind::Text);
    let b = new_box(&mut tree, BoxKind::Block);
    assert!(tree.append(root, a));
    assert!(tree.append(root, b));
    assert!(!tree.append(b, a), "a box with a parent is not moved");
    assert!(!tree.append(b, root), "the root is not appended");
    assert!(!tree.append(BoxId(99), b));
    assert_eq!(kids(&tree, root), [a, b]);
    assert_eq!(tree.parent(b), Some(root));
}

#[test]
fn wrap_puts_an_anonymous_box_where_the_run_was() {
    let mut tree = BoxTree::default();
    let root = new_box(&mut tree, BoxKind::Block);
    let children: Vec<BoxId> = (0..5).map(|_| new_box(&mut tree, BoxKind::Text)).collect();
    for &child in &children {
        tree.append(root, child);
    }
    let anonymous = new_box(&mut tree, BoxKind::Block);
    assert!(tree.wrap(root, children[1], children[3], anonymous));
    assert_eq!(kids(&tree, root), [children[0], anonymous, children[4]]);
    assert_eq!(kids(&tree, anonymous), &children[1..4]);
    assert_eq!(tree.parent(children[2]), Some(anonymous));

    let tail = new_box(&mut tree, BoxKind::Block);
    assert!(tree.wrap(root, anonymous, children[4], tail));
    assert_eq!(kids(&tree, root), [children[0], tail]);
    let head = new_box(&mut tree, BoxKind::Block);
    assert!(tree.wrap(root, children[0], tail, head));
    assert_eq!(kids(&tree, root), [head]);
    let late = new_box(&mut tree, BoxKind::Text);
    assert!(tree.append(root, late));
    assert_eq!(kids(&tree, root), [head, late]);
}

#[test]
fn wrap_refuses_what_is_not_a_run() {
    let mut tree = BoxTree::default();
    let root = new_box(&mut tree, BoxKind::Block);
    let a = new_box(&mut tree, BoxKind::Text);
    let b = new_box(&mut tree, BoxKind::Text);
    tree.append(root, a);
    tree.append(root, b);
    let wrapper = new_box(&mut tree, BoxKind::Block);
    assert!(!tree.wrap(root, b, a, wrapper), "last before first");
    assert!(!tree.wrap(root, a, b, a), "a wrapper that is in the tree");
    let stranger = new_box(&mut tree, BoxKind::Text);
    assert!(!tree.wrap(root, a, stranger, wrapper));
    assert_eq!(kids(&tree, root), [a, b]);
}

#[test]
fn detach_unlinks_a_box_from_anywhere_in_the_run() {
    let mut tree = BoxTree::default();
    let root = new_box(&mut tree, BoxKind::Block);
    let [a, b, c] = [(); 3].map(|_| new_box(&mut tree, BoxKind::Text));
    for id in [a, b, c] {
        tree.append(root, id);
    }
    assert!(tree.detach(b));
    assert_eq!(kids(&tree, root), [a, c]);
    assert_eq!(tree.get(c).and_then(|c| c.previous_sibling), Some(a));
    assert_eq!(tree.get(root).and_then(|r| r.last_child), Some(c));
    assert!(tree.detach(c));
    assert_eq!(tree.get(root).and_then(|r| r.last_child), Some(a));
    assert!(tree.detach(a));
    assert_eq!(kids(&tree, root), []);
    assert!(!tree.detach(a), "already out");
    assert!(tree.append(root, b), "a detached box can be appended again");
    assert_eq!(kids(&tree, root), [b]);
}

#[test]
fn marker_text_round_trips() {
    let mut tree = BoxTree::default();
    let one = tree.push_marker_text("1. ");
    let two = tree.push_marker_text("\u{2022} ");
    assert_eq!(tree.marker_text(one), "1. ");
    assert_eq!(tree.marker_text(two), "\u{2022} ");
}

#[test]
fn append_refuses_to_make_a_cycle() {
    let mut tree = BoxTree::default();
    let root = new_box(&mut tree, BoxKind::Block);
    tree.set_root(root);
    let detached = new_box(&mut tree, BoxKind::Block);
    let inner = new_box(&mut tree, BoxKind::Block);
    assert!(tree.append(detached, inner));
    assert!(
        !tree.append(inner, detached),
        "a box inside its own subtree"
    );
    assert!(tree.append(root, detached));
    assert_eq!(tree.parent(detached), Some(root));
}

fn depth_of(tree: &BoxTree) -> usize {
    let mut deepest = 0;
    let mut stack: Vec<(BoxId, usize)> = tree.root().map(|r| (r, 1)).into_iter().collect();
    while let Some((id, depth)) = stack.pop() {
        deepest = deepest.max(depth);
        stack.extend(tree.children(id).map(|c| (c, depth + 1)));
    }
    deepest
}

#[test]
fn truncate_depth_cuts_what_is_too_deep() {
    let mut tree = BoxTree::default();
    let root = new_box(&mut tree, BoxKind::Block);
    tree.set_root(root);
    let mut parent = root;
    for _ in 0..9 {
        let child = new_box(&mut tree, BoxKind::Block);
        tree.append(parent, child);
        parent = child;
    }
    assert_eq!(depth_of(&tree), 10);
    tree.truncate_depth(4);
    assert_eq!(depth_of(&tree), 4);
    tree.truncate_depth(4);
    assert_eq!(depth_of(&tree), 4);
}
