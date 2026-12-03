use super::*;

fn element(document: &mut Document, name: LocalName) -> NodeId {
    document
        .create_element(name, Namespace::Html, Vec::new())
        .unwrap_or(NodeId(u32::MAX))
}

fn names(document: &Document, parent: NodeId) -> Vec<String> {
    document
        .children(parent)
        .map(|child| match &document.node(child).map(|n| &n.data) {
            Some(NodeData::Element(e)) => document.names.text(e.name).to_owned(),
            Some(NodeData::Text(text)) => format!("#{text}"),
            _ => "?".to_owned(),
        })
        .collect()
}

/// Every link agrees with its counterpart: what the mutation API promises.
fn assert_consistent(document: &Document) {
    for index in 0..document.len() {
        let id = NodeId(index as u32);
        let mut previous = None;
        for child in document.children(id) {
            assert_eq!(document.parent(child), Some(id));
            assert_eq!(document.previous_sibling(child), previous);
            previous = Some(child);
        }
        assert_eq!(document.last_child(id), previous);
    }
}

#[test]
fn append_builds_children_in_order() {
    let mut document = Document::new();
    let root = document.root();
    let html = element(&mut document, known::HTML);
    let head = element(&mut document, known::HEAD);
    let body = element(&mut document, known::BODY);
    assert!(document.append(root, html));
    assert!(document.append(html, head));
    assert!(document.append(html, body));
    assert_eq!(names(&document, html), ["head", "body"]);
    assert_eq!(document.document_element(), Some(html));
    assert_eq!(document.html_child(known::BODY), Some(body));
    assert_consistent(&document);
}

#[test]
fn insert_before_places_a_node_for_foster_parenting() {
    let mut document = Document::new();
    let body = element(&mut document, known::BODY);
    let table = element(&mut document, known::TABLE);
    let fostered = element(&mut document, known::P);
    document.append(body, table);
    assert!(document.insert_before(body, fostered, Some(table)));
    assert_eq!(names(&document, body), ["p", "table"]);
    assert_consistent(&document);
}

#[test]
fn insert_before_refuses_a_reference_from_elsewhere() {
    let mut document = Document::new();
    let a = element(&mut document, known::DIV);
    let b = element(&mut document, known::DIV);
    let stranger = element(&mut document, known::SPAN);
    document.append(b, stranger);
    let child = element(&mut document, known::P);
    assert!(!document.insert_before(a, child, Some(stranger)));
    assert_eq!(document.parent(child), None);
}

#[test]
fn appending_moves_a_node_from_its_old_parent() {
    let mut document = Document::new();
    let a = element(&mut document, known::DIV);
    let b = element(&mut document, known::DIV);
    let child = element(&mut document, known::SPAN);
    let other = element(&mut document, known::B);
    document.append(a, child);
    document.append(a, other);
    document.append(b, child);
    assert_eq!(names(&document, a), ["b"]);
    assert_eq!(names(&document, b), ["span"]);
    assert_consistent(&document);
}

#[test]
fn cycles_and_the_root_are_refused() {
    let mut document = Document::new();
    let root = document.root();
    let outer = element(&mut document, known::DIV);
    let inner = element(&mut document, known::DIV);
    document.append(outer, inner);
    assert!(!document.append(inner, outer));
    assert!(!document.append(outer, outer));
    assert!(!document.append(outer, root));
    assert!(!document.append(NodeId(9999), outer));
    assert_consistent(&document);
}

#[test]
fn move_children_reparents_for_the_adoption_agency() {
    let mut document = Document::new();
    let from = element(&mut document, known::B);
    let to = element(&mut document, known::B);
    for name in [known::I, known::U, known::S] {
        let child = element(&mut document, name);
        document.append(from, child);
    }
    assert!(document.move_children(from, to));
    assert!(names(&document, from).is_empty());
    assert_eq!(names(&document, to), ["i", "u", "s"]);
    assert!(!document.move_children(to, to));
    assert_consistent(&document);
}

#[test]
fn move_children_refuses_to_move_into_its_own_subtree() {
    let mut document = Document::new();
    let from = element(&mut document, known::DIV);
    let child = element(&mut document, known::P);
    document.append(from, child);
    assert!(!document.move_children(from, child));
    assert_eq!(names(&document, from), ["p"]);
}

#[test]
fn text_merges_with_an_adjacent_text_node() {
    let mut document = Document::new();
    let body = element(&mut document, known::BODY);
    let table = element(&mut document, known::TABLE);
    document.append_text(body, "a");
    document.append_text(body, "b");
    document.append(body, table);
    document.insert_text_before(body, Some(table), "c");
    document.append_text(body, "d");
    assert_eq!(names(&document, body), ["#abc", "table", "#d"]);
    assert_consistent(&document);
}

#[test]
fn detach_keeps_the_subtree_and_the_id() {
    let mut document = Document::new();
    let parent = element(&mut document, known::DIV);
    let child = element(&mut document, known::P);
    let grandchild = element(&mut document, known::SPAN);
    document.append(parent, child);
    document.append(child, grandchild);
    document.detach(child);
    assert_eq!(document.first_child(parent), None);
    assert_eq!(document.parent(grandchild), Some(child));
    assert!(document.element(child).is_some());
    assert_consistent(&document);
}

#[test]
fn missing_attributes_are_added_and_present_ones_kept() {
    let mut document = Document::new();
    let attribute = |name, value: &str| Attribute {
        name,
        value: value.to_owned(),
    };
    let body = document
        .create_element(
            known::BODY,
            Namespace::Html,
            vec![attribute(known::BGCOLOR, "red")],
        )
        .unwrap_or(NodeId(u32::MAX));
    document.add_missing_attributes(
        body,
        vec![
            attribute(known::BGCOLOR, "blue"),
            attribute(known::TEXT, "white"),
        ],
    );
    assert_eq!(document.attribute(body, known::BGCOLOR), Some("red"));
    assert_eq!(document.attribute(body, known::TEXT), Some("white"));
}

#[test]
fn traverse_opens_and_closes_in_document_order_and_can_skip() {
    let mut document = Document::new();
    let root = document.root();
    let html = element(&mut document, known::HTML);
    let head = element(&mut document, known::HEAD);
    let title = element(&mut document, known::TITLE);
    let body = element(&mut document, known::BODY);
    document.append(root, html);
    document.append(html, head);
    document.append(head, title);
    document.append(html, body);
    let edges: Vec<Edge> = document.traverse(html).collect();
    use Edge::{Close, Open};
    assert_eq!(
        edges,
        [
            Open(html),
            Open(head),
            Open(title),
            Close(title),
            Close(head),
            Open(body),
            Close(body),
            Close(html)
        ]
    );
    let mut walk = document.traverse(html);
    let mut seen = Vec::new();
    while let Some(edge) = walk.next() {
        seen.push(edge);
        if edge == Open(head) {
            walk.skip_subtree();
        }
    }
    assert_eq!(
        seen,
        [
            Open(html),
            Open(head),
            Close(head),
            Open(body),
            Close(body),
            Close(html)
        ]
    );
    assert_eq!(
        document.descendants(head).collect::<Vec<_>>(),
        [head, title]
    );
    assert_eq!(
        document.ancestors(title).collect::<Vec<_>>(),
        [head, html, root]
    );
}

#[test]
fn a_deep_tree_is_walked_without_recursion() {
    let mut document = Document::new();
    let mut parent = document.root();
    for _ in 0..50_000 {
        let child = element(&mut document, known::DIV);
        document.append(parent, child);
        parent = child;
    }
    assert_eq!(document.descendants(document.root()).count(), 50_001);
}

#[test]
fn creation_stops_at_the_node_limit() {
    let mut document = Document::new();
    let mut made = 1;
    while document.create_text("x").is_some() {
        made += 1;
    }
    assert_eq!(made, crate::limits::MAX_NODES);
    assert!(!document.append_text(document.root(), "more"));
}

#[test]
fn accessors_answer_nothing_for_a_foreign_id() {
    let document = Document::new();
    let nowhere = NodeId(u32::MAX);
    assert!(document.node(nowhere).is_none());
    assert_eq!(document.parent(nowhere), None);
    assert_eq!(document.children(nowhere).count(), 0);
    assert_eq!(document.traverse(nowhere).count(), 0);
}
