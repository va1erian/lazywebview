//! Positioned boxes' layer (CSS 2.1 appendix E, steps 8 and 9), then
//! `empty-cells` and `visibility: collapse`.

use super::support::{TestPage, at, edges, lines};
use crate::dom::known;
use crate::geom::{Color, Edges};
use crate::layout::fragment::BoxEdges;
use crate::style::{BorderCollapse, Display, EmptyCells, LineStyle, Position, Visibility};

const RED: Color = Color {
    r: 255,
    g: 0,
    b: 0,
    a: 255,
};
const GREEN: Color = Color {
    r: 0,
    g: 128,
    b: 0,
    a: 255,
};
const BLUE: Color = Color {
    r: 0,
    g: 0,
    b: 255,
    a: 255,
};

fn rect(x: u32, color: &str) -> String {
    format!("Rect {{ rect: [{x} 0 10 10], radii: [0x0, 0x0, 0x0, 0x0], color: {color} }}")
}

/// A page whose root holds, in tree order, `boxes` (10 x 10 at x = 0, 10,
/// 20...) and then a plain block with the text "t".
fn page_with(
    boxes: &[(Position, Option<i32>, Color)],
) -> (TestPage, crate::layout::fragment::FragmentId) {
    let mut page = TestPage::new();
    let plain = page.style(|_| {});
    let mut kids = Vec::new();
    for (index, &(position, z_index, color)) in boxes.iter().enumerate() {
        let style = page.style(|s| {
            s.position = position;
            s.z_index = z_index;
            s.background_color = color;
        });
        let fragment = page.boxed(None, style, (10.0, 10.0), &[]);
        kids.push(at(10.0 * index as f32, 0.0, fragment));
    }
    let text = page.text(plain, "t");
    let line = page.line(plain, 16.0, false, &[at(0.0, 0.0, text)]);
    let later = page.boxed(None, plain, (200.0, 16.0), &[at(0.0, 0.0, line)]);
    kids.push(at(0.0, 20.0, later));
    let root = page.boxed(None, plain, (200.0, 40.0), &kids);
    (page, root)
}

const TEXT: &str = "text 0 20 w=16 base=32.8 font=7 size=16 ls=0 ws=0 #000000ff \"t\"";

#[test]
fn an_absolute_box_paints_over_the_text_that_follows_it() {
    let (mut page, root) = page_with(&[(Position::Absolute, None, RED)]);
    assert_eq!(
        page.render(root),
        lines(&["size 800 600", TEXT, &rect(0, "#ff0000ff")])
    );
}

#[test]
fn a_relative_box_is_painted_with_the_positioned_ones() {
    let (mut page, root) = page_with(&[
        (Position::Relative, None, RED),
        (Position::Static, None, GREEN),
    ]);
    assert_eq!(
        page.render(root),
        lines(&[
            "size 800 600",
            &rect(10, "#008000ff"),
            TEXT,
            &rect(0, "#ff0000ff"),
        ])
    );
}

#[test]
fn z_index_orders_positioned_boxes_around_the_normal_flow() {
    let (mut page, root) = page_with(&[
        (Position::Absolute, Some(2), RED),
        (Position::Absolute, Some(-1), GREEN),
        (Position::Absolute, None, BLUE),
        (Position::Absolute, Some(0), RED),
        (Position::Absolute, Some(1), GREEN),
    ]);
    // Negative first, under the flow; then `auto` and 0 in tree order; then
    // the positive ones, lowest first.
    assert_eq!(
        page.render(root),
        lines(&[
            "size 800 600",
            &rect(10, "#008000ff"),
            TEXT,
            &rect(20, "#0000ffff"),
            &rect(30, "#ff0000ff"),
            &rect(40, "#008000ff"),
            &rect(0, "#ff0000ff"),
        ])
    );
}

#[test]
fn a_positioned_box_inside_a_float_stays_in_the_float() {
    let mut page = TestPage::new();
    let plain = page.style(|_| {});
    let float = page.style(|s| {
        s.float = crate::style::Float::Left;
        s.background_color = BLUE;
    });
    let inner = page.style(|s| {
        s.position = Position::Absolute;
        s.background_color = RED;
    });
    let positioned = page.boxed(None, inner, (10.0, 10.0), &[]);
    let floated = page.boxed(None, float, (50.0, 20.0), &[at(5.0, 5.0, positioned)]);
    let text = page.text(plain, "t");
    let line = page.line(plain, 16.0, false, &[at(0.0, 0.0, text)]);
    let after = page.boxed(None, plain, (200.0, 16.0), &[at(0.0, 0.0, line)]);
    let root = page.boxed(
        None,
        plain,
        (200.0, 40.0),
        &[at(0.0, 0.0, floated), at(0.0, 20.0, after)],
    );
    assert_eq!(
        page.render(root),
        lines(&[
            "size 800 600",
            "Rect { rect: [0 0 50 20], radii: [0x0, 0x0, 0x0, 0x0], color: #0000ffff }",
            "Rect { rect: [5 5 10 10], radii: [0x0, 0x0, 0x0, 0x0], color: #ff0000ff }",
            "text 0 20 w=16 base=32.8 font=7 size=16 ls=0 ws=0 #000000ff \"t\"",
        ])
    );
}

#[test]
fn a_collapsed_box_draws_nothing_and_a_visible_descendant_does() {
    let mut page = TestPage::new();
    let collapsed = page.style(|s| {
        s.background_color = RED;
        s.inherited.visibility = Visibility::Collapse;
    });
    let shown = page.style(|s| s.background_color = GREEN);
    let inner = page.boxed(None, shown, (10.0, 10.0), &[]);
    let outer = page.boxed(None, collapsed, (50.0, 50.0), &[at(5.0, 5.0, inner)]);
    let plain = page.style(|_| {});
    let root = page.boxed(None, plain, (50.0, 50.0), &[at(0.0, 0.0, outer)]);
    assert_eq!(
        page.render(root),
        lines(&[
            "size 800 600",
            "Rect { rect: [5 5 10 10], radii: [0x0, 0x0, 0x0, 0x0], color: #008000ff }",
        ])
    );
}

/// A table of one row with, in order, an empty cell, one with an element
/// in it, one with only white space, and one with text, styled with `hide`
/// (and `border-collapse` as given).
fn cells(collapse: BorderCollapse, empty_cells: EmptyCells) -> String {
    let mut page = TestPage::new();
    let plain = page.style(|_| {});
    let cell_style = page.style(|s| {
        s.display = Display::TableCell;
        s.background_color = RED;
        s.border_width = edges(1.0);
        s.border_style = Edges {
            top: LineStyle::Solid,
            right: LineStyle::Solid,
            bottom: LineStyle::Solid,
            left: LineStyle::Solid,
        };
        s.border_color = Edges {
            top: GREEN,
            right: GREEN,
            bottom: GREEN,
            left: GREEN,
        };
        s.inherited.empty_cells = empty_cells;
        s.inherited.border_collapse = collapse;
    });
    let row_style = page.display(Display::TableRow);
    let table_style = page.display(Display::Table);
    let table_node = page.element(page.body, known::TABLE, &[]);
    let row_node = page.element(table_node, known::TR, &[]);
    let bordered = BoxEdges {
        border: edges(1.0),
        ..BoxEdges::default()
    };
    let mut kids = Vec::new();
    for (index, content) in ["", "<span>", " ", "t"].into_iter().enumerate() {
        let cell_node = page.element(row_node, known::TD, &[]);
        match content {
            "<span>" => {
                page.element(cell_node, known::SPAN, &[]);
            }
            "" => {}
            text => {
                page.document.append_text(cell_node, text);
            }
        }
        let fragment = page.boxed_with(Some(cell_node), cell_style, (10.0, 10.0), bordered, &[]);
        kids.push(at(10.0 * index as f32, 0.0, fragment));
    }
    let row = page.boxed(Some(row_node), row_style, (40.0, 10.0), &kids);
    let table = page.boxed(
        Some(table_node),
        table_style,
        (40.0, 10.0),
        &[at(0.0, 0.0, row)],
    );
    let root = page.boxed(None, plain, (40.0, 10.0), &[at(0.0, 0.0, table)]);
    page.render(root)
}

#[test]
fn empty_cells_hide_drops_the_background_and_border_of_an_empty_cell_only() {
    let shown = cells(BorderCollapse::Separate, EmptyCells::Show);
    let hidden = cells(BorderCollapse::Separate, EmptyCells::Hide);
    assert_eq!(shown.matches("Rect").count(), 4);
    assert_eq!(shown.matches("Border").count(), 4);
    // The first cell (no children) and the third (collapsible white space)
    // draw nothing; the one with a `span` and the one with text do.
    assert!(!hidden.contains("rect: [0 0 10 10]"));
    assert!(hidden.contains("rect: [10 0 10 10]"));
    assert!(!hidden.contains("rect: [20 0 10 10]"));
    assert!(hidden.contains("rect: [30 0 10 10]"));
    assert_eq!(hidden.matches("Rect").count(), 2);
    assert_eq!(hidden.matches("Border").count(), 2);
}

#[test]
fn empty_cells_does_not_apply_to_collapsed_borders() {
    let hidden = cells(BorderCollapse::Collapse, EmptyCells::Hide);
    assert!(hidden.contains("rect: [0 0 10 10]"));
}
