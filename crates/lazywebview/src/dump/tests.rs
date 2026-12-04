use super::*;
use crate::css::MediaEnvironment;
use crate::dom::{Attribute, Doctype, Document, Namespace, NodeId, QuirksMode, known};
use crate::geom::{Edges, Point, Size};
use crate::host::{FontId, FontMetrics, FontRequest, Host};
use crate::layout::fragment::Child;
use crate::layout::fragment::{BoxEdges, FragmentId};
use crate::layout::tree::BoxId;
use crate::layout::{FragmentKind, FragmentTree};
use crate::style::computed::{LengthAuto, LengthPercentage};
use crate::style::{Styles, cascade};

/// Every code point one em wide, as the harness's fixed mode.
pub(super) struct FixedHost;

impl Host for FixedHost {
    fn font(&mut self, _request: &FontRequest<'_>) -> FontId {
        FontId(0)
    }

    fn font_metrics(&mut self, _font: FontId, size: f32) -> FontMetrics {
        FontMetrics {
            ascent: size * 0.8,
            descent: size * 0.2,
            line_gap: 0.0,
            x_height: size * 0.5,
        }
    }

    fn text_width(&mut self, _font: FontId, size: f32, text: &str) -> f32 {
        text.chars().count() as f32 * size
    }

    fn image_size(&mut self, _url: &str) -> Option<Size> {
        None
    }
}

const VIEWPORT: Size = Size {
    width: 800.0,
    height: 600.0,
};

struct Page {
    document: Document,
    body: NodeId,
    p: NodeId,
    text: NodeId,
    hidden: NodeId,
}

/// `html > head > style[data-lw], body > (p > "Hello world"), div`.
fn page() -> Page {
    let mut document = crate::html::parse("");
    let nowhere = document.root();
    let head = document.html_child(known::HEAD).unwrap_or(nowhere);
    let body = document.html_child(known::BODY).unwrap_or(nowhere);
    let harness = Attribute {
        name: known::DATA_LW,
        value: String::new(),
    };
    let element = |document: &mut Document, name, attributes| {
        document
            .create_element(name, Namespace::Html, attributes)
            .unwrap_or(nowhere)
    };
    let style = element(&mut document, known::STYLE, vec![harness.clone()]);
    document.append(head, style);
    let class = Attribute {
        name: known::CLASS,
        value: "lead".to_owned(),
    };
    let p = element(&mut document, known::P, vec![class]);
    document.append(body, p);
    document.append_text(p, "Hello world");
    let text = document.first_child(p).unwrap_or(nowhere);
    let injected = element(&mut document, known::DIV, vec![harness]);
    document.append(body, injected);
    let hidden = element(&mut document, known::DIV, Vec::new());
    document.append(body, hidden);
    Page {
        document,
        body,
        p,
        text,
        hidden,
    }
}

fn styles(document: &Document) -> Styles {
    let media = MediaEnvironment {
        width: VIEWPORT.width,
        height: VIEWPORT.height,
        color_scheme: crate::ColorScheme::Light,
    };
    cascade(document, &media)
}

fn piece(tree: &mut FragmentTree, node: NodeId, size: Size, kids: &[Child]) -> FragmentId {
    let style = crate::style::StyleId(0);
    let edges = BoxEdges {
        margin: Edges {
            left: 12.0,
            ..Edges::default()
        },
        ..BoxEdges::default()
    };
    tree.push(
        FragmentKind::Box {
            layout_box: BoxId(0),
            edges,
        },
        Some(node),
        style,
        size,
        kids,
    )
}

fn text(tree: &mut FragmentTree, node: NodeId, width: f32) -> FragmentId {
    let range = tree.push_text("x");
    let kind = FragmentKind::Text {
        text: range,
        font: FontId(0),
        font_size: 10.0,
        baseline: 8.0,
        justify: 0.0,
    };
    let size = Size {
        width,
        height: 10.0,
    };
    tree.push(kind, Some(node), crate::style::StyleId(0), size, &[])
}

fn line(tree: &mut FragmentTree, kids: &[Child]) -> FragmentId {
    let kind = FragmentKind::Line {
        baseline: 8.0,
        forced_break: false,
    };
    let size = Size {
        width: 100.0,
        height: 12.0,
    };
    tree.push(kind, None, crate::style::StyleId(0), size, kids)
}

fn at(x: f32, y: f32, fragment: FragmentId) -> Child {
    Child {
        offset: Point { x, y },
        fragment,
    }
}

/// The p is split over two lines (two box pieces); its text has two
/// fragments on the first line and one on the second.
fn fragments(page: &Page) -> FragmentTree {
    let mut tree = FragmentTree::default();
    let hello = text(&mut tree, page.text, 30.0);
    let wor = text(&mut tree, page.text, 20.0);
    let ld = text(&mut tree, page.text, 20.0);
    let first = line(&mut tree, &[at(0.0, 1.0, hello), at(30.0, 1.0, wor)]);
    let second = line(&mut tree, &[at(0.0, 1.0, ld)]);
    let small = Size {
        width: 50.0,
        height: 12.0,
    };
    let p_first = piece(&mut tree, page.p, small, &[]);
    let p_second = piece(&mut tree, page.p, small, &[]);
    let body_size = Size {
        width: 784.0,
        height: 24.0,
    };
    let body = piece(
        &mut tree,
        page.body,
        body_size,
        &[
            at(0.0, 0.0, first),
            at(0.0, 12.0, second),
            at(0.0, 0.0, p_first),
            at(0.0, 12.0, p_second),
        ],
    );
    tree.set_root(at(8.0, 8.0, body));
    tree
}

fn find<'a>(node: &'a Node, tag: &str) -> Option<&'a Node> {
    match node {
        Node::Element { tag: t, .. } if t == tag => Some(node),
        Node::Element { kids, .. } => kids.iter().find_map(|kid| find(kid, tag)),
        Node::Text { .. } => None,
    }
}

fn style_value<'a>(node: &'a Node, key: &str) -> Option<&'a Value> {
    match node {
        Node::Element { style, .. } => style.iter().find(|(k, _)| *k == key).map(|(_, v)| v),
        Node::Text { .. } => None,
    }
}

#[test]
fn harness_elements_are_left_out() {
    let page = page();
    let dump = build(
        &page.document,
        &styles(&page.document),
        &FragmentTree::default(),
        &mut FixedHost,
        VIEWPORT,
    );
    let root = dump.root.as_ref();
    assert!(root.and_then(|r| find(r, "style")).is_none());
    let body = root.and_then(|r| find(r, "body"));
    let Some(Node::Element { kids, .. }) = body else {
        panic!("no body in {dump:?}");
    };
    let tags: Vec<&str> = kids
        .iter()
        .filter_map(|k| match k {
            Node::Element { tag, .. } => Some(tag.as_str()),
            Node::Text { .. } => None,
        })
        .collect();
    assert_eq!(tags, ["p", "div"]);
}

#[test]
fn boxes_are_unions_of_fragments_and_text_rects_are_the_fragments() {
    let page = page();
    let dump = build(
        &page.document,
        &styles(&page.document),
        &fragments(&page),
        &mut FixedHost,
        VIEWPORT,
    );
    let root = dump.root.as_ref();
    let Some(Node::Element {
        rect, kids, class, ..
    }) = root.and_then(|r| find(r, "p"))
    else {
        panic!("no p in {dump:?}");
    };
    assert_eq!(*rect, Some([8.0, 8.0, 50.0, 24.0]));
    assert_eq!(class.as_deref(), Some("lead"));
    assert_eq!(
        kids.first(),
        Some(&Node::Text {
            text: "Hello world".to_owned(),
            lines: vec![
                [8.0, 9.0, 30.0, 10.0],
                [38.0, 9.0, 20.0, 10.0],
                [8.0, 21.0, 20.0, 10.0]
            ],
        })
    );
    let Some(Node::Element { rect: hidden, .. }) = root.and_then(|r| find(r, "div")) else {
        panic!("no div");
    };
    assert_eq!(*hidden, None, "an element without fragments has no box");
}

#[test]
fn style_keys_are_chromes_and_absolute_margins_come_from_style() {
    let page = page();
    let mut styles = styles(&page.document);
    // The p's left margin is auto (the fragment says 12px was used); the
    // hidden div's is a percentage and it has no box.
    for (node, margin) in [
        (page.p, LengthAuto::Auto),
        (
            page.hidden,
            LengthAuto::Length(LengthPercentage {
                px: 0.0,
                percent: 10.0,
            }),
        ),
    ] {
        let mut style = styles
            .of(node)
            .map(|s| *styles.get(s))
            .unwrap_or(crate::style::ComputedStyle::INITIAL);
        style.margin.left = margin;
        style.margin.top = LengthAuto::Length(LengthPercentage::px(3.0));
        let id = styles.push(style);
        styles.assign(node, id);
    }
    let dump = build(
        &page.document,
        &styles,
        &fragments(&page),
        &mut FixedHost,
        VIEWPORT,
    );
    let root = dump.root.as_ref();
    let p = root.and_then(|r| find(r, "p"));
    let div = root.and_then(|r| find(r, "div"));
    let Some(Node::Element { style, .. }) = p else {
        panic!("no p");
    };
    assert_eq!(style.len(), 24);
    assert_eq!(
        p.and_then(|p| style_value(p, "margin-left")),
        Some(&Value::Px(12.0))
    );
    assert_eq!(
        p.and_then(|p| style_value(p, "margin-top")),
        Some(&Value::Px(3.0))
    );
    assert_eq!(
        div.and_then(|d| style_value(d, "margin-left")),
        Some(&Value::Keyword("10%".to_owned()))
    );
    assert_eq!(
        p.and_then(|p| style_value(p, "display")),
        Some(&Value::Keyword("block".to_owned()))
    );
    assert_eq!(
        p.and_then(|p| style_value(p, "line-height")),
        Some(&Value::Keyword("normal".to_owned()))
    );
}

#[test]
fn json_carries_viewport_doctype_and_quirks() {
    let mut page = page();
    page.document.doctype = Some(Doctype {
        name: "html".to_owned(),
        ..Doctype::default()
    });
    // The page was parsed without a doctype, which is quirks mode.
    page.document.quirks_mode = QuirksMode::NoQuirks;
    let dump = build(
        &page.document,
        &styles(&page.document),
        &FragmentTree::default(),
        &mut FixedHost,
        VIEWPORT,
    );
    let json = dump.to_json();
    assert!(json.starts_with(
        "{\"version\":1,\"viewport\":[800,600],\"size\":[800,600],\"quirks\":false,\"doctype\":[\"html\",\"\",\"\"],\"root\":{\"tag\":\"html\""
    ), "{json}");
    assert!(json.contains("\"text\":\"Hello world\",\"lines\":[]"));
}

#[test]
fn a_dom_deeper_than_the_limit_is_cut() {
    let mut document = crate::html::parse("");
    let mut parent = document.html_child(known::BODY).unwrap_or(document.root());
    for _ in 0..crate::limits::MAX_DOM_DEPTH * 3 {
        let Some(div) = document.create_element(known::DIV, Namespace::Html, Vec::new()) else {
            break;
        };
        document.append(parent, div);
        parent = div;
    }
    let dump = build(
        &document,
        &styles(&document),
        &FragmentTree::default(),
        &mut FixedHost,
        VIEWPORT,
    );
    let mut depth = 0;
    let mut next = dump.root.as_ref();
    while let Some(Node::Element { kids, .. }) = next {
        depth += 1;
        next = kids.last();
    }
    assert_eq!(depth, crate::limits::MAX_DOM_DEPTH);
    assert!(dump.to_json().len() > 1000);
}

mod edge_tests;
mod rect_tests;
