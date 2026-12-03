//! `linear-gradient()` stops (CSS Images 3 §3.4) in the form
//! [`Item::Gradient`](crate::Item::Gradient) wants: offsets from 0 to 1.

use crate::css::value::{Gradient, SpecifiedLength};
use crate::geom::{Color, Size};
use crate::limits::clamp_px;

/// Stops past this many are dropped: a page can write any number.
const MAX_STOPS: usize = 256;

/// What a stop's length may be measured against.
#[derive(Debug, Clone, Copy)]
pub(super) struct LengthBases {
    pub font_size: f32,
    pub root_font_size: f32,
    pub viewport: Size,
}

impl LengthBases {
    fn resolve(self, length: SpecifiedLength, line: f32) -> f32 {
        clamp_px(
            length.px
                + length.em * self.font_size
                + length.rem * self.root_font_size
                + length.vw * self.viewport.width / 100.0
                + length.vh * self.viewport.height / 100.0
                + length.percent * line / 100.0,
        )
    }
}

/// The length of the gradient line for `angle` over a `size` box: the
/// distance between the two corners the line's ends are drawn through (§3.1.1).
pub(super) fn line_length(angle: f32, size: Size) -> f32 {
    let radians = angle.to_radians();
    (size.width * radians.sin()).abs() + (size.height * radians.cos()).abs()
}

/// The stops of `gradient` over a box of `size`: positions resolved,
/// missing ones spread evenly, forced to rise (a stop never goes back past
/// an earlier one), then cut to 0..=1 with the colour at each cut worked out
/// by interpolation. `None` for a gradient with nothing to draw.
pub(super) fn resolve_stops(
    gradient: &Gradient,
    size: Size,
    bases: LengthBases,
    opacity: f32,
) -> Option<Vec<(f32, Color)>> {
    let line = line_length(gradient.angle, size);
    if line <= 0.0 || !line.is_finite() {
        return None;
    }
    let given: Vec<(Color, Option<f32>)> = gradient
        .stops
        .iter()
        .take(MAX_STOPS)
        .map(|(color, at)| (*color, at.map(|length| bases.resolve(length, line) / line)))
        .collect();
    let offsets = spread(&given);
    let stops: Vec<(f32, Color)> = offsets
        .into_iter()
        .zip(&given)
        .map(|(offset, (color, _))| (offset, super::painter::faded(*color, opacity)))
        .collect();
    clip_to_unit(&stops)
}

/// An offset for every stop: the first defaults to 0, the last to 1, others
/// halfway along the run of stops without one; none below an earlier one.
fn spread(stops: &[(Color, Option<f32>)]) -> Vec<f32> {
    let count = stops.len();
    let mut offsets: Vec<Option<f32>> = stops.iter().map(|(_, at)| *at).collect();
    if let Some(first) = offsets.first_mut() {
        first.get_or_insert(0.0);
    }
    if let Some(last) = offsets.last_mut() {
        last.get_or_insert(1.0);
    }
    let mut result = Vec::with_capacity(count);
    let mut highest = f32::MIN;
    let mut index = 0;
    while index < count {
        if let Some(Some(offset)) = offsets.get(index) {
            highest = highest.max(*offset);
            result.push(highest);
            index += 1;
            continue;
        }
        // A run of stops with no position: share what is between the stop
        // before it and the next one that has one.
        let run_end = (index..count)
            .find(|&i| matches!(offsets.get(i), Some(Some(_))))
            .unwrap_or(count);
        let next = offsets
            .get(run_end)
            .copied()
            .flatten()
            .unwrap_or(highest)
            .max(highest);
        let gaps = (run_end - index + 1) as f32;
        for step in 1..=(run_end - index) {
            result.push(highest + (next - highest) * step as f32 / gaps);
        }
        index = run_end;
    }
    result
}

/// Keeps what lies within 0..=1, adding a stop with the interpolated
/// colour where the gradient crosses 0 or 1.
fn clip_to_unit(stops: &[(f32, Color)]) -> Option<Vec<(f32, Color)>> {
    let mut clipped: Vec<(f32, Color)> = Vec::with_capacity(stops.len() + 2);
    let mut previous: Option<(f32, Color)> = None;
    for &(offset, color) in stops {
        if let Some((before, before_color)) = previous {
            for edge in [0.0, 1.0] {
                if (before < edge && offset > edge) || (before > edge && offset < edge) {
                    clipped.push((
                        edge,
                        mix(before_color, color, (edge - before) / (offset - before)),
                    ));
                }
            }
        }
        if (0.0..=1.0).contains(&offset) {
            clipped.push((offset, color));
        }
        previous = Some((offset, color));
    }
    if clipped.is_empty() {
        // Every stop is on one side: the box is one colour.
        let color = match (stops.first(), stops.last()) {
            (Some(&(offset, first)), Some(&(_, last))) => {
                if offset > 1.0 {
                    first
                } else {
                    last
                }
            }
            _ => return None,
        };
        return Some(vec![(0.0, color), (1.0, color)]);
    }
    if let [(_, only)] = clipped[..] {
        return Some(vec![(0.0, only), (1.0, only)]);
    }
    Some(clipped)
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    let channel = |x: u8, y: u8| {
        (f32::from(x) + (f32::from(y) - f32::from(x)) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color {
        r: channel(a.r, b.r),
        g: channel(a.g, b.g),
        b: channel(a.b, b.b),
        a: channel(a.a, b.a),
    }
}
