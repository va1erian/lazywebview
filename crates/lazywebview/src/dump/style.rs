//! The computed-style subset of docs/DUMP.md, spelt as Chrome's
//! `getComputedStyle` spells it (and in `tools/probe.js`'s order).
//!
//! Margins and paddings are what Chrome resolves: the computed length when
//! it is absolute, and otherwise (`auto`, percentages) the used value from
//! layout, or for an element without a box the computed value as Chrome
//! serialises it. Taking absolute lengths from the style rather than from
//! layout keeps the `style` layer independent of layout's progress.

use crate::geom::Edges;
use crate::layout::fragment::BoxEdges;
use crate::style::ComputedStyle;
use crate::style::computed::{LengthAuto, LengthPercentage, LineHeight, VerticalAlign};

use super::Value;

/// The style keys of one element.
pub fn style_keys(style: &ComputedStyle, used: Option<BoxEdges>) -> Vec<(&'static str, Value)> {
    let inherited = &style.inherited;
    let keyword = |word: &str| Value::Keyword(word.to_owned());
    let used_margin = used.map(|u| u.margin);
    let used_padding = used.map(|u| u.padding);
    let mut keys = vec![
        ("display", keyword(style.display.as_str())),
        (
            "font-weight",
            Value::Keyword(inherited.font_weight.to_string()),
        ),
        ("font-style", keyword(inherited.font_style.as_str())),
        ("text-align", keyword(inherited.text_align.as_str())),
        ("white-space", keyword(inherited.white_space.as_str())),
        ("float", keyword(style.float.as_str())),
        ("position", keyword(style.position.as_str())),
        ("color", Value::Color(inherited.color)),
        ("background-color", Value::Color(style.background_color)),
        ("font-size", Value::Px(inherited.font_size)),
        ("line-height", line_height(style)),
        ("vertical-align", vertical_align(style.vertical_align)),
    ];
    let margins = sides(style.margin, used_margin, margin);
    let paddings = sides(style.padding, used_padding, |p, used| {
        margin(LengthAuto::Length(p), used)
    });
    let borders = sides(style.border_width, None, |width, _| Value::Px(width));
    for (names, values) in [
        (
            ["margin-top", "margin-right", "margin-bottom", "margin-left"],
            margins,
        ),
        (
            [
                "padding-top",
                "padding-right",
                "padding-bottom",
                "padding-left",
            ],
            paddings,
        ),
        (
            [
                "border-top-width",
                "border-right-width",
                "border-bottom-width",
                "border-left-width",
            ],
            borders,
        ),
    ] {
        keys.extend(names.into_iter().zip(values));
    }
    keys
}

/// The four sides of an edge property, each through `value(computed, used)`.
fn sides<T: Copy>(
    computed: Edges<T>,
    used: Option<Edges<f32>>,
    value: impl Fn(T, Option<f32>) -> Value,
) -> [Value; 4] {
    [
        value(computed.top, used.map(|u| u.top)),
        value(computed.right, used.map(|u| u.right)),
        value(computed.bottom, used.map(|u| u.bottom)),
        value(computed.left, used.map(|u| u.left)),
    ]
}

fn margin(computed: LengthAuto, used: Option<f32>) -> Value {
    match (computed, used) {
        (LengthAuto::Length(length), _) if length.is_absolute() => Value::Px(length.px),
        (_, Some(used)) => Value::Px(used),
        (LengthAuto::Auto, None) => Value::Keyword("auto".to_owned()),
        (LengthAuto::Length(length), None) => Value::Keyword(serialise(length)),
    }
}

/// A computed length with a percentage, as Chrome writes it.
fn serialise(length: LengthPercentage) -> String {
    if length.px == 0.0 {
        format!("{}%", length.percent)
    } else if length.px < 0.0 {
        format!("calc({}% - {}px)", length.percent, -length.px)
    } else {
        format!("calc({}% + {}px)", length.percent, length.px)
    }
}

fn line_height(style: &ComputedStyle) -> Value {
    match style.inherited.line_height {
        LineHeight::Normal => Value::Keyword("normal".to_owned()),
        LineHeight::Number(_) | LineHeight::Px(_) => Value::Px(style.line_height_px(0.0)),
    }
}

fn vertical_align(value: VerticalAlign) -> Value {
    let word = match value {
        VerticalAlign::Baseline => "baseline",
        VerticalAlign::Sub => "sub",
        VerticalAlign::Super => "super",
        VerticalAlign::TextTop => "text-top",
        VerticalAlign::TextBottom => "text-bottom",
        VerticalAlign::Middle => "middle",
        VerticalAlign::Top => "top",
        VerticalAlign::Bottom => "bottom",
        VerticalAlign::WebkitBaselineMiddle => "-webkit-baseline-middle",
        VerticalAlign::Px(px) => return Value::Px(px),
    };
    Value::Keyword(word.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentages_with_lengths_serialise_as_chrome_writes_them() {
        let length = |percent, px| LengthPercentage { px, percent };
        assert_eq!(serialise(length(50.0, 0.0)), "50%");
        assert_eq!(serialise(length(50.0, 20.0)), "calc(50% + 20px)");
        assert_eq!(serialise(length(50.0, -20.0)), "calc(50% - 20px)");
    }
}
