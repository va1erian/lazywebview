//! Painting order: appendix E's layers, tables, hidden boxes.

use super::support::{TestPage, at, lines};
use crate::geom::Color;
use crate::style::{Display, Float, Visibility};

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

#[test]
fn block_backgrounds_come_before_floats_and_floats_before_inline_content() {
    let mut page = TestPage::new();
    let red = page.style(|s| s.background_color = RED);
    let green = page.style(|s| s.background_color = GREEN);
    let blue = page.style(|s| {
        s.background_color = BLUE;
        s.float = Float::Left;
    });
    let plain = page.style(|_| {});
    let a_text = page.text(plain, "a");
    let a_line = page.line(plain, 16.0, false, &[at(0.0, 0.0, a_text)]);
    let a = page.boxed(None, red, (200.0, 20.0), &[at(0.0, 0.0, a_line)]);
    let f_text = page.text(plain, "f");
    let f_line = page.line(plain, 16.0, false, &[at(0.0, 0.0, f_text)]);
    let float = page.boxed(None, blue, (50.0, 20.0), &[at(0.0, 0.0, f_line)]);
    let b_text = page.text(plain, "b");
    let b_line = page.line(plain, 16.0, false, &[at(0.0, 0.0, b_text)]);
    let b = page.boxed(None, green, (200.0, 20.0), &[at(0.0, 0.0, b_line)]);
    let root = page.boxed(
        None,
        plain,
        (200.0, 40.0),
        &[at(0.0, 0.0, a), at(0.0, 0.0, float), at(0.0, 20.0, b)],
    );
    // Both blocks' backgrounds first, then the float whole (its background,
    // its text), then the text of the blocks around it.
    assert_eq!(
        page.render(root),
        lines(&[
            "size 800 600",
            "Rect { rect: [0 0 200 20], radii: [0x0, 0x0, 0x0, 0x0], color: #ff0000ff }",
            "Rect { rect: [0 20 200 20], radii: [0x0, 0x0, 0x0, 0x0], color: #008000ff }",
            "Rect { rect: [0 0 50 20], radii: [0x0, 0x0, 0x0, 0x0], color: #0000ffff }",
            "text 0 0 w=16 base=12.8 font=7 size=16 ls=0 ws=0 #000000ff \"f\"",
            "text 0 0 w=16 base=12.8 font=7 size=16 ls=0 ws=0 #000000ff \"a\"",
            "text 0 20 w=16 base=32.8 font=7 size=16 ls=0 ws=0 #000000ff \"b\"",
        ])
    );
}

#[test]
fn an_inline_block_is_painted_whole_in_the_inline_layer() {
    let mut page = TestPage::new();
    let plain = page.style(|_| {});
    let red = page.style(|s| {
        s.display = Display::InlineBlock;
        s.background_color = RED;
    });
    let x = page.text(plain, "x");
    let y = page.text(plain, "y");
    let y_line = page.line(plain, 16.0, false, &[at(0.0, 0.0, y)]);
    let inline_block = page.boxed(None, red, (30.0, 16.0), &[at(0.0, 0.0, y_line)]);
    let z = page.text(plain, "z");
    let line = page.line(
        plain,
        100.0,
        false,
        &[
            at(0.0, 0.0, x),
            at(16.0, 0.0, inline_block),
            at(46.0, 0.0, z),
        ],
    );
    let root = page.boxed(None, plain, (100.0, 16.0), &[at(0.0, 0.0, line)]);
    assert_eq!(
        page.render(root),
        lines(&[
            "size 800 600",
            "text 0 0 w=16 base=12.8 font=7 size=16 ls=0 ws=0 #000000ff \"x\"",
            "Rect { rect: [16 0 30 16], radii: [0x0, 0x0, 0x0, 0x0], color: #ff0000ff }",
            "text 16 0 w=16 base=12.8 font=7 size=16 ls=0 ws=0 #000000ff \"y\"",
            "text 46 0 w=16 base=12.8 font=7 size=16 ls=0 ws=0 #000000ff \"z\"",
        ])
    );
}

#[test]
fn table_layers_paint_before_cells_even_when_a_cell_spans_rows() {
    let mut page = TestPage::new();
    let plain = page.style(|_| {});
    let paint = |page: &mut TestPage, display, color| {
        page.style(|s| {
            s.display = display;
            s.background_color = color;
        })
    };
    let table_style = paint(&mut page, Display::Table, RED);
    let group_style = paint(&mut page, Display::TableRowGroup, GREEN);
    let row_style = paint(&mut page, Display::TableRow, BLUE);
    let cell_color = Color {
        r: 1,
        g: 2,
        b: 3,
        a: 255,
    };
    let cell_style = paint(&mut page, Display::TableCell, cell_color);
    // The first row's cell spans both rows; the second row's background
    // must not be painted over it.
    let tall = page.boxed(None, cell_style, (20.0, 40.0), &[]);
    let short = page.boxed(None, cell_style, (20.0, 20.0), &[]);
    let row1 = page.boxed(None, row_style, (40.0, 20.0), &[at(0.0, 0.0, tall)]);
    let row2 = page.boxed(None, row_style, (40.0, 20.0), &[at(20.0, 0.0, short)]);
    let group = page.boxed(
        None,
        group_style,
        (40.0, 40.0),
        &[at(0.0, 0.0, row1), at(0.0, 20.0, row2)],
    );
    let table = page.boxed(None, table_style, (40.0, 40.0), &[at(0.0, 0.0, group)]);
    let root = page.boxed(None, plain, (40.0, 40.0), &[at(0.0, 0.0, table)]);
    assert_eq!(
        page.render(root),
        lines(&[
            "size 800 600",
            "Rect { rect: [0 0 40 40], radii: [0x0, 0x0, 0x0, 0x0], color: #ff0000ff }",
            "Rect { rect: [0 0 40 40], radii: [0x0, 0x0, 0x0, 0x0], color: #008000ff }",
            "Rect { rect: [0 0 40 20], radii: [0x0, 0x0, 0x0, 0x0], color: #0000ffff }",
            "Rect { rect: [0 20 40 20], radii: [0x0, 0x0, 0x0, 0x0], color: #0000ffff }",
            "Rect { rect: [0 0 20 40], radii: [0x0, 0x0, 0x0, 0x0], color: #010203ff }",
            "Rect { rect: [20 20 20 20], radii: [0x0, 0x0, 0x0, 0x0], color: #010203ff }",
        ])
    );
}

#[test]
fn a_hidden_box_paints_nothing_but_a_visible_descendant_does() {
    let mut page = TestPage::new();
    let hidden = page.style(|s| {
        s.background_color = RED;
        s.inherited.visibility = Visibility::Hidden;
    });
    let shown = page.style(|s| s.background_color = GREEN);
    let inner = page.boxed(None, shown, (10.0, 10.0), &[]);
    let outer = page.boxed(None, hidden, (50.0, 50.0), &[at(5.0, 5.0, inner)]);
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
