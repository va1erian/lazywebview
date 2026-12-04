//! From the cascaded value of every property to a [`ComputedStyle`]:
//! relative lengths resolved, colours made concrete, keywords mapped, then
//! Blink's adjustments (blockification, border widths under `none`, the
//! table `text-align` reset).

use crate::css::PropertyId;
use crate::css::value::{Keyword as K, Value};
use crate::geom::Color;
use crate::limits::clamp_px;

use super::font::{self, Families, SizeContext};
use super::keywords::*;
use super::values::{Backgrounds, computed_value, resolve, side_mut, side_of};
use super::winners::{Specified, Winners};
use super::{ComputedStyle, Styles, convert, inherit, ua};

use PropertyId as P;

/// The colours HTML lets `<body>` set for the whole document.
#[derive(Debug, Clone, Copy)]
pub struct DocumentColors {
    /// The initial `color`: the colour scheme's text colour.
    pub initial: Color,
    /// The root's colour, then the body's once it is computed: what quirks
    /// mode's tables reset `color` to (`-internal-quirk-inherit`).
    pub text: Color,
    /// `<body link>`, or the default: `-webkit-link`.
    pub link: Color,
}

/// What computing an element's style needs besides its declarations.
pub struct Context<'c> {
    pub parent: &'c ComputedStyle,
    pub is_root: bool,
    /// The element is an HTML `<table>`.
    pub is_table: bool,
    pub colors: DocumentColors,
    pub size: SizeContext,
}

/// The property tables `compute` writes into.
pub struct Tables<'t> {
    pub styles: &'t mut Styles,
    pub families: &'t mut Families,
    pub backgrounds: &'t mut Backgrounds,
}

const BORDER_WIDTHS: [PropertyId; 4] = [
    P::BorderTopWidth,
    P::BorderRightWidth,
    P::BorderBottomWidth,
    P::BorderLeftWidth,
];

const BORDER_COLORS: [PropertyId; 4] = [
    P::BorderTopColor,
    P::BorderRightColor,
    P::BorderBottomColor,
    P::BorderLeftColor,
];

/// Computes one element's style.
pub fn compute(
    winners: &Winners<'_>,
    context: &Context<'_>,
    tables: &mut Tables<'_>,
) -> ComputedStyle {
    let parent = context.parent;
    let mut style = ComputedStyle::inheriting(parent);
    let mut monospace = parent.inherited.font_size_origin.monospace;
    match winners.get(P::FontFamily) {
        Specified::Initial => {
            style.inherited.font_family = ComputedStyle::INITIAL.inherited.font_family;
            monospace = false;
        }
        Specified::Value(Value::FontFamily(range), source) => {
            if let Some((id, mono)) = tables.families.intern(tables.styles, range.of(source)) {
                style.inherited.font_family = id;
                monospace = mono;
            }
        }
        _ => {}
    }
    let (size, origin) = font::size(
        winners.get(P::FontSize),
        &parent.inherited,
        monospace,
        &context.size,
    );
    style.inherited.font_size = size;
    style.inherited.font_size_origin = origin;
    style.inherited.font_weight =
        font::weight(winners.get(P::FontWeight), parent.inherited.font_weight);
    // `vertical-align` percentages need the element's own line height.
    for property in [P::Color, P::LineHeight] {
        apply(property, winners.get(property), &mut style, context, tables);
    }
    for &property in PropertyId::ALL {
        let done = matches!(
            property,
            P::FontFamily | P::FontSize | P::FontWeight | P::Color | P::LineHeight
        );
        if !done && !BORDER_WIDTHS.contains(&property) {
            apply(property, winners.get(property), &mut style, context, tables);
        }
    }
    // `currentcolor` is the element's own colour, inherited or not.
    for (side, property) in BORDER_COLORS.into_iter().enumerate() {
        let current = match winners.get(property) {
            Specified::None | Specified::Initial => true,
            Specified::Inherit => side_of(&parent.border_current_color, side),
            Specified::Value(value, _) => matches!(value, Value::Keyword(K::Currentcolor)),
        };
        *side_mut(&mut style.border_current_color, side) = current;
        if current {
            *side_mut(&mut style.border_color, side) = style.inherited.color;
        }
    }
    for (side, property) in BORDER_WIDTHS.into_iter().enumerate() {
        let width = border_width(winners.get(property), side, &style, context);
        *side_mut(&mut style.border_width, side) = width;
    }
    if context.size.quirks {
        style.margin_quirk = [P::MarginTop, P::MarginBottom].map(|property| {
            matches!(winners.get(property), Specified::Value(_, source) if ua::is_quirky_margin(source))
        });
    }
    adjust(&mut style, context);
    style
}

fn apply(
    property: PropertyId,
    specified: Specified<'_>,
    style: &mut ComputedStyle,
    context: &Context<'_>,
    tables: &mut Tables<'_>,
) {
    match specified {
        Specified::None => {}
        Specified::Inherit => inherit::copy(property, context.parent, style),
        Specified::Initial if property == P::Color => {
            style.inherited.color = context.colors.initial;
        }
        Specified::Initial => inherit::copy(property, &ComputedStyle::INITIAL, style),
        Specified::Value(value, source) => {
            computed_value(property, value, source, style, context, tables);
        }
    }
}

/// A border width in px: `medium` when unset, snapped as Blink snaps it,
/// and 0 under `border-style: none` or `hidden`.
fn border_width(
    specified: Specified<'_>,
    side: usize,
    style: &ComputedStyle,
    context: &Context<'_>,
) -> f32 {
    let line = side_of(&style.border_style, side);
    if matches!(line, LineStyle::None | LineStyle::Hidden) {
        return 0.0;
    }
    let width = match specified {
        Specified::Inherit => {
            let parent = &context.parent.border_width;
            return [parent.top, parent.right, parent.bottom, parent.left]
                .get(side)
                .copied()
                .unwrap_or(0.0);
        }
        Specified::Value(Value::Keyword(K::Thin), _) => 1.0,
        Specified::Value(Value::Keyword(K::Thick), _) => 5.0,
        Specified::Value(Value::Length(length), _) => resolve(*length, style, context).px,
        _ => 3.0,
    };
    if width > 0.0 && width < 1.0 {
        1.0
    } else {
        // Chrome floors widths to whole pixels at zoom 1; the epsilon keeps
        // 0.75pt·4 = 2.9999… at 3.
        clamp_px((width + 1e-4).floor().max(0.0))
    }
}

/// Blink's style adjustments after the cascade.
fn adjust(style: &mut ComputedStyle, context: &Context<'_>) {
    let out_of_flow = matches!(style.position, Position::Absolute | Position::Fixed);
    if out_of_flow {
        style.float = Float::None;
    }
    if style.display != Display::None
        && (context.is_root || out_of_flow || style.float != Float::None)
    {
        style.display = convert::blockify(style.display);
    }
    // Tables never take the `-webkit-` alignments `<center>` hands down.
    if context.is_table
        && matches!(
            style.inherited.text_align,
            TextAlign::WebkitLeft | TextAlign::WebkitRight | TextAlign::WebkitCenter
        )
    {
        style.inherited.text_align = TextAlign::Start;
    }
    // `visible` cannot pair with a scrolling axis (CSS Overflow §3.1).
    let scrolls = |o| !matches!(o, Overflow::Visible | Overflow::Clip);
    if scrolls(style.overflow_x) || scrolls(style.overflow_y) {
        for axis in [&mut style.overflow_x, &mut style.overflow_y] {
            *axis = match *axis {
                Overflow::Visible => Overflow::Auto,
                Overflow::Clip => Overflow::Hidden,
                other => other,
            };
        }
    }
}
