use super::*;
use crate::geom::Color;

/// A deterministic generator: the same seed gives the same lists on every
/// machine, with no dependency.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }

    fn float(&mut self, max: f32) -> f32 {
        (self.below(1 << 20) as f32 / (1 << 20) as f32) * max
    }
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

fn fill(r: Rect) -> Item {
    Item::Rect {
        rect: r,
        radii: Radii::default(),
        color: Color::default(),
    }
}

fn push(r: Rect) -> Item {
    Item::PushClip {
        rect: r,
        radii: Radii::default(),
    }
}

fn random_list(random: &mut Lcg) -> DisplayList {
    let mut builder = DisplayListBuilder::new(Size {
        width: 800.0,
        height: 5000.0,
    });
    let mut depth = 0;
    for _ in 0..400 {
        let r = rect(
            random.float(800.0),
            random.float(5000.0),
            random.float(300.0),
            random.float(400.0),
        );
        match random.below(10) {
            0 | 1 if depth < 6 => {
                builder.push(push(r));
                depth += 1;
            }
            2 | 3 if depth > 0 => {
                builder.push(Item::PopClip);
                depth -= 1;
            }
            4 => {
                builder.push(fill(rect(f32::NAN, r.y, r.width, r.height)));
            }
            5 if depth < 6 => {
                builder.push(push(rect(r.x, r.y, f32::INFINITY, r.height)));
                depth += 1;
            }
            _ => {
                builder.push(fill(r));
            }
        }
    }
    builder.build()
}

/// The vertical span of `r`, or `None` if any of its numbers is not finite.
fn rows(r: Rect) -> Option<(f32, f32)> {
    let numbers = [r.x, r.y, r.width, r.height, r.y + r.height];
    numbers
        .iter()
        .all(|n| n.is_finite())
        .then_some((r.y, r.y + r.height))
}

/// The reference answer, computed the slow obvious way: an item is needed
/// when the vertical span of its bounds, cut by the span of every clip that
/// encloses it, is not empty and overlaps the band (an item no clip
/// encloses is judged by its bounds alone). A rectangle that is not finite
/// shows nothing, and neither does anything inside a clip like it. A pop is
/// needed when its push is.
fn needed(items: &[Item], top: f32, bottom: f32) -> Vec<usize> {
    let mut pushes: Vec<usize> = Vec::new();
    let mut out = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let shown = |bounds: Rect| {
            let mut visible = rows(bounds);
            for &push in &pushes {
                let clip = items[push].bounds().and_then(rows);
                visible = visible.zip(clip).and_then(|((t, b), (ct, cb))| {
                    let (t, b) = (t.max(ct), b.min(cb));
                    (t < b).then_some((t, b))
                });
            }
            visible.is_some_and(|(t, b)| t < bottom && b > top)
        };
        match item {
            Item::PopClip => {
                let push = pushes.pop();
                if push.is_some_and(|p| out.contains(&p)) {
                    out.push(index);
                }
            }
            Item::PushClip { rect, .. } => {
                if shown(*rect) {
                    out.push(index);
                }
                pushes.push(index);
            }
            other => {
                if other.bounds().is_some_and(shown) {
                    out.push(index);
                }
            }
        }
    }
    out
}

fn index_of(list: &DisplayList, item: &Item) -> usize {
    list.items()
        .iter()
        .position(|candidate| std::ptr::eq(candidate, item))
        .unwrap_or(usize::MAX)
}

#[test]
fn visible_returns_exactly_what_the_band_needs_balanced() {
    let mut random = Lcg(0x5eed);
    for _ in 0..200 {
        let list = random_list(&mut random);
        for _ in 0..20 {
            let top = random.float(5200.0) - 100.0;
            let bottom = top + random.float(1000.0);
            let got: Vec<usize> = list
                .visible(top, bottom)
                .map(|i| index_of(&list, i))
                .collect();
            assert_eq!(
                got,
                needed(list.items(), top, bottom),
                "band {top}..{bottom}"
            );
            let mut depth = 0i32;
            for &index in &got {
                match list.items()[index] {
                    Item::PushClip { .. } => depth += 1,
                    Item::PopClip => depth -= 1,
                    _ => {}
                }
                assert!(depth >= 0, "a pop before its push");
            }
            assert_eq!(depth, 0, "unbalanced clips");
        }
    }
}

#[test]
fn a_page_wide_background_does_not_defeat_culling() {
    let mut builder = DisplayListBuilder::new(Size::default());
    builder.push(fill(rect(0.0, 0.0, 800.0, 100_000.0)));
    for line in 0..5000 {
        builder.push(fill(rect(0.0, line as f32 * 20.0, 100.0, 16.0)));
    }
    let list = builder.build();
    assert_eq!(list.visible(1000.0, 1100.0).count(), 1 + 5);
}

#[test]
fn hidden_clips_hide_their_content() {
    let mut builder = DisplayListBuilder::new(Size::default());
    builder.push(push(rect(0.0, 0.0, 100.0, 0.0)));
    builder.push(fill(rect(0.0, 0.0, 100.0, 50.0)));
    builder.push(Item::PopClip);
    let list = builder.build();
    assert_eq!(list.visible(0.0, 100.0).count(), 0);
}

#[test]
fn a_clip_that_is_not_finite_hides_its_content() {
    let mut builder = DisplayListBuilder::new(Size::default());
    builder.push(push(rect(0.0, f32::NAN, 100.0, 100.0)));
    builder.push(fill(rect(0.0, 0.0, 100.0, 50.0)));
    builder.push(Item::PopClip);
    let list = builder.build();
    assert_eq!(list.visible(-1000.0, 1000.0).count(), 0);
}

#[test]
fn zero_width_content_in_a_clip_is_kept() {
    let mut builder = DisplayListBuilder::new(Size::default());
    builder.push(push(rect(0.0, 0.0, 100.0, 100.0)));
    builder.push(fill(rect(200.0, 10.0, 0.0, 20.0)));
    builder.push(Item::PopClip);
    let list = builder.build();
    assert_eq!(list.visible(0.0, 100.0).count(), 3);
}

#[test]
fn the_builder_balances_clips() {
    let mut builder = DisplayListBuilder::new(Size::default());
    builder.push(Item::PopClip);
    builder.push(push(rect(0.0, 0.0, 10.0, 10.0)));
    builder.push(push(rect(0.0, 0.0, 10.0, 10.0)));
    builder.push(Item::PopClip);
    let list = builder.build();
    let kinds: Vec<bool> = list
        .items()
        .iter()
        .map(|i| matches!(i, Item::PushClip { .. }))
        .collect();
    assert_eq!(kinds, [true, true, false, false]);
}

#[test]
fn images_are_listed_once_and_remember_layout_use() {
    let mut builder = DisplayListBuilder::new(Size::default());
    let a = builder.image("https://example.com/a.png", false);
    let b = builder.image("https://example.com/b.png", false);
    assert_eq!(builder.image("https://example.com/a.png", true), a);
    assert_ne!(a, b);
    let list = builder.build();
    assert_eq!(list.images().len(), 2);
    assert!(list.images()[a as usize].affects_layout);
    assert!(!list.images()[b as usize].affects_layout);
}

#[test]
fn a_link_on_many_lines_stores_its_href_once() {
    let mut builder = DisplayListBuilder::new(Size::default());
    builder.link(rect(0.0, 0.0, 100.0, 20.0), "https://a.example/");
    builder.link(rect(0.0, 20.0, 40.0, 20.0), "https://a.example/");
    let list = builder.build();
    assert_eq!(list.links().len(), 2);
    assert_eq!(list.links()[0].href, list.links()[1].href);
    assert_eq!(list.text(&list.links()[1].href), "https://a.example/");
}

#[test]
fn link_at_finds_the_topmost_link() {
    let mut builder = DisplayListBuilder::new(Size::default());
    builder.link(rect(0.0, 0.0, 100.0, 20.0), "https://a.example/");
    builder.link(rect(50.0, 0.0, 100.0, 20.0), "https://b.example/");
    let list = builder.build();
    assert_eq!(
        list.link_at(Point { x: 10.0, y: 5.0 }),
        Some("https://a.example/")
    );
    assert_eq!(
        list.link_at(Point { x: 60.0, y: 5.0 }),
        Some("https://b.example/")
    );
    assert_eq!(list.link_at(Point { x: 60.0, y: 25.0 }), None);
}

fn text_item(builder: &mut DisplayListBuilder, text: &str) -> u32 {
    let text = builder.push_str(text);
    builder.push(Item::Text {
        rect: Rect::default(),
        baseline: 0.0,
        font: FontId(0),
        size: 16.0,
        color: Color::default(),
        letter_spacing: 0.0,
        word_spacing: 0.0,
        text,
    })
}

#[test]
fn selected_text_follows_reading_order_with_separators() {
    let mut builder = DisplayListBuilder::new(Size::default());
    // Paint order: the float's text first, then the paragraph around it.
    let float = text_item(&mut builder, "Aside");
    let first = text_item(&mut builder, "Hello wide");
    let second = text_item(&mut builder, "world");
    let cell = text_item(&mut builder, "caf\u{e9}");
    builder.push(fill(Rect::default()));
    builder.text_run(first, Separator::None);
    builder.text_run(second, Separator::Space);
    builder.text_run(float, Separator::Paragraph);
    builder.text_run(cell, Separator::Tab);
    builder.text_run(4, Separator::Newline);
    let list = builder.build();
    assert_eq!(list.reading_order().len(), 4, "a non-text entry is dropped");
    let at = |run, offset| TextPosition { run, offset };
    assert_eq!(list.selected_text(at(0, 6), at(1, 5)), "wide world");
    assert_eq!(
        list.selected_text(at(3, 4), at(1, 0)),
        "world\n\nAside\tcaf"
    );
    assert_eq!(
        list.selected_text(at(0, 0), at(9, 0)),
        "Hello wide world\n\nAside\tcaf\u{e9}"
    );
    assert_eq!(list.selected_text(at(0, 99), at(0, 99)), "");
}
