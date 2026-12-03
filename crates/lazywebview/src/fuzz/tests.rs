use super::*;
use crate::display_list::DisplayListBuilder;
use crate::display_list::{DisplayList, Item};
use crate::geom::{Color, Radii};
use crate::geom::{Rect, Size};

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

fn fill(rect: Rect) -> Item {
    Item::Rect {
        rect,
        radii: Radii::default(),
        color: Color::default(),
    }
}

fn push(rect: Rect) -> Item {
    Item::PushClip {
        rect,
        radii: Radii::default(),
    }
}

const VIEWPORT: Size = Size {
    width: 100.0,
    height: 100.0,
};

fn list_of(items: Vec<Item>) -> DisplayList {
    let mut builder = DisplayListBuilder::new(Size {
        width: 100.0,
        height: 1000.0,
    });
    for item in items {
        builder.push(item);
    }
    builder.build()
}

#[test]
fn a_well_formed_list_passes() {
    let list = list_of(vec![
        fill(rect(0.0, 0.0, 100.0, 50.0)),
        push(rect(0.0, 200.0, 100.0, 100.0)),
        fill(rect(0.0, 250.0, 10.0, 10.0)),
        fill(rect(0.0, 900.0, 10.0, 10.0)),
        Item::PopClip,
    ]);
    assert_eq!(check_list(&list, VIEWPORT), Ok(()));
}

#[test]
fn an_empty_list_passes() {
    assert_eq!(check_list(&DisplayList::default(), Size::default()), Ok(()));
}

#[test]
fn unbalanced_clips_are_caught() {
    assert!(check_items(&[push(rect(0.0, 0.0, 1.0, 1.0))], 0).is_err());
    assert!(check_items(&[Item::PopClip], 0).is_err());
    assert!(check_items(&[Item::PopClip, push(rect(0.0, 0.0, 1.0, 1.0))], 0).is_err());
    assert!(check_items(&[push(rect(0.0, 0.0, 1.0, 1.0)), Item::PopClip], 0).is_ok());
}

#[test]
fn non_finite_numbers_are_caught() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(check_items(&[fill(rect(bad, 0.0, 1.0, 1.0))], 0).is_err());
        assert!(check_items(&[fill(rect(0.0, 0.0, 1.0, bad))], 0).is_err());
        let radii = [Size {
            width: bad,
            height: 0.0,
        }; 4];
        let item = Item::Rect {
            rect: rect(0.0, 0.0, 1.0, 1.0),
            radii,
            color: Color::default(),
        };
        assert!(check_items(&[item], 0).is_err());
    }
}

#[test]
fn bad_gradient_stops_and_image_indices_are_caught() {
    let gradient = |offset| Item::Gradient {
        rect: rect(0.0, 0.0, 1.0, 1.0),
        radii: Radii::default(),
        angle: 90.0,
        stops: vec![(0.0, Color::default()), (offset, Color::default())],
    };
    assert!(check_items(&[gradient(1.0)], 0).is_ok());
    assert!(check_items(&[gradient(1.5)], 0).is_err());
    assert!(check_items(&[gradient(f32::NAN)], 0).is_err());
    let image = Item::Image {
        image: 0,
        dest: rect(0.0, 0.0, 1.0, 1.0),
        radii: Radii::default(),
        alpha: 255,
    };
    assert!(check_items(std::slice::from_ref(&image), 1).is_ok());
    assert!(check_items(&[image], 0).is_err());
}

#[test]
fn a_page_smaller_than_the_viewport_is_caught() {
    let list = DisplayListBuilder::new(Size {
        width: 100.0,
        height: 50.0,
    })
    .build();
    assert!(check_list(&list, VIEWPORT).is_err());
}

#[test]
fn the_brute_force_filter_follows_clips() {
    let items = [
        push(rect(0.0, 100.0, 50.0, 50.0)),
        fill(rect(0.0, 0.0, 50.0, 500.0)),
        fill(rect(0.0, 300.0, 50.0, 10.0)),
        Item::PopClip,
        fill(rect(0.0, 300.0, 50.0, 10.0)),
        fill(rect(0.0, f32::NAN, 50.0, 10.0)),
    ];
    let seen = |top, bottom| -> Vec<bool> {
        expected_visible(&items, top, bottom)
            .into_iter()
            .map(|(must, _)| must)
            .collect()
    };
    assert_eq!(seen(0.0, 10.0), [false, false, false, false, false, false]);
    assert_eq!(seen(120.0, 130.0), [true, true, false, true, false, false]);
    assert_eq!(
        seen(305.0, 306.0),
        [false, false, false, false, true, false]
    );
}

#[test]
fn visible_agrees_with_the_filter_on_random_lists() {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = move |n: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n) as f32
    };
    for _ in 0..50 {
        let mut items = Vec::new();
        let mut open = 0;
        for _ in 0..300 {
            let r = rect(next(100), next(1000), next(100), next(300));
            match next(6) as u32 {
                0 => {
                    items.push(push(r));
                    open += 1;
                }
                1 if open > 0 => {
                    items.push(Item::PopClip);
                    open -= 1;
                }
                _ => items.push(fill(r)),
            }
        }
        assert_eq!(
            check_list(
                &list_of(items),
                Size {
                    width: 100.0,
                    height: 200.0
                }
            ),
            Ok(())
        );
    }
}

#[test]
fn the_parser_wrappers_measure_a_document() {
    let stats = parse_html("<p>x");
    assert!(stats.nodes >= 1);
    assert!(stats.depth <= MAX_DOM_DEPTH + 1);
    let _ = parse_stylesheet("p{color:red}");
    let _ = parse_style_attribute("color:red");
}
