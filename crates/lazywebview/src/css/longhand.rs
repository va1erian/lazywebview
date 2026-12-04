//! The value grammar of every longhand in [`PropertyId`].
//!
//! Each property's value is validated here and reduced to a [`Value`] the
//! cascade can compute without re-parsing: keywords are checked against
//! the property's set, lengths against its sign and percentage rules, and
//! a few properties normalise on the way (`background-repeat: repeat
//! no-repeat` is `repeat-x`, `float: inline-start` is `left`). Unitless
//! lengths are accepted in quirks mode for the properties the Quirks Mode
//! spec (§3.3) lists.

use cssparser::Parser;

use super::color::parse_color;
use super::font::{font_family_value, font_style, font_weight, line_height};
use super::image::{PositionItem, edge_percent, offset_from, parse_image, position_item};
use super::length::{LengthRules, parse_length, parse_number_or_percentage};
use super::offsets::{inset_side, z_index};
use super::property::PropertyId;
use super::tokens::{Context, PResult, expect_keyword, invalid, keyword_of, try_keyword};
use super::value::{DecorationLines, Keyword, LengthOrAuto, SpecifiedLength, Value};

use Keyword as K;

const DISPLAY: &[Keyword] = &[
    K::None,
    K::Block,
    K::Inline,
    K::InlineBlock,
    K::ListItem,
    K::Table,
    K::InlineTable,
    K::TableRowGroup,
    K::TableHeaderGroup,
    K::TableFooterGroup,
    K::TableRow,
    K::TableColumnGroup,
    K::TableColumn,
    K::TableCell,
    K::TableCaption,
    K::FlowRoot,
    K::Contents,
    K::Flex,
    K::InlineFlex,
    K::Grid,
    K::InlineGrid,
    K::WebkitBox,
    K::WebkitInlineBox,
];
pub const LINE_STYLES: &[Keyword] = &[
    K::None,
    K::Hidden,
    K::Solid,
    K::Dashed,
    K::Dotted,
    K::Double,
    K::Groove,
    K::Ridge,
    K::Inset,
    K::Outset,
];
pub const LINE_WIDTHS: &[Keyword] = &[K::Thin, K::Medium, K::Thick];
pub const FONT_SIZES: &[Keyword] = &[
    K::XxSmall,
    K::XSmall,
    K::Small,
    K::Medium,
    K::Large,
    K::XLarge,
    K::XxLarge,
    K::XxxLarge,
    K::WebkitXxxLarge,
    K::Smaller,
    K::Larger,
];
const VERTICAL_ALIGN: &[Keyword] = &[
    K::Baseline,
    K::Sub,
    K::Super,
    K::TextTop,
    K::TextBottom,
    K::Middle,
    K::Top,
    K::Bottom,
    K::WebkitBaselineMiddle,
];
const TEXT_ALIGN: &[Keyword] = &[
    K::Start,
    K::End,
    K::Left,
    K::Right,
    K::Center,
    K::Justify,
    K::WebkitLeft,
    K::WebkitRight,
    K::WebkitCenter,
    K::MatchParent,
    K::InternalCenter,
];
/// Sizing keywords layout has no notion of; they behave as `auto` (or
/// `none` for a maximum), which is what they are for most content.
const INTRINSIC_SIZES: &[&str] = &[
    "min-content",
    "max-content",
    "fit-content",
    "-webkit-fit-content",
    "-webkit-min-content",
    "-webkit-max-content",
    "-webkit-fill-available",
    "stretch",
];

/// Parses `property`'s value (not a CSS-wide keyword; the caller handles
/// those).
pub fn parse_longhand(
    property: PropertyId,
    input: &mut Parser<'_>,
    context: Context<'_>,
) -> PResult<Value> {
    use PropertyId as P;
    let quirks = context.mode.quirks;
    let keyword =
        |input: &mut Parser<'_>, allowed| expect_keyword(input, allowed).map(Value::Keyword);
    match property {
        P::Display => keyword(input, DISPLAY),
        P::Position => match expect_keyword(
            input,
            &[
                K::Static,
                K::Relative,
                K::Absolute,
                K::Fixed,
                K::Sticky,
                K::WebkitSticky,
            ],
        )? {
            K::WebkitSticky => Ok(Value::Keyword(K::Sticky)),
            other => Ok(Value::Keyword(other)),
        },
        P::Float => logical_side(expect_keyword(
            input,
            &[K::None, K::Left, K::Right, K::InlineStart, K::InlineEnd],
        )?),
        P::Clear => logical_side(expect_keyword(
            input,
            &[
                K::None,
                K::Left,
                K::Right,
                K::Both,
                K::InlineStart,
                K::InlineEnd,
            ],
        )?),
        P::Visibility => keyword(input, &[K::Visible, K::Hidden, K::Collapse]),
        P::OverflowX | P::OverflowY => overflow(input),
        P::BoxSizing => keyword(input, &[K::ContentBox, K::BorderBox]),
        P::Width | P::Height | P::MinWidth | P::MinHeight => size(input, K::Auto, quirks),
        P::MaxWidth | P::MaxHeight => size(input, K::None, quirks),
        P::MarginTop | P::MarginRight | P::MarginBottom | P::MarginLeft => {
            if let Some(auto) = try_keyword(input, &[K::Auto]) {
                return Ok(Value::Keyword(auto));
            }
            length(input, LengthRules::ANY.quirky(quirks))
        }
        P::PaddingTop | P::PaddingRight | P::PaddingBottom | P::PaddingLeft => {
            length(input, LengthRules::NON_NEGATIVE.quirky(quirks))
        }
        P::BorderTopWidth | P::BorderRightWidth | P::BorderBottomWidth | P::BorderLeftWidth => {
            line_width(input, quirks)
        }
        P::BorderTopStyle | P::BorderRightStyle | P::BorderBottomStyle | P::BorderLeftStyle => {
            keyword(input, LINE_STYLES)
        }
        P::BorderTopColor
        | P::BorderRightColor
        | P::BorderBottomColor
        | P::BorderLeftColor
        | P::Color
        | P::BackgroundColor => parse_color(input, context),
        P::BorderTopLeftRadius
        | P::BorderTopRightRadius
        | P::BorderBottomRightRadius
        | P::BorderBottomLeftRadius => pair(input, LengthRules::NON_NEGATIVE),
        P::BorderSpacing => pair(
            input,
            LengthRules::NON_NEGATIVE.without_percent().quirky(quirks),
        ),
        P::BorderCollapse => keyword(input, &[K::Separate, K::Collapse]),
        P::CaptionSide => keyword(input, &[K::Top, K::Bottom]),
        P::TableLayout => keyword(input, &[K::Auto, K::Fixed]),
        P::VerticalAlign => match try_keyword(input, VERTICAL_ALIGN) {
            Some(keyword) => Ok(Value::Keyword(keyword)),
            None => length(input, LengthRules::ANY.quirky(quirks)),
        },
        P::BackgroundImage => background_image(input, context),
        P::BackgroundPositionX | P::BackgroundPositionY => position_axis(input, property, quirks),
        P::BackgroundSize => background_size(input),
        P::BackgroundRepeat => background_repeat(input),
        P::Opacity => parse_number_or_percentage(input).map(Value::Number),
        P::FontFamily => font_family_value(input, context),
        P::FontSize => match try_keyword(input, FONT_SIZES) {
            Some(keyword) => Ok(Value::Keyword(keyword)),
            None => length(input, LengthRules::NON_NEGATIVE.quirky(quirks)),
        },
        P::FontWeight => font_weight(input),
        P::FontStyle => font_style(input),
        P::LineHeight => line_height(input),
        P::Direction => keyword(input, &[K::Ltr, K::Rtl]),
        P::TextAlign => {
            let align = expect_keyword(input, TEXT_ALIGN)?;
            if align.is_internal() && !context.mode.user_agent {
                return invalid();
            }
            Ok(Value::Keyword(align))
        }
        P::TextIndent => length(input, LengthRules::ANY.quirky(quirks)),
        P::TextDecorationLine => decoration_lines(input),
        P::TextTransform => keyword(input, &[K::None, K::Capitalize, K::Uppercase, K::Lowercase]),
        P::LetterSpacing => spacing(input, LengthRules::ANY.without_percent().quirky(quirks)),
        P::WordSpacing => spacing(input, LengthRules::ANY.quirky(quirks)),
        P::WhiteSpace => white_space(input),
        P::WordBreak => keyword(input, &[K::Normal, K::BreakAll, K::KeepAll, K::BreakWord]),
        P::OverflowWrap => keyword(input, &[K::Normal, K::BreakWord, K::Anywhere]),
        P::ListStyleType => list_style_type(input),
        P::ListStylePosition => keyword(input, &[K::Inside, K::Outside]),
        P::ObjectFit => keyword(
            input,
            &[K::Fill, K::Contain, K::Cover, K::None, K::ScaleDown],
        ),
        P::Top | P::Right | P::Bottom | P::Left => inset_side(input, quirks),
        P::ZIndex => z_index(input),
        P::TextOverflow => keyword(input, &[K::Clip, K::Ellipsis]),
        P::EmptyCells => keyword(input, &[K::Show, K::Hide]),
    }
}

fn length(input: &mut Parser<'_>, rules: LengthRules) -> PResult<Value> {
    parse_length(input, rules).map(Value::Length)
}

/// `float` and `clear` in a left-to-right document.
fn logical_side(keyword: Keyword) -> PResult<Value> {
    Ok(Value::Keyword(match keyword {
        K::InlineStart => K::Left,
        K::InlineEnd => K::Right,
        other => other,
    }))
}

fn overflow(input: &mut Parser<'_>) -> PResult<Value> {
    let overflow = expect_keyword(
        input,
        &[
            K::Visible,
            K::Hidden,
            K::Clip,
            K::Scroll,
            K::Auto,
            K::Overlay,
        ],
    )?;
    Ok(Value::Keyword(if overflow == K::Overlay {
        K::Auto
    } else {
        overflow
    }))
}

/// `width`, `min-*` and `max-*`: the `empty` keyword (`auto` or `none`), a
/// length or percentage, or an intrinsic keyword treated as `empty`.
fn size(input: &mut Parser<'_>, empty: Keyword, quirks: bool) -> PResult<Value> {
    if try_keyword(input, &[empty]).is_some() {
        return Ok(Value::Keyword(empty));
    }
    let intrinsic = input.try_parse(|i| {
        let ident = i.expect_ident_cloned()?;
        if INTRINSIC_SIZES
            .iter()
            .any(|s| ident.eq_ignore_ascii_case(s))
        {
            Ok(())
        } else {
            invalid()
        }
    });
    if intrinsic.is_ok() {
        return Ok(Value::Keyword(empty));
    }
    length(input, LengthRules::NON_NEGATIVE.quirky(quirks))
}

pub fn line_width(input: &mut Parser<'_>, quirks: bool) -> PResult<Value> {
    if let Some(width) = try_keyword(input, LINE_WIDTHS) {
        return Ok(Value::Keyword(width));
    }
    length(
        input,
        LengthRules::NON_NEGATIVE.without_percent().quirky(quirks),
    )
}

/// One or two lengths; the second defaults to the first.
fn pair(input: &mut Parser<'_>, rules: LengthRules) -> PResult<Value> {
    let first = parse_length(input, rules)?;
    let second = input.try_parse(|i| parse_length(i, rules)).unwrap_or(first);
    Ok(Value::Pair([
        LengthOrAuto::Length(first),
        LengthOrAuto::Length(second),
    ]))
}

/// The topmost layer's image that draws something; the others are
/// validated and dropped (paint draws one layer).
fn background_image(input: &mut Parser<'_>, context: Context<'_>) -> PResult<Value> {
    let mut top = Value::Keyword(K::None);
    loop {
        let image = parse_image(input, context)?;
        if top == Value::Keyword(K::None) {
            top = image;
        }
        if input.try_parse(|i| i.expect_comma()).is_err() {
            return Ok(top);
        }
    }
}

/// `background-position-x` or `-y`: an edge keyword, a length, or an edge
/// keyword with an offset from it.
fn position_axis(input: &mut Parser<'_>, property: PropertyId, quirks: bool) -> PResult<Value> {
    let edges: &[Keyword] = if property == PropertyId::BackgroundPositionX {
        &[K::Left, K::Right, K::Center]
    } else {
        &[K::Top, K::Bottom, K::Center]
    };
    let first = position_item(input, quirks);
    let second = position_item(input, quirks);
    let length = match (first, second) {
        (Some(PositionItem::Length(length)), None) => length,
        (Some(PositionItem::Keyword(edge)), None) if edges.contains(&edge) => {
            SpecifiedLength::percent(edge_percent(edge))
        }
        (Some(PositionItem::Keyword(edge)), Some(PositionItem::Length(offset)))
            if edges.contains(&edge) && edge != K::Center =>
        {
            offset_from(edge, offset)
        }
        _ => return invalid(),
    };
    Ok(Value::Length(length))
}

/// `cover`, `contain`, or a width and height; a missing height is `auto`
/// (the image keeps its proportions).
pub fn background_size(input: &mut Parser<'_>) -> PResult<Value> {
    if let Some(keyword) = try_keyword(input, &[K::Cover, K::Contain]) {
        return Ok(Value::Keyword(keyword));
    }
    let component = |input: &mut Parser<'_>| -> PResult<LengthOrAuto> {
        if try_keyword(input, &[K::Auto]).is_some() {
            return Ok(LengthOrAuto::Auto);
        }
        parse_length(input, LengthRules::NON_NEGATIVE).map(LengthOrAuto::Length)
    };
    let width = component(input)?;
    let height = input.try_parse(component).unwrap_or(LengthOrAuto::Auto);
    Ok(Value::Pair([width, height]))
}

/// Normalised to one of `repeat`, `repeat-x`, `repeat-y`, `no-repeat`;
/// `space` and `round` tile like `repeat`.
pub fn background_repeat(input: &mut Parser<'_>) -> PResult<Value> {
    if let Some(keyword) = try_keyword(input, &[K::RepeatX, K::RepeatY]) {
        return Ok(Value::Keyword(keyword));
    }
    let axis = |input: &mut Parser<'_>| -> PResult<bool> {
        let ident = input.expect_ident_cloned()?;
        if ident.eq_ignore_ascii_case("no-repeat") {
            Ok(false)
        } else if ["repeat", "space", "round"]
            .iter()
            .any(|r| ident.eq_ignore_ascii_case(r))
        {
            Ok(true)
        } else {
            invalid()
        }
    };
    let x = axis(input)?;
    let y = input.try_parse(axis).unwrap_or(x);
    Ok(Value::Keyword(match (x, y) {
        (true, true) => K::Repeat,
        (true, false) => K::RepeatX,
        (false, true) => K::RepeatY,
        (false, false) => K::NoRepeat,
    }))
}

fn decoration_lines(input: &mut Parser<'_>) -> PResult<Value> {
    if try_keyword(input, &[K::None]).is_some() {
        return Ok(Value::Decoration(DecorationLines::default()));
    }
    let mut lines = DecorationLines::default();
    let mut any = false;
    while let Some(line) = try_keyword(
        input,
        &[K::Underline, K::Overline, K::LineThrough, K::Blink],
    ) {
        let slot = match line {
            K::Underline => &mut lines.underline,
            K::Overline => &mut lines.overline,
            K::LineThrough => &mut lines.line_through,
            _ => {
                any = true;
                continue;
            }
        };
        if *slot {
            return invalid();
        }
        *slot = true;
        any = true;
    }
    if any {
        Ok(Value::Decoration(lines))
    } else {
        invalid()
    }
}

fn spacing(input: &mut Parser<'_>, rules: LengthRules) -> PResult<Value> {
    if try_keyword(input, &[K::Normal]).is_some() {
        return Ok(Value::Length(SpecifiedLength::default()));
    }
    length(input, rules)
}

fn white_space(input: &mut Parser<'_>) -> PResult<Value> {
    if input
        .try_parse(|i| i.expect_ident_matching("-webkit-nowrap"))
        .is_ok()
    {
        return Ok(Value::Keyword(K::Nowrap));
    }
    expect_keyword(
        input,
        &[
            K::Normal,
            K::Nowrap,
            K::Pre,
            K::PreWrap,
            K::PreLine,
            K::BreakSpaces,
        ],
    )
    .map(Value::Keyword)
}

/// Any counter style name is valid CSS; the ones the engine has no marker
/// for are drawn as `decimal`, as Chrome does for an undefined style.
pub fn list_style_type(input: &mut Parser<'_>) -> PResult<Value> {
    let ident = input.expect_ident_cloned()?;
    let keyword = match keyword_of(&ident) {
        Some(K::None) => K::None,
        Some(
            k @ (K::Disc
            | K::Circle
            | K::Square
            | K::Decimal
            | K::DecimalLeadingZero
            | K::LowerGreek
            | K::LowerAlpha
            | K::UpperAlpha
            | K::LowerRoman
            | K::UpperRoman),
        ) => k,
        Some(k) if k.is_css_wide() => return invalid(),
        _ if ident.eq_ignore_ascii_case("lower-latin") => K::LowerAlpha,
        _ if ident.eq_ignore_ascii_case("upper-latin") => K::UpperAlpha,
        _ => K::Decimal,
    };
    Ok(Value::Keyword(keyword))
}
