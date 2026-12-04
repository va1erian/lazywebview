use super::*;

fn size(width: f32, height: f32) -> Size {
    Size { width, height }
}

fn at(x: f32, y: f32) -> Point {
    Point { x, y }
}

fn room(left: f32, width: f32) -> Room {
    Room { left, width }
}

/// `block-float` (the same at 800 and 480: the context is a 400 px div):
/// a 100×60 left float with a 10 px right and 5 px bottom margin and an
/// 80×30 right float, then 16 px lines of text beside them.
#[test]
fn block_float_lines_wrap_around_both_floats() {
    let mut floats = FloatContext::new(400.0);
    assert_eq!(
        floats.place(Float::Left, size(110.0, 65.0), 0.0),
        at(0.0, 0.0)
    );
    assert_eq!(
        floats.place(Float::Right, size(80.0, 30.0), 0.0),
        at(320.0, 0.0)
    );
    // Chrome's lines start at x 118 (8 + 110) until y 88 (8 + 80).
    assert_eq!(floats.room(0.0, 16.0), room(110.0, 210.0));
    assert_eq!(floats.room(16.0, 16.0), room(110.0, 210.0));
    for top in [32.0, 48.0, 64.0] {
        assert_eq!(floats.room(top, 16.0), room(110.0, 290.0));
    }
    assert_eq!(floats.room(80.0, 16.0), room(0.0, 400.0));
    assert_eq!(floats.clear(Clear::Left, 0.0), 65.0);
    assert_eq!(floats.clear(Clear::Right, 0.0), 30.0);
    assert_eq!(floats.clear(Clear::Both, 0.0), 65.0);
    // The cleared div follows the last line, below the floats already.
    assert_eq!(floats.clear(Clear::Both, 160.0), 160.0);
    assert_eq!(floats.bottom(), 65.0);
}

#[test]
fn without_floats_the_room_is_the_content_box_and_nothing_clears() {
    let floats = FloatContext::new(300.0);
    assert_eq!(floats.room(10.0, 0.0), room(0.0, 300.0));
    assert_eq!(floats.clear(Clear::Both, 12.5), 12.5);
    assert_eq!(floats.bottom(), 0.0);
}

/// The sections of `block-float-edges`, each a 300 px div in the body's
/// formatting context (784 px at 800, 464 at 480: the same numbers), in
/// coordinates from the body's content box.
#[test]
fn oversized_floats_go_below_the_floats_and_overflow_away_from_their_side() {
    let div = room(0.0, 300.0);
    for width in [784.0, 464.0] {
        let mut floats = FloatContext::new(width);
        let place = |floats: &mut FloatContext, side, w, h, top| {
            floats.place_within(side, size(w, h), top, div)
        };
        assert_eq!(
            place(&mut floats, Float::Left, 50.0, 20.0, 0.0),
            at(0.0, 0.0)
        );
        assert_eq!(
            place(&mut floats, Float::Left, 400.0, 10.0, 0.0),
            at(0.0, 20.0)
        );
        let top = floats.clear(Clear::Both, 0.0);
        assert_eq!(top, 30.0);
        assert_eq!(
            place(&mut floats, Float::Right, 60.0, 20.0, top),
            at(240.0, 30.0)
        );
        assert_eq!(
            place(&mut floats, Float::Right, 500.0, 10.0, top),
            at(-200.0, 50.0)
        );
    }
}

#[test]
fn a_nested_containers_floats_respect_its_edges_and_the_outer_floats() {
    let mut floats = FloatContext::new(784.0);
    let div = room(0.0, 300.0);
    let nested = room(50.0, 150.0);
    floats.place_within(Float::Left, size(100.0, 40.0), 60.0, div);
    // 100 px left beside the outer float: the 120 px float drops below it,
    // and the right float after it may not go higher (rule 5).
    let left = floats.place_within(Float::Left, size(120.0, 10.0), 60.0, nested);
    let right = floats.place_within(Float::Right, size(20.0, 10.0), 60.0, nested);
    assert_eq!((left, right), (at(50.0, 100.0), at(180.0, 100.0)));
    // A 250 px wide `overflow: hidden` box after the 4 px nested div fits
    // only below all of them (Chrome: y 118 = 8 + 110).
    let (top, beside) = floats.fit(64.0, size(250.0, 10.0), div);
    assert_eq!((top, beside), (110.0, div));
    // Narrower, it sits beside the outer float.
    assert_eq!(
        floats.fit(64.0, size(150.0, 10.0), div),
        (64.0, room(100.0, 200.0))
    );
    // Its height reaches the nested floats, whose room is 10 px.
    assert_eq!(floats.fit(64.0, size(150.0, 40.0), div), (110.0, div));
}

#[test]
fn empty_floats_stack_like_chrome() {
    let mut floats = FloatContext::new(300.0);
    let mut place = |w, h| floats.place(Float::Left, size(w, h), 140.0);
    // A zero-height float narrows nothing; a zero-width one narrows to
    // where it stands.
    assert_eq!(place(30.0, 0.0), at(0.0, 140.0));
    assert_eq!(place(30.0, 10.0), at(0.0, 140.0));
    assert_eq!(place(0.0, 20.0), at(30.0, 140.0));
    assert_eq!(place(30.0, 10.0), at(30.0, 140.0));
}

#[test]
fn clearance_is_per_side() {
    let mut floats = FloatContext::new(300.0);
    floats.place(Float::Left, size(30.0, 30.0), 160.0);
    assert_eq!(
        floats.place(Float::Right, size(30.0, 50.0), 160.0),
        at(270.0, 160.0)
    );
    assert_eq!(floats.clear(Clear::Left, 160.0), 190.0);
    assert_eq!(floats.clear(Clear::Right, 195.0), 210.0);
    assert_eq!(floats.clear(Clear::None, 160.0), 160.0);
}

#[test]
fn a_float_that_does_not_fit_beside_drops_to_the_first_room_wide_enough() {
    let mut floats = FloatContext::new(300.0);
    let mut place = |side, w, h| floats.place(side, size(w, h), 215.0);
    assert_eq!(place(Float::Left, 200.0, 10.0), at(0.0, 215.0));
    assert_eq!(place(Float::Right, 50.0, 30.0), at(250.0, 215.0));
    assert_eq!(place(Float::Left, 100.0, 10.0), at(0.0, 225.0));
    assert_eq!(place(Float::Right, 300.0, 10.0), at(0.0, 245.0));
}

#[test]
fn a_line_sees_every_float_over_its_height() {
    let mut floats = FloatContext::new(400.0);
    floats.place(Float::Left, size(50.0, 10.0), 0.0);
    floats.place(Float::Left, size(80.0, 10.0), 30.0);
    floats.place(Float::Right, size(40.0, 5.0), 30.0);
    // A line placed above both, tall enough to reach the second.
    assert_eq!(floats.room(5.0, 30.0), room(80.0, 280.0));
    assert_eq!(floats.room(10.0, 20.0), room(0.0, 400.0));
    assert_eq!(floats.room(10.0, 0.0), room(0.0, 400.0));
    assert_eq!(floats.room(34.0, 0.0), room(80.0, 280.0));
    assert_eq!(floats.room(35.0, 0.0), room(80.0, 320.0));
}

#[test]
fn a_float_does_not_fit_where_other_floats_overlap() {
    let mut floats = FloatContext::new(200.0);
    floats.place(Float::Right, size(50.0, 10.0), 0.0);
    // Oversized in a 140 px block, it overflows past the right float.
    let wide = floats.place_within(Float::Left, size(180.0, 10.0), 0.0, room(0.0, 140.0));
    assert_eq!(wide, at(0.0, 0.0));
    // Even an empty right float finds no room until both end.
    assert_eq!(
        floats.place(Float::Right, size(0.0, 100.0), 0.0),
        at(200.0, 10.0)
    );
    assert_eq!(floats.room(50.0, 0.0), room(0.0, 200.0));
    // An empty containing block beside a float is still obstructed.
    let mut floats = FloatContext::new(200.0);
    floats.place(Float::Right, size(50.0, 10.0), 0.0);
    let point = floats.place_within(Float::Left, size(10.0, 10.0), 0.0, room(180.0, 0.0));
    assert_eq!(point, at(180.0, 10.0));
}

#[test]
fn floats_outside_the_containing_block_do_not_block_an_oversized_box() {
    let mut floats = FloatContext::new(400.0);
    floats.place(Float::Left, size(80.0, 100.0), 0.0);
    floats.place(Float::Right, size(150.0, 10.0), 0.0);
    let nested = room(100.0, 200.0);
    assert_eq!(floats.fit(0.0, size(250.0, 10.0), nested), (10.0, nested));
    let point = floats.place_within(Float::Left, size(250.0, 10.0), 0.0, nested);
    assert_eq!(point, at(100.0, 10.0));
}

#[test]
fn floats_never_go_above_an_earlier_float() {
    let mut floats = FloatContext::new(300.0);
    floats.place(Float::Left, size(10.0, 10.0), 50.0);
    assert_eq!(
        floats.place(Float::Right, size(10.0, 10.0), 0.0),
        at(290.0, 50.0)
    );
}

#[test]
fn hostile_sizes_stay_finite() {
    let mut floats = FloatContext::new(f32::NAN);
    let values = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -1e30,
        1e30,
        -5.0,
        0.0,
    ];
    for &a in &values {
        for &b in &values {
            for side in [Float::Left, Float::Right, Float::None] {
                let point = floats.place(side, size(a, b), a);
                assert!(point.x.is_finite() && point.y.is_finite());
                let point = floats.place_within(side, size(b, a), b, room(a, b));
                assert!(point.x.is_finite() && point.y.is_finite());
            }
            let found = floats.room(a, b);
            assert!(found.left.is_finite() && found.width.is_finite() && found.width >= 0.0);
            let (top, found) = floats.fit(a, size(b, a), room(b, a));
            assert!(top.is_finite() && found.left.is_finite() && found.width >= 0.0);
            let cleared = floats.clear(Clear::Both, a);
            assert!(cleared.is_finite() && cleared >= clamp_px(a));
        }
    }
    assert!(floats.bottom().is_finite());
}

/// Patterns that would be quadratic without the bands; at
/// [`MAX_NODES`](crate::limits::MAX_NODES) floats a quadratic context
/// would take minutes, so this is the tripwire.
#[test]
fn a_hundred_thousand_floats_stay_linear() {
    const COUNT: usize = crate::limits::MAX_NODES;
    // Rows of small floats beside one tall one, a line after each.
    let mut floats = FloatContext::new(1000.0);
    floats.place(Float::Left, size(10.0, 1e6), 0.0);
    for i in 0..COUNT {
        let side = if i % 3 == 0 {
            Float::Right
        } else {
            Float::Left
        };
        let point = floats.place(side, size(10.0, 10.0), 0.0);
        assert!(floats.room(point.y, 16.0).width >= 0.0);
    }
    // A staircase: each float further right and ending higher than the
    // one before, so the bands never merge.
    let mut floats = FloatContext::new(1e6);
    for i in 0..COUNT {
        let i = i as f32;
        floats.place(Float::Left, size(1.0, 2e5 - 2.0 * i), i);
        assert_eq!(floats.room(i, 0.0).left, i + 1.0);
    }
    assert!(floats.fit(0.0, size(1e6, 1.0), room(0.0, 1e6)).0 > 0.0);
    // A box as tall as a column of floats too wide for it beside them.
    let mut floats = FloatContext::new(100.0);
    for _ in 0..COUNT {
        floats.place(Float::Left, size(60.0, 1.0), 0.0);
    }
    let tall = size(50.0, COUNT as f32);
    assert_eq!(
        floats.fit(0.0, tall, room(0.0, 100.0)),
        (COUNT as f32, room(0.0, 100.0))
    );
    let (_, _, work) = floats.first_fit(0.0, COUNT as f32, 50.0, room(0.0, 100.0));
    assert!(work <= 2 * COUNT + 2, "{work}");
    // Empty floats all at one top.
    let mut floats = FloatContext::new(100.0);
    for _ in 0..COUNT {
        floats.place(Float::Left, size(0.0, 1e5), 0.0);
        floats.place(Float::Right, size(0.0, 0.0), 0.0);
    }
    assert_eq!(floats.room(5.0, 10.0), room(0.0, 100.0));
}

/// A staircase that never blocks a box on its own: each step past the
/// widest float only uncovers the next, so a walk that looked at every
/// float under the box at each step would be quadratic. The work is
/// counted, not timed.
#[test]
fn a_tall_box_walks_a_staircase_of_floats_in_linear_work() {
    const COUNT: usize = crate::limits::MAX_NODES;
    let mut floats = FloatContext::new(1000.0);
    floats.place(Float::Right, size(500.0, 1e6), 0.0);
    for i in 0..COUNT {
        let width = (400.0 - 0.004 * i as f32).max(0.0);
        floats.place(Float::Left, size(width, 1.0), i as f32);
    }
    let within = room(0.0, 1000.0);
    let (top, found, work) = floats.first_fit(0.0, COUNT as f32, 201.0, within);
    // The first float narrow enough leaves 201 px: 400 - 0.004 i <= 299.
    assert!((25_240.0..=25_260.0).contains(&top), "{top}");
    assert!(found.width >= 201.0);
    assert!(work <= 2 * COUNT + 2, "{work}");
}
