use super::*;

fn boxed(tree: &mut FragmentTree, width: f32, height: f32, kids: &[Child]) -> FragmentId {
    let kind = FragmentKind::Box {
        layout_box: BoxId(0),
        edges: BoxEdges::default(),
    };
    tree.push(kind, None, StyleId(0), Size { width, height }, kids)
}

fn at(x: f32, y: f32, fragment: FragmentId) -> Child {
    Child {
        offset: Point { x, y },
        fragment,
    }
}

#[test]
fn walk_sums_offsets_into_page_coordinates() {
    let mut tree = FragmentTree::default();
    let leaf = boxed(&mut tree, 10.0, 10.0, &[]);
    let middle = boxed(&mut tree, 50.0, 50.0, &[at(5.0, 7.0, leaf)]);
    let root = boxed(&mut tree, 100.0, 100.0, &[at(8.0, 8.0, middle)]);
    tree.set_root(at(1.0, 2.0, root));
    let visits: Vec<Visit> = tree.walk().collect();
    assert_eq!(
        visits,
        [
            Visit::Enter(root, Point { x: 1.0, y: 2.0 }),
            Visit::Enter(middle, Point { x: 9.0, y: 10.0 }),
            Visit::Enter(leaf, Point { x: 14.0, y: 17.0 }),
            Visit::Leave(leaf),
            Visit::Leave(middle),
            Visit::Leave(root),
        ]
    );
}

#[test]
fn a_cached_subtree_can_be_placed_twice_without_copying() {
    let mut tree = FragmentTree::default();
    let cell = boxed(&mut tree, 10.0, 10.0, &[]);
    let first = boxed(&mut tree, 20.0, 20.0, &[at(0.0, 0.0, cell)]);
    let second = boxed(&mut tree, 20.0, 20.0, &[at(3.0, 3.0, cell)]);
    assert_eq!(tree.kids(first)[0].fragment, tree.kids(second)[0].fragment);
}

#[test]
fn links_to_later_fragments_are_dropped() {
    let mut tree = FragmentTree::default();
    let only = boxed(&mut tree, 1.0, 1.0, &[at(0.0, 0.0, FragmentId(5))]);
    assert!(tree.kids(only).is_empty());
}

#[test]
fn sizes_are_clamped() {
    let mut tree = FragmentTree::default();
    let id = boxed(&mut tree, f32::NAN, -5.0, &[]);
    let size = tree.get(id).map(|f| f.size);
    assert_eq!(size, Some(Size::default()));
}

#[test]
fn a_shared_fragment_cannot_blow_up_the_walk() {
    // Each level links the level below twice: a tree walk would make 2^40
    // visits; the budget stops it at the number of fragments.
    let mut tree = FragmentTree::default();
    let mut below = boxed(&mut tree, 1.0, 1.0, &[]);
    for _ in 0..40 {
        below = boxed(
            &mut tree,
            1.0,
            1.0,
            &[at(0.0, 0.0, below), at(0.0, 1.0, below)],
        );
    }
    tree.set_root(at(0.0, 0.0, below));
    let mut enters = 0;
    let mut open = 0i32;
    for visit in tree.walk() {
        match visit {
            Visit::Enter(..) => {
                enters += 1;
                open += 1;
            }
            Visit::Leave(_) => open -= 1,
        }
        assert!(open >= 0, "a leave before its enter");
    }
    assert!(enters <= tree.len());
    assert_eq!(open, 0, "the walk left fragments open");
}

#[test]
fn page_size_covers_every_fragment_and_the_viewport() {
    let mut tree = FragmentTree::default();
    let wide = boxed(&mut tree, 900.0, 10.0, &[]);
    let root = boxed(&mut tree, 800.0, 100.0, &[at(0.0, 2000.0, wide)]);
    tree.set_root(at(0.0, 0.0, root));
    let viewport = Size {
        width: 800.0,
        height: 600.0,
    };
    let size = tree.page_size(viewport);
    assert_eq!(
        size,
        Size {
            width: 900.0,
            height: 2010.0
        }
    );
    assert_eq!(FragmentTree::default().page_size(viewport), viewport);
}

#[test]
fn text_round_trips_and_bad_ranges_read_empty() {
    let mut tree = FragmentTree::default();
    let range = tree.push_text("hello");
    assert_eq!(tree.text(&range), "hello");
    assert_eq!(tree.text(&(3..99)), "");
}

#[test]
fn walk_skips_anchors_and_parents_know_they_hold_one() {
    let mut tree = FragmentTree::default();
    let anchor = tree.push_anchor(BoxId(1), StyleId(0), false);
    let leaf = boxed(&mut tree, 10.0, 10.0, &[]);
    let middle = boxed(
        &mut tree,
        50.0,
        50.0,
        &[at(1.0, 1.0, anchor), at(2.0, 2.0, leaf)],
    );
    let root = boxed(&mut tree, 100.0, 100.0, &[at(0.0, 0.0, middle)]);
    tree.set_root(at(0.0, 0.0, root));
    let entered: Vec<FragmentId> = tree
        .walk()
        .filter_map(|visit| match visit {
            Visit::Enter(id, _) => Some(id),
            Visit::Leave(_) => None,
        })
        .collect();
    assert_eq!(entered, [root, middle, leaf]);
    assert!(tree.is_anchor(anchor) && !tree.is_anchor(middle));
    assert!(tree.holds_anchor(root) && tree.holds_anchor(middle));
    assert!(!tree.holds_anchor(leaf));
}
