//! Clips, only where the page needs one; and images, which sit in them.

use super::support::{TestPage, at, edges, kinds, lines};
use crate::dom::known;
use crate::geom::Color;
use crate::layout::fragment::{BoxEdges, FragmentId};
use crate::style::computed::LengthPercentage;
use crate::style::{ComputedStyle, Display, ObjectFit, Overflow, StyleId, Visibility};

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

fn hidden(s: &mut ComputedStyle) {
    s.overflow_x = Overflow::Hidden;
    s.overflow_y = Overflow::Hidden;
}

fn radius(s: &mut ComputedStyle, px: f32) {
    s.border_radius = [[LengthPercentage::px(px); 2]; 4];
}

fn child_of(
    page: &mut TestPage,
    style: StyleId,
    size: (f32, f32),
    kid: FragmentId,
    at_x: f32,
) -> FragmentId {
    page.boxed(None, style, size, &[at(at_x, 0.0, kid)])
}

#[test]
fn overflow_hidden_whose_content_fits_has_no_clip() {
    let mut page = TestPage::new();
    let clipping = page.style(hidden);
    let red = page.style(|s| s.background_color = RED);
    let inside = page.boxed(None, red, (100.0, 50.0), &[]);
    let root = child_of(&mut page, clipping, (100.0, 50.0), inside, 0.0);
    assert_eq!(kinds(&page.list(root)), ["Rect"]);
}

#[test]
fn overflow_hidden_whose_content_sticks_out_clips_to_the_padding_box() {
    let mut page = TestPage::new();
    let clipping = page.style(|s| {
        hidden(s);
        s.background_color = BLUE;
    });
    let red = page.style(|s| s.background_color = RED);
    let wide = page.boxed(None, red, (100.0, 20.0), &[]);
    let border = BoxEdges {
        border: edges(4.0),
        ..BoxEdges::default()
    };
    let container = page.boxed_with(None, clipping, (60.0, 40.0), border, &[at(4.0, 4.0, wide)]);
    let plain = page.style(|_| {});
    let root = page.boxed(None, plain, (60.0, 40.0), &[at(10.0, 10.0, container)]);
    // The container's own background is outside its clip; the clip is the
    // padding box, inside the 4 px border.
    assert_eq!(
        page.render(root),
        lines(&[
            "size 800 600",
            "Rect { rect: [10 10 60 40], radii: [0x0, 0x0, 0x0, 0x0], color: #0000ffff }",
            "PushClip { rect: [14 14 52 32], radii: [0x0, 0x0, 0x0, 0x0] }",
            "  Rect { rect: [14 14 100 20], radii: [0x0, 0x0, 0x0, 0x0], color: #ff0000ff }",
            "PopClip",
        ])
    );
}

#[test]
fn rounded_corners_clip_with_the_inner_radii_even_when_the_content_fits() {
    let mut page = TestPage::new();
    let clipping = page.style(|s| {
        hidden(s);
        radius(s, 20.0);
    });
    let red = page.style(|s| s.background_color = RED);
    let inside = page.boxed(None, red, (100.0, 100.0), &[]);
    let border = BoxEdges {
        border: edges(4.0),
        ..BoxEdges::default()
    };
    let container = page.boxed_with(
        None,
        clipping,
        (108.0, 108.0),
        border,
        &[at(4.0, 4.0, inside)],
    );
    let plain = page.style(|_| {});
    let root = page.boxed(None, plain, (108.0, 108.0), &[at(0.0, 0.0, container)]);
    // 20 px less the 4 px border.
    assert_eq!(
        page.render(root),
        lines(&[
            "size 800 600",
            "PushClip { rect: [4 4 100 100], radii: [16x16, 16x16, 16x16, 16x16] }",
            "  Rect { rect: [4 4 100 100], radii: [0x0, 0x0, 0x0, 0x0], color: #ff0000ff }",
            "PopClip",
        ])
    );
}

#[test]
fn a_clip_with_nothing_inside_is_not_emitted() {
    let mut page = TestPage::new();
    let clipping = page.style(|s| {
        hidden(s);
        radius(s, 20.0);
    });
    let root = page.boxed(None, clipping, (100.0, 100.0), &[]);
    assert_eq!(kinds(&page.list(root)), Vec::<&str>::new());
}

#[test]
fn nested_clips_are_balanced_and_each_costs_one_pair() {
    let mut page = TestPage::new();
    let clipping = page.style(hidden);
    let red = page.style(|s| s.background_color = RED);
    let mut inner = page.boxed(None, red, (500.0, 10.0), &[]);
    // Each container is smaller than what it holds, so each one clips.
    for size in [50.0, 40.0, 30.0] {
        inner = child_of(&mut page, clipping, (size, size), inner, 0.0);
    }
    let list = page.list(inner);
    assert_eq!(
        kinds(&list),
        [
            "PushClip", "PushClip", "PushClip", "Rect", "PopClip", "PopClip", "PopClip"
        ]
    );
}

#[test]
fn a_hostile_nesting_of_clips_stays_balanced() {
    let mut page = TestPage::new();
    let clipping = page.style(|s| {
        hidden(s);
        radius(s, 5.0);
    });
    let red = page.style(|s| s.background_color = RED);
    let mut inner = page.boxed(None, red, (500.0, 10.0), &[]);
    for _ in 0..2_000 {
        inner = child_of(&mut page, clipping, (50.0, 50.0), inner, 0.0);
    }
    let list = page.list(inner);
    let mut depth = 0i32;
    for item in list.items() {
        match item {
            crate::display_list::Item::PushClip { .. } => depth += 1,
            crate::display_list::Item::PopClip => depth -= 1,
            _ => {}
        }
        assert!(depth >= 0);
    }
    assert_eq!(depth, 0);
}

fn image_page(
    page: &mut TestPage,
    src: &str,
    tweak: impl FnOnce(&mut ComputedStyle),
) -> (StyleId, crate::dom::NodeId) {
    let img = page.element(page.body, known::IMG, &[(known::SRC, src)]);
    let style = page.style(|s| {
        s.display = Display::Inline;
        tweak(s);
    });
    (style, img)
}

#[test]
fn an_image_in_a_rounded_overflow_hidden_box_is_clipped_by_the_box() {
    let mut page = TestPage::new();
    let (picture_style, img) = image_page(&mut page, "pic.png", |_| {});
    page.fragments.note_image_dependency(img);
    let picture = page.boxed(Some(img), picture_style, (100.0, 100.0), &[]);
    let round = page.style(|s| {
        hidden(s);
        s.border_radius = [[LengthPercentage {
            px: 0.0,
            percent: 50.0,
        }; 2]; 4];
    });
    let circle = child_of(&mut page, round, (100.0, 100.0), picture, 0.0);
    assert_eq!(
        page.render(circle),
        lines(&[
            "size 800 600",
            "PushClip { rect: [0 0 100 100], radii: [50x50, 50x50, 50x50, 50x50] }",
            "  Image { image: 0, dest: [0 0 100 100], radii: [0x0, 0x0, 0x0, 0x0], alpha: 255 }",
            "PopClip",
            "image pic.png relayout",
        ])
    );
}

#[test]
fn a_rounded_image_carries_its_own_radii_and_needs_no_clip() {
    let mut page = TestPage::new();
    let (style, img) = image_page(&mut page, "pic.png", |s| radius(s, 12.0));
    let picture = page.boxed_with(
        Some(img),
        style,
        (60.0, 60.0),
        BoxEdges {
            border: edges(2.0),
            padding: edges(2.0),
            ..BoxEdges::default()
        },
        &[],
    );
    let root = child_of(&mut page, style, (60.0, 60.0), picture, 0.0);
    // The content box is inside 2 px of border and 2 px of padding, and its
    // corners lose them too: 12 - 4 = 8. Backgrounds here would be nothing.
    let text = page.render(root);
    assert!(
        text.contains(
            "Image { image: 0, dest: [4 4 52 52], radii: [8x8, 8x8, 8x8, 8x8], alpha: 255 }"
        ),
        "{text}"
    );
    assert!(!text.contains("PushClip"), "{text}");
    // Layout did not use the natural size (nothing noted it): no relayout.
    assert!(text.ends_with("image pic.png\n"), "{text}");
}

#[test]
fn object_fit_places_the_picture_and_clips_what_overflows() {
    let render = |fit: ObjectFit| {
        let mut page = TestPage::new();
        page.natural_size("wide.png", 100.0, 50.0);
        let (style, img) = image_page(&mut page, "wide.png", |s| s.object_fit = fit);
        let picture = page.boxed(Some(img), style, (60.0, 60.0), &[]);
        let plain = page.style(|_| {});
        let root = child_of(&mut page, plain, (60.0, 60.0), picture, 0.0);
        page.render(root)
    };
    // contain: 100 x 50 into 60 x 60 is 60 x 30, centred vertically.
    assert!(
        render(ObjectFit::Contain).contains("Image { image: 0, dest: [0 15 60 30]"),
        "{}",
        render(ObjectFit::Contain)
    );
    assert!(!render(ObjectFit::Contain).contains("PushClip"));
    // cover: 120 x 60, centred horizontally, so it spills 30 px each side
    // and is cut to the content box.
    let cover = render(ObjectFit::Cover);
    assert!(cover.contains("PushClip { rect: [0 0 60 60]"), "{cover}");
    assert!(
        cover.contains("Image { image: 0, dest: [-30 0 120 60]"),
        "{cover}"
    );
    // none: the natural size, also cut.
    let none = render(ObjectFit::None);
    assert!(
        none.contains("Image { image: 0, dest: [-20 5 100 50]"),
        "{none}"
    );
    // scale-down: contain when the picture is bigger than the box.
    assert!(render(ObjectFit::ScaleDown).contains("dest: [0 15 60 30]"));
    // fill, and a picture of unknown size, stretch over the content box.
    assert!(render(ObjectFit::Fill).contains("dest: [0 0 60 60]"));
}

#[test]
fn an_image_that_is_hidden_is_listed_but_not_drawn_and_opacity_fades_it() {
    let mut page = TestPage::new();
    let (hidden_style, img) = image_page(&mut page, "h.png", |s| {
        s.inherited.visibility = Visibility::Hidden;
    });
    let picture = page.boxed(Some(img), hidden_style, (10.0, 10.0), &[]);
    let (faded_style, img) = image_page(&mut page, "f.png", |s| s.opacity = 0.25);
    let faded = page.boxed(Some(img), faded_style, (10.0, 10.0), &[]);
    let plain = page.style(|_| {});
    let root = page.boxed(
        None,
        plain,
        (20.0, 10.0),
        &[at(0.0, 0.0, picture), at(10.0, 0.0, faded)],
    );
    assert_eq!(
        page.render(root),
        lines(&[
            "size 800 600",
            "Image { image: 1, dest: [10 0 10 10], radii: [0x0, 0x0, 0x0, 0x0], alpha: 64 }",
            "image h.png",
            "image f.png",
        ])
    );
}

#[test]
fn a_clip_with_no_area_hides_its_content_instead_of_showing_it() {
    // The preheader trick: `max-height: 0; overflow: hidden`.
    let mut page = TestPage::new();
    let clipping = page.style(hidden);
    let red = page.style(|s| s.background_color = RED);
    let text = page.text(red, "hidden");
    let line = page.line(red, 96.0, false, &[at(0.0, 0.0, text)]);
    let block = page.boxed(None, red, (100.0, 16.0), &[at(0.0, 0.0, line)]);
    let root = child_of(&mut page, clipping, (100.0, 0.0), block, 0.0);
    assert_eq!(kinds(&page.list(root)), Vec::<&str>::new());
}

#[test]
fn a_zero_width_clip_hides_its_text_though_its_line_is_empty_too() {
    // `width: 0; height: 0; overflow: hidden`: the line box has the element's
    // style and no width, so it must not stand in for the clip.
    let mut page = TestPage::new();
    let clipping = page.style(hidden);
    let text = page.text(clipping, "zero");
    let line = page.line(clipping, 0.0, false, &[at(0.0, 0.0, text)]);
    let root = child_of(&mut page, clipping, (0.0, 0.0), line, 0.0);
    assert_eq!(kinds(&page.list(root)), Vec::<&str>::new());
}

#[test]
fn floated_and_inline_block_images_are_drawn() {
    for display in [Display::Block, Display::InlineBlock] {
        let mut page = TestPage::new();
        let (style, img) = image_page(&mut page, "f.png", |s| {
            s.display = display;
            if display == Display::Block {
                s.float = crate::style::Float::Left;
            }
        });
        let picture = page.boxed(Some(img), style, (10.0, 10.0), &[]);
        let plain = page.style(|_| {});
        let root = child_of(&mut page, plain, (10.0, 10.0), picture, 0.0);
        assert_eq!(kinds(&page.list(root)), ["Image"], "{display:?}");
    }
}

#[test]
fn a_clipping_table_draws_its_cells_inside_the_clip() {
    let mut page = TestPage::new();
    let table = page.style(|s| {
        s.display = Display::Table;
        hidden(s);
        radius(s, 8.0);
    });
    let cell = page.style(|s| {
        s.display = Display::TableCell;
        s.background_color = RED;
    });
    let cell_box = page.boxed(None, cell, (40.0, 20.0), &[]);
    let root = child_of(&mut page, table, (40.0, 20.0), cell_box, 0.0);
    assert_eq!(kinds(&page.list(root)), ["PushClip", "Rect", "PopClip"]);
}
