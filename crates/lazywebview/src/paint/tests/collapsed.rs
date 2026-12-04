//! `border-collapse: collapse`: every edge once, at its winner's full
//! width, centred on the grid line, after the cells' backgrounds.

use super::support::{TestPage, at, lines};
use crate::geom::Color;
use crate::layout::fragment::{BoxEdges, FragmentId};
use crate::style::{BorderCollapse, ComputedStyle, Display, LineStyle, StyleId};

const RED: Color = Color {
    r: 255,
    g: 0,
    b: 0,
    a: 255,
};
const BLUE: Color = Color {
    r: 0,
    g: 0,
    b: 255,
    a: 255,
};
const GREEN: Color = Color {
    r: 0,
    g: 128,
    b: 0,
    a: 255,
};

fn border(style: &mut ComputedStyle, width: f32, line: LineStyle, color: Color) {
    style.border_width = crate::geom::Edges {
        top: width,
        right: width,
        bottom: width,
        left: width,
    };
    style.border_style = crate::geom::Edges {
        top: line,
        right: line,
        bottom: line,
        left: line,
    };
    style.border_color = crate::geom::Edges {
        top: color,
        right: color,
        bottom: color,
        left: color,
    };
}

fn part(page: &mut TestPage, display: Display, change: impl FnOnce(&mut ComputedStyle)) -> StyleId {
    page.style(|s| {
        s.display = display;
        s.inherited.border_collapse = BorderCollapse::Collapse;
        change(s);
    })
}

/// A table of one row of cells `(width, style)` and `height` tall, whose
/// boxes meet on the grid lines starting at (`origin`, `origin`), as layout
/// puts them; the table's own box includes its half border.
fn one_row(
    page: &mut TestPage,
    table: StyleId,
    row: StyleId,
    cells: &[(f32, StyleId)],
    height: f32,
    origin: f32,
) -> FragmentId {
    let mut x = 0.0;
    let mut kids = Vec::new();
    for &(width, style) in cells {
        let cell = page.boxed(None, style, (width, height), &[]);
        kids.push(at(x, 0.0, cell));
        x += width;
    }
    let group_style = part(page, Display::TableRowGroup, |_| {});
    let row = page.boxed(None, row, (x, height), &kids);
    let group = page.boxed(None, group_style, (x, height), &[at(0.0, 0.0, row)]);
    let table = page.boxed_with(
        None,
        table,
        (x + 2.0 * origin, height + 2.0 * origin),
        BoxEdges::default(),
        &[at(origin, origin, group)],
    );
    let plain = page.style(|_| {});
    page.boxed(None, plain, (200.0, 100.0), &[at(0.0, 0.0, table)])
}

/// The text of a solid segment: a border with one side, `thickness` wide.
fn solid_line(rect: &str, horizontal: bool, thickness: f32, color: &str) -> String {
    let (widths, colors, styles) = if horizontal {
        (
            format!("{thickness} 0 0 0"),
            format!("{color} #00000000 #00000000 #00000000"),
            "Solid None None None",
        )
    } else {
        (
            format!("0 0 0 {thickness}"),
            format!("#00000000 #00000000 #00000000 {color}"),
            "None None None Solid",
        )
    };
    format!(
        "Border {{ rect: [{rect}], radii: [0x0, 0x0, 0x0, 0x0], widths: <{widths}>, colors: <{colors}>, styles: <{styles}> }}"
    )
}

#[test]
fn the_wider_cell_border_is_drawn_whole_across_the_shared_edge() {
    let mut page = TestPage::new();
    let table = part(&mut page, Display::Table, |_| {});
    let row = part(&mut page, Display::TableRow, |_| {});
    let wide = part(&mut page, Display::TableCell, |s| {
        border(s, 4.0, LineStyle::Solid, RED);
    });
    let narrow = part(&mut page, Display::TableCell, |s| {
        border(s, 2.0, LineStyle::Solid, BLUE);
    });
    let root = one_row(
        &mut page,
        table,
        row,
        &[(50.0, wide), (50.0, narrow)],
        30.0,
        2.0,
    );
    // Grid lines at x = 2, 52, 102 and y = 2, 32. Red wins the middle and
    // its own outer edges; the blue ones are 2 wide and drawn first, so red
    // is over them where they meet. At the table's edge every segment
    // reaches half the width of the ones it meets (Chrome's corners on
    // `table-collapse-part-borders`).
    assert_eq!(
        page.render(root),
        lines(&[
            "size 800 600",
            &solid_line("101 1 2 32", false, 2.0, "#0000ffff"),
            &solid_line("50 1 53 2", true, 2.0, "#0000ffff"),
            &solid_line("50 31 53 2", true, 2.0, "#0000ffff"),
            &solid_line("0 0 4 34", false, 4.0, "#ff0000ff"),
            &solid_line("50 0 4 34", false, 4.0, "#ff0000ff"),
            &solid_line("0 0 54 4", true, 4.0, "#ff0000ff"),
            &solid_line("0 30 54 4", true, 4.0, "#ff0000ff"),
        ])
    );
}

#[test]
fn a_row_wins_an_edge_its_cells_do_not_have() {
    let mut page = TestPage::new();
    let table = part(&mut page, Display::Table, |_| {});
    let row = part(&mut page, Display::TableRow, |s| {
        s.border_width.bottom = 3.0;
        s.border_style.bottom = LineStyle::Solid;
        s.border_color.bottom = GREEN;
    });
    let cell = part(&mut page, Display::TableCell, |_| {});
    let root = one_row(
        &mut page,
        table,
        row,
        &[(50.0, cell), (50.0, cell)],
        30.0,
        0.0,
    );
    // Centred on the row's bottom line, y = 30; no vertical to reach over.
    assert_eq!(
        page.render(root),
        lines(&[
            "size 800 600",
            &solid_line("0 28.5 50 3", true, 3.0, "#008000ff"),
            &solid_line("50 28.5 50 3", true, 3.0, "#008000ff"),
        ])
    );
}

#[test]
fn borders_come_after_every_cell_background() {
    let mut page = TestPage::new();
    let table = part(&mut page, Display::Table, |_| {});
    let row = part(&mut page, Display::TableRow, |_| {});
    let cell = part(&mut page, Display::TableCell, |s| {
        s.background_color = BLUE;
        s.border_width.right = 2.0;
        s.border_style.right = LineStyle::Solid;
        s.border_color.right = RED;
    });
    let root = one_row(
        &mut page,
        table,
        row,
        &[(20.0, cell), (20.0, cell)],
        10.0,
        0.0,
    );
    // The first cell's right border is half over the second cell, whose
    // background is drawn after the first's: it must not hide it.
    assert_eq!(
        page.render(root),
        lines(&[
            "size 800 600",
            "Rect { rect: [0 0 20 10], radii: [0x0, 0x0, 0x0, 0x0], color: #0000ffff }",
            "Rect { rect: [20 0 20 10], radii: [0x0, 0x0, 0x0, 0x0], color: #0000ffff }",
            &solid_line("19 0 2 10", false, 2.0, "#ff0000ff"),
            &solid_line("39 0 2 10", false, 2.0, "#ff0000ff"),
        ])
    );
}

#[test]
fn a_separate_table_still_draws_its_cells_borders_itself() {
    let mut page = TestPage::new();
    let table = page.style(|s| s.display = Display::Table);
    let row = page.style(|s| s.display = Display::TableRow);
    let cell = page.style(|s| {
        s.display = Display::TableCell;
        border(s, 2.0, LineStyle::Solid, RED);
    });
    let cell_box = page.boxed_with(
        None,
        cell,
        (20.0, 10.0),
        BoxEdges {
            border: crate::geom::Edges {
                top: 2.0,
                right: 2.0,
                bottom: 2.0,
                left: 2.0,
            },
            ..BoxEdges::default()
        },
        &[],
    );
    let row_box = page.boxed(None, row, (20.0, 10.0), &[at(0.0, 0.0, cell_box)]);
    let table_box = page.boxed(None, table, (20.0, 10.0), &[at(0.0, 0.0, row_box)]);
    assert_eq!(
        page.render(table_box),
        lines(&[
            "size 800 600",
            "Border { rect: [0 0 20 10], radii: [0x0, 0x0, 0x0, 0x0], widths: <2 2 2 2>, colors: <#ff0000ff #ff0000ff #ff0000ff #ff0000ff>, styles: <Solid Solid Solid Solid> }",
        ])
    );
}
