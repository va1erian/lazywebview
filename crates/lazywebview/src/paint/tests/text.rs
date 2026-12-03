//! Text items, decorations, opacity.

use super::support::{TestPage, at, lines};
use crate::geom::Color;
use crate::style::{Display, TextDecorationLine, Visibility};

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

#[test]
fn a_text_fragment_is_one_item_with_its_spacing_and_colour() {
    let mut page = TestPage::new();
    let style = page.style(|s| {
        s.inherited.color = Color {
            r: 10,
            g: 20,
            b: 30,
            a: 255,
        };
        s.inherited.letter_spacing = 1.0;
        s.inherited.word_spacing = 2.0;
    });
    let text = page.text_justified(style, "a b", 16.0, 3.0);
    let line = page.line(style, 60.0, false, &[at(5.0, 2.0, text)]);
    let root = page.boxed(None, style, (200.0, 20.0), &[at(0.0, 0.0, line)]);
    // Word spacing 2 plus 3 from justification; the pen starts at the
    // fragment's x and the baseline is the line's top plus the ascent.
    assert_eq!(
        page.render(root),
        lines(&[
            "size 800 600",
            "text 5 2 w=48 base=14.8 font=7 size=16 ls=1 ws=5 #0a141eff \"a b\"",
        ])
    );
}

#[test]
fn decorations_are_rects_sized_and_placed_as_chrome_does() {
    let decorated = |size: f32| {
        let mut page = TestPage::new();
        let style = page.style(|s| {
            s.inherited.color = RED;
            s.text_decoration_line = TextDecorationLine {
                underline: true,
                overline: true,
                line_through: true,
            };
        });
        let text = page.text_sized(style, "ab", size);
        let line = page.line(style, 100.0, false, &[at(0.0, 0.0, text)]);
        let root = page.boxed(None, style, (200.0, 100.0), &[at(0.0, 0.0, line)]);
        page.render(root)
    };
    let rect =
        |x: &str| format!("Rect {{ rect: [{x}], radii: [0x0, 0x0, 0x0, 0x0], color: #ff0000ff }}");
    // 16 px, ascent 12.8: a 1 px underline at the baseline (13) plus 1, an
    // overline ending at the top of the text, a line-through centred 4.3 px
    // above the baseline. Underline and overline go behind the glyphs, the
    // line-through over them.
    assert_eq!(
        decorated(16.0),
        lines(&[
            "size 800 600",
            &rect("0 14 32 1"),
            &rect("0 -1 32 1"),
            "text 0 0 w=32 base=12.8 font=7 size=16 ls=0 ws=0 #ff0000ff \"ab\"",
            &rect("0 8 32 1"),
        ])
    );
    // 32 px, ascent 25.6: lines 3 px thick, the underline 2 px below the
    // baseline.
    assert_eq!(
        decorated(32.0),
        lines(&[
            "size 800 600",
            &rect("0 28 64 3"),
            &rect("0 -3 64 3"),
            "text 0 0 w=64 base=25.6 font=7 size=32 ls=0 ws=0 #ff0000ff \"ab\"",
            &rect("0 16 64 3"),
        ])
    );
}

#[test]
fn a_decoration_reaches_descendants_in_the_colour_of_the_box_that_set_it() {
    let mut page = TestPage::new();
    let underlined = page.style(|s| {
        s.inherited.color = BLUE;
        s.text_decoration_line.underline = true;
    });
    let span = page.style(|s| {
        s.display = Display::Inline;
        s.inherited.color = RED;
    });
    let block = page.style(|s| {
        s.display = Display::InlineBlock;
        s.inherited.color = RED;
    });
    let in_span = page.text(span, "a");
    let span_box = page.boxed(None, span, (16.0, 16.0), &[at(0.0, 0.0, in_span)]);
    let in_block = page.text(block, "b");
    let block_line = page.line(block, 16.0, false, &[at(0.0, 0.0, in_block)]);
    let block_box = page.boxed(None, block, (16.0, 16.0), &[at(0.0, 0.0, block_line)]);
    let line = page.line(
        underlined,
        40.0,
        false,
        &[at(0.0, 0.0, span_box), at(16.0, 0.0, block_box)],
    );
    let root = page.boxed(None, underlined, (100.0, 16.0), &[at(0.0, 0.0, line)]);
    // The span's text is underlined blue, though the text is red; the
    // inline-block's text is not underlined at all.
    assert_eq!(
        page.render(root),
        lines(&[
            "size 800 600",
            "Rect { rect: [0 14 16 1], radii: [0x0, 0x0, 0x0, 0x0], color: #0000ffff }",
            "text 0 0 w=16 base=12.8 font=7 size=16 ls=0 ws=0 #ff0000ff \"a\"",
            "text 16 0 w=16 base=12.8 font=7 size=16 ls=0 ws=0 #ff0000ff \"b\"",
        ])
    );
}

#[test]
fn hidden_text_is_not_drawn_and_not_selectable() {
    let mut page = TestPage::new();
    let style = page.style(|s| {
        s.inherited.visibility = Visibility::Hidden;
        s.text_decoration_line.underline = true;
    });
    let text = page.text(style, "x");
    let line = page.line(style, 16.0, false, &[at(0.0, 0.0, text)]);
    let root = page.boxed(None, style, (20.0, 20.0), &[at(0.0, 0.0, line)]);
    let list = page.list(root);
    assert!(list.items().is_empty());
    assert!(list.reading_order().is_empty());
}

#[test]
fn opacity_multiplies_down_the_tree_into_every_alpha() {
    let mut page = TestPage::new();
    let half = page.style(|s| s.opacity = 0.5);
    let inner = page.style(|s| {
        s.opacity = 0.5;
        s.background_color = RED;
        s.inherited.color = Color {
            r: 0,
            g: 0,
            b: 0,
            a: 200,
        };
    });
    let text = page.text(inner, "x");
    let line = page.line(inner, 16.0, false, &[at(0.0, 0.0, text)]);
    let child = page.boxed(None, inner, (20.0, 16.0), &[at(0.0, 0.0, line)]);
    let root = page.boxed(None, half, (20.0, 16.0), &[at(0.0, 0.0, child)]);
    // 0.5 * 0.5 of 255 is 64; of 200 it is 50.
    assert_eq!(
        page.render(root),
        lines(&[
            "size 800 600",
            "Rect { rect: [0 0 20 16], radii: [0x0, 0x0, 0x0, 0x0], color: #ff000040 }",
            "text 0 0 w=16 base=12.8 font=7 size=16 ls=0 ws=0 #00000032 \"x\"",
        ])
    );
}
