//! Image sizing against `inline-images` and `inline-images-unloaded`
//! (Chrome's boxes in `corpus/micro/ref/`), the §10.4 table, and
//! `object-fit`.

use super::size::{Constraints, Natural, object_fit, used_size};
use crate::dom::{LocalName, NodeId, known};
use crate::geom::{Rect, Size};
use crate::layout::block::fixture::{Page, TestHost, box_of, percent, px};
use crate::layout::block::sizing;
use crate::layout::context::{Laid, Sizing, Space};
use crate::limits::MAX_COORDINATE;
use crate::style::computed::{LengthAuto, LengthPercentage, MaxSize};
use crate::style::{ComputedStyle, Display};

/// `tools/extract.py`'s 1×1 placeholder, which the harness host loads.
const PLACEHOLDER: &str = "placeholder.gif";
const BROKEN: &str = "broken.gif";

fn host() -> TestHost {
    TestHost {
        images: vec![(
            PLACEHOLDER,
            Size {
                width: 1.0,
                height: 1.0,
            },
        )],
        image_queries: 0,
    }
}

fn inline_space(width: f32) -> Space {
    Space {
        containing_width: width,
        available_width: width,
        containing_height: None,
        sizing: Sizing::FitContent,
    }
}

/// Lays out each image as inline layout would (an atomic inline in a line
/// `width` wide), and says which ones depend on their natural size.
fn lay_out_images(page: &Page, images: &[NodeId], width: f32) -> Vec<(Laid, bool)> {
    page.with_context(&mut host(), |cx| {
        images
            .iter()
            .map(|&image| {
                let laid = cx.layout(box_of(cx.boxes, image), inline_space(width));
                (laid, cx.fragments.depends_on_image(image))
            })
            .collect()
    })
}

fn image(
    page: &mut Page,
    parent: NodeId,
    attributes: &[(LocalName, &str)],
    style: impl FnOnce(&mut ComputedStyle),
) -> NodeId {
    page.element_with(parent, known::IMG, attributes, style)
}

fn size(laid: &Laid) -> [f32; 2] {
    [laid.size.width, laid.size.height]
}

/// `inline-images`, the `width: 200px` div: `width=600` capped by
/// `max-width: 100%` keeps the ratio, `height=30` alone gives the width,
/// and no size at all is the natural 1×1.
#[test]
fn loaded_images_keep_their_ratio() {
    let mut page = Page::new();
    let body = page.body;
    let src = [(known::SRC, PLACEHOLDER)];
    let capped = image(&mut page, body, &src, |s| {
        s.width = px(600.0);
        s.max_width = MaxSize::Length(LengthPercentage {
            px: 0.0,
            percent: 100.0,
        });
    });
    let tall = image(&mut page, body, &src, |s| s.height = px(30.0));
    let natural = image(
        &mut page,
        body,
        &[(known::SRC, PLACEHOLDER), (known::ALT, "alt text")],
        |_| {},
    );
    let fixed = image(&mut page, body, &src, |s| {
        s.width = px(40.0);
        s.height = px(20.0);
    });
    let laid = lay_out_images(&page, &[capped, tall, natural, fixed], 200.0);
    let sizes: Vec<_> = laid.iter().map(|(l, _)| size(l)).collect();
    assert_eq!(
        sizes,
        [[200.0, 200.0], [30.0, 30.0], [1.0, 1.0], [40.0, 20.0]]
    );
    let depends: Vec<_> = laid.iter().map(|&(_, d)| d).collect();
    assert_eq!(depends, [true, true, true, false]);
    assert!(laid.iter().all(|(l, _)| l.baselines.is_none()));
}

/// `inline-images`: `display: block; width: 100%; height: 80px` in the
/// 200 px div, laid out by block layout.
#[test]
fn a_block_image_is_placed_by_block_layout() {
    let mut page = Page::new();
    let body = page.body;
    let div = page.element(body, known::DIV, |s| s.width = px(200.0));
    let block = image(&mut page, div, &[(known::SRC, PLACEHOLDER)], |s| {
        s.display = Display::Block;
        s.width = percent(100.0);
        s.height = px(80.0);
    });
    let centred = image(&mut page, div, &[(known::SRC, PLACEHOLDER)], |s| {
        s.display = Display::Block;
        s.width = px(50.0);
        s.margin.left = LengthAuto::Auto;
        s.margin.right = LengthAuto::Auto;
    });
    let laid = page.lay_out_with(800.0, &mut host());
    laid.assert_box(block, [8.0, 8.0, 200.0, 80.0]);
    laid.assert_box(centred, [83.0, 88.0, 50.0, 50.0]);
}

/// `inline-images-unloaded`: alt text is a 16 px icon and the text, one
/// line high, whatever `width`/`height` say; without alt text the box is
/// the attributes', or the 16 px icon.
#[test]
fn unloaded_images_show_alt_text_or_the_icon() {
    let mut page = Page::new();
    let p = page.element(page.body, known::P, |_| {});
    let sized_alt = image(
        &mut page,
        p,
        &[(known::SRC, BROKEN), (known::ALT, "alt text")],
        |s| {
            s.width = px(100.0);
            s.height = px(50.0);
        },
    );
    let alt = image(
        &mut page,
        p,
        &[(known::SRC, BROKEN), (known::ALT, "alt only")],
        |_| {},
    );
    let sized = image(&mut page, p, &[(known::SRC, BROKEN)], |s| {
        s.width = px(40.0);
        s.height = px(40.0);
    });
    let bare = image(&mut page, p, &[(known::SRC, BROKEN)], |_| {});
    let no_src = image(&mut page, p, &[(known::ALT, "no src")], |_| {});
    let images = [sized_alt, alt, sized, bare, no_src];
    let laid = lay_out_images(&page, &images, 784.0);
    let sizes: Vec<_> = laid.iter().map(|(l, _)| size(l)).collect();
    assert_eq!(
        sizes,
        [
            [144.0, 16.0],
            [144.0, 16.0],
            [40.0, 40.0],
            [16.0, 16.0],
            [112.0, 16.0]
        ]
    );
    let baseline = laid.first().and_then(|(l, _)| l.baselines);
    // LwFixed's 12.8 px ascent, rounded as inline layout rounds it.
    assert_eq!(baseline.map(|b| b.first), Some(13.0));
    let depends: Vec<_> = laid.iter().map(|&(_, d)| d).collect();
    assert_eq!(depends, [true, true, false, true, true]);
}

/// In quirks mode Chrome keeps the box of an unloaded image with alt text
/// whose `width` and `height` are both set; with one of them, the other
/// copies it (`inline-images-unloaded-quirks`).
#[test]
fn quirks_mode_keeps_the_size_of_an_unloaded_image() {
    let mut page = Page::new().quirks();
    let p = page.element(page.body, known::P, |_| {});
    let alt = [(known::SRC, BROKEN), (known::ALT, "alt text")];
    let sized = image(&mut page, p, &alt, |s| {
        s.width = px(100.0);
        s.height = px(50.0);
    });
    let wide = image(&mut page, p, &alt, |s| s.width = px(100.0));
    let laid = lay_out_images(&page, &[sized, wide], 784.0);
    let sizes: Vec<_> = laid.iter().map(|(l, _)| size(l)).collect();
    assert_eq!(sizes, [[100.0, 50.0], [100.0, 100.0]]);
    // The fallback box takes the `height` again, so the baseline is the
    // content's bottom (`inline-images-unloaded-sized-baseline`).
    let first = laid.first().and_then(|(l, _)| l.baselines);
    assert_eq!(first.map(|b| b.first), Some(50.0));
    // The copied side is not the page's: the image's arrival resizes it.
    let depends: Vec<_> = laid.iter().map(|&(_, d)| d).collect();
    assert_eq!(depends, [false, true]);
}

/// Intrinsic sizing and layout both need the natural size; the host is
/// asked once per image.
#[test]
fn the_host_is_asked_for_each_image_once() {
    let mut page = Page::new();
    let body = page.body;
    let loaded = image(&mut page, body, &[(known::SRC, PLACEHOLDER)], |_| {});
    let broken = image(&mut page, body, &[(known::SRC, BROKEN)], |_| {});
    let mut host = host();
    page.with_context(&mut host, |cx| {
        for node in [loaded, broken] {
            let id = box_of(cx.boxes, node);
            cx.intrinsic_widths(id);
            cx.layout(id, inline_space(800.0));
        }
    });
    assert_eq!(host.image_queries, 2);
}

/// A fixed-size image's box ignores its natural size, but its intrinsic
/// widths do not: a column sized by them must be laid out again when the
/// image arrives.
#[test]
fn intrinsic_sizing_depends_on_the_natural_size() {
    let mut page = Page::new();
    let body = page.body;
    let fixed = image(&mut page, body, &[(known::SRC, BROKEN)], |s| {
        s.width = percent(100.0);
        s.height = px(20.0);
    });
    let depends = page.with_context(&mut host(), |cx| {
        cx.intrinsic_widths(box_of(cx.boxes, fixed));
        cx.fragments.depends_on_image(fixed)
    });
    assert!(depends);
}

/// `inline-images-unloaded`'s banner: a block-level image with alt text
/// is sized like a block, one line high.
#[test]
fn a_block_level_unloaded_image_is_a_block_of_alt_text() {
    let mut page = Page::new();
    let body = page.body;
    let cell = page.element(body, known::DIV, |s| s.width = px(300.0));
    let banner = image(
        &mut page,
        cell,
        &[(known::SRC, BROKEN), (known::ALT, "Banner")],
        |s| {
            s.display = Display::Block;
            s.width = px(300.0);
            s.max_width = MaxSize::Length(LengthPercentage {
                px: 0.0,
                percent: 100.0,
            });
        },
    );
    let laid = page.lay_out_with(800.0, &mut host());
    laid.assert_box(banner, [8.0, 8.0, 300.0, 16.0]);
}

#[test]
fn intrinsic_widths_ignore_the_images_own_width() {
    let mut page = Page::new();
    let body = page.body;
    let image = image(&mut page, body, &[(known::SRC, PLACEHOLDER)], |s| {
        s.width = px(500.0);
        s.height = px(30.0);
        s.max_width = MaxSize::Length(LengthPercentage::px(10.0));
        s.padding.left = LengthPercentage::px(2.0);
    });
    page.with_context(&mut host(), |cx| {
        let widths = cx.intrinsic_widths(box_of(cx.boxes, image));
        assert_eq!((widths.min, widths.max), (32.0, 32.0));
    });
}

/// A percentage `max-width` lets an image shrink to nothing in intrinsic
/// sizing (CSS Sizing 3 "compressible"): what keeps `max-width: 100%`
/// images from widening narrow table cells.
#[test]
fn a_percentage_max_width_makes_an_image_compressible() {
    let mut page = Page::new();
    let body = page.body;
    let image = image(&mut page, body, &[(known::SRC, PLACEHOLDER)], |s| {
        s.width = px(600.0);
        s.max_width = MaxSize::Length(LengthPercentage {
            px: 0.0,
            percent: 100.0,
        });
    });
    page.with_context(&mut host(), |cx| {
        let contribution = sizing::contribution(cx, box_of(cx.boxes, image));
        assert_eq!((contribution.min, contribution.max), (0.0, 600.0));
    });
}

/// Intrinsic sizing agrees with layout: a border-box height is taken off
/// its padding before the ratio gives the width, and an inline image shown
/// as alt text contributes its content, not its `width`.
#[test]
fn intrinsic_sizes_match_the_laid_out_box() {
    let mut page = Page::new();
    let body = page.body;
    let padded = image(&mut page, body, &[(known::SRC, "wide.png")], |s| {
        s.box_sizing = crate::style::BoxSizing::BorderBox;
        s.height = px(100.0);
        s.padding = crate::layout::block::fixture::sides(LengthPercentage::px(10.0));
    });
    let logo = image(
        &mut page,
        body,
        &[(known::SRC, BROKEN), (known::ALT, "Logo")],
        |s| {
            s.width = px(600.0);
        },
    );
    let mut host = host();
    host.images.push((
        "wide.png",
        Size {
            width: 200.0,
            height: 100.0,
        },
    ));
    page.with_context(&mut host, |cx| {
        let padded = box_of(cx.boxes, padded);
        let laid = cx.layout(padded, inline_space(784.0));
        let widths = sizing::contribution(cx, padded);
        assert_eq!(
            (laid.size.width, widths.min, widths.max),
            (180.0, 180.0, 180.0)
        );
        // The text wraps under the icon: min-content is the widest word
        // (`inline-images-alt-wrap`'s table cell).
        let logo = sizing::contribution(cx, box_of(cx.boxes, logo));
        assert_eq!((logo.min, logo.max), (64.0, 80.0));
    });
}

fn constraints() -> Constraints {
    Constraints {
        width: None,
        height: None,
        min_width: 0.0,
        max_width: MAX_COORDINATE,
        min_height: 0.0,
        max_height: MAX_COORDINATE,
    }
}

#[test]
fn min_and_max_keep_the_ratio_by_css_2_1s_table() {
    let natural = Natural::of(Size {
        width: 400.0,
        height: 200.0,
    });
    let with = |change: fn(&mut Constraints)| {
        let mut c = constraints();
        change(&mut c);
        let size = used_size(natural, &c);
        [size.width, size.height]
    };
    assert_eq!(with(|_| {}), [400.0, 200.0]);
    assert_eq!(with(|c| c.max_width = 100.0), [100.0, 50.0]);
    assert_eq!(with(|c| c.max_height = 100.0), [200.0, 100.0]);
    assert_eq!(with(|c| c.min_width = 800.0), [800.0, 400.0]);
    assert_eq!(with(|c| c.min_height = 300.0), [600.0, 300.0]);
    assert_eq!(
        with(|c| {
            c.max_width = 100.0;
            c.max_height = 100.0;
        }),
        [100.0, 50.0]
    );
    assert_eq!(
        with(|c| {
            c.max_width = 100.0;
            c.min_height = 300.0;
        }),
        [100.0, 300.0]
    );
    assert_eq!(with(|c| c.width = Some(100.0)), [100.0, 50.0]);
    assert_eq!(with(|c| c.height = Some(100.0)), [200.0, 100.0]);
}

#[test]
fn missing_natural_sizes_fall_back_to_300_by_150() {
    let size = used_size(Natural::default(), &constraints());
    assert_eq!([size.width, size.height], [300.0, 150.0]);
    let huge = Natural::of(Size {
        width: f32::INFINITY,
        height: f32::NAN,
    });
    let size = used_size(huge, &constraints());
    assert!(size.width.is_finite() && size.height.is_finite());
}

#[test]
fn object_fit_contains_covers_and_centres() {
    let content = Rect {
        x: 10.0,
        y: 10.0,
        width: 200.0,
        height: 100.0,
    };
    let natural = Size {
        width: 100.0,
        height: 100.0,
    };
    let rect = |fit| {
        let r = object_fit(fit, content, natural);
        [r.x, r.y, r.width, r.height]
    };
    use crate::style::ObjectFit;
    assert_eq!(rect(ObjectFit::Fill), [10.0, 10.0, 200.0, 100.0]);
    assert_eq!(rect(ObjectFit::Contain), [60.0, 10.0, 100.0, 100.0]);
    assert_eq!(rect(ObjectFit::Cover), [10.0, -40.0, 200.0, 200.0]);
    assert_eq!(rect(ObjectFit::None), [60.0, 10.0, 100.0, 100.0]);
    assert_eq!(rect(ObjectFit::ScaleDown), [60.0, 10.0, 100.0, 100.0]);
    let empty = object_fit(ObjectFit::Cover, content, Size::default());
    assert_eq!(empty, content);
}

/// A block-level stand-in is as wide as a block, a width that is not the
/// page's: the image's arrival must still resize it
/// (`inline-images-unloaded-block`).
#[test]
fn a_block_level_stand_in_fills_and_waits_for_its_image() {
    let mut page = Page::new();
    let body = page.body;
    let alt = [(known::SRC, BROKEN), (known::ALT, "")];
    let block = image(&mut page, body, &alt, |s| {
        s.display = Display::Block;
        s.height = px(10.0);
    });
    let laid = lay_out_images(&page, &[block], 784.0);
    let sizes: Vec<_> = laid.iter().map(|(l, _)| size(l)).collect();
    assert_eq!(sizes, [[784.0, 10.0]]);
    assert!(laid.first().is_some_and(|&(_, depends)| depends));
}
