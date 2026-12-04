//! `background-image` values and `background-position` components: URLs
//! and `linear-gradient()`.

use cssparser::{Parser, Token};

use super::color::parse_color;
use super::length::{LengthRules, parse_length};
use super::tokens::{Context, PResult, invalid, keyword_of};
use super::value::{Gradient, Keyword, SpecifiedLength, TextRange, Value};
use crate::geom::Color;

/// `url(…)`: the range of the URL in the source. A URL written with CSS
/// escapes is not a plain slice of the source and is refused; mail never
/// escapes its URLs.
pub fn parse_url(input: &mut Parser<'_>, context: Context<'_>) -> PResult<TextRange> {
    let range = match input.next()?.clone() {
        Token::UnquotedUrl(url) => TextRange::within(context.source, &url),
        Token::Function(name) if name.eq_ignore_ascii_case("url") => {
            return input.parse_nested_block(|input| {
                let url = input.expect_string()?;
                TextRange::within(context.source, url).map_or_else(invalid, Ok)
            });
        }
        _ => None,
    };
    range.map_or_else(invalid, Ok)
}

/// One image: `none`, a URL or a linear gradient. Other gradients are
/// valid CSS the engine does not draw; they parse to `none`.
pub fn parse_image(input: &mut Parser<'_>, context: Context<'_>) -> PResult<Value> {
    if input.try_parse(|i| i.expect_ident_matching("none")).is_ok() {
        return Ok(Value::Keyword(Keyword::None));
    }
    if let Ok(url) = input.try_parse(|i| parse_url(i, context)) {
        return Ok(Value::Url(url));
    }
    let name = input.expect_function()?.clone();
    let is = |candidate: &str| name.eq_ignore_ascii_case(candidate);
    if is("linear-gradient") || is("repeating-linear-gradient") {
        input.parse_nested_block(|i| gradient(i, context, false))
    } else if is("-webkit-linear-gradient") || is("-webkit-repeating-linear-gradient") {
        input.parse_nested_block(|i| gradient(i, context, true))
    } else if is("radial-gradient")
        || is("repeating-radial-gradient")
        || is("conic-gradient")
        || is("-webkit-radial-gradient")
        || is("image-set")
        || is("-webkit-image-set")
    {
        input.parse_nested_block(|i| {
            while i.next().is_ok() {}
            Ok(Value::Keyword(Keyword::None))
        })
    } else {
        invalid()
    }
}

/// The body of `linear-gradient()`. The prefixed form names the side the
/// gradient starts from and measures angles from the x axis.
fn gradient(input: &mut Parser<'_>, context: Context<'_>, prefixed: bool) -> PResult<Value> {
    let direction = input.try_parse(|i| {
        let angle = gradient_direction(i, prefixed)?;
        i.expect_comma()?;
        Ok::<f32, cssparser::ParseError<()>>(angle)
    });
    let angle = direction.unwrap_or(180.0);
    let stops = input.parse_comma_separated(|i| {
        let color = match parse_color(i, context)? {
            Value::Color(color) => color,
            // `currentcolor` stops are rare; black is its usual value.
            _ => Color {
                r: 0,
                g: 0,
                b: 0,
                a: 255,
            },
        };
        let position = i.try_parse(|i| parse_length(i, LengthRules::ANY)).ok();
        // A second position makes a hard stop; the first is enough to draw it.
        let _ = i.try_parse(|i| parse_length(i, LengthRules::ANY));
        Ok((color, position))
    })?;
    if stops.len() < 2 {
        return invalid();
    }
    Ok(Value::LinearGradient(Box::new(Gradient { angle, stops })))
}

/// An angle, or `to <side or corner>` (`<side or corner>` alone when
/// prefixed), as CSS degrees.
fn gradient_direction(input: &mut Parser<'_>, prefixed: bool) -> PResult<f32> {
    if let Ok(degrees) = input.try_parse(angle) {
        return Ok(if prefixed { 90.0 - degrees } else { degrees });
    }
    if !prefixed {
        input.expect_ident_matching("to")?;
    }
    let mut x = 0.0f32;
    let mut y = 0.0f32;
    let mut sides = 0;
    while let Ok(ident) = input.try_parse(|i| i.expect_ident_cloned()) {
        match keyword_of(&ident) {
            Some(Keyword::Top) => y = -1.0,
            Some(Keyword::Bottom) => y = 1.0,
            Some(Keyword::Left) => x = -1.0,
            Some(Keyword::Right) => x = 1.0,
            _ => return invalid(),
        }
        sides += 1;
    }
    if sides == 0 || sides > 2 {
        return invalid();
    }
    if prefixed {
        // `-webkit-linear-gradient(left, …)` starts at the left: "to right".
        x = -x;
        y = -y;
    }
    // Corners are approximated as 45°; CSS makes them depend on the box.
    Ok(x.atan2(-y).to_degrees().rem_euclid(360.0))
}

fn angle(input: &mut Parser<'_>) -> PResult<f32> {
    match input.next()?.clone() {
        Token::Dimension { value, unit, .. } => {
            let degrees = match () {
                () if unit.eq_ignore_ascii_case("deg") => value,
                () if unit.eq_ignore_ascii_case("rad") => value.to_degrees(),
                () if unit.eq_ignore_ascii_case("grad") => value * 0.9,
                () if unit.eq_ignore_ascii_case("turn") => value * 360.0,
                () => return invalid(),
            };
            Ok(degrees)
        }
        Token::Number { value: 0.0, .. } => Ok(0.0),
        _ => invalid(),
    }
}

/// One `background-position` item before the axes are sorted out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PositionItem {
    Keyword(Keyword),
    Length(SpecifiedLength),
}

/// The next position item, if any.
pub fn position_item(input: &mut Parser<'_>, quirks: bool) -> Option<PositionItem> {
    let keywords = [
        Keyword::Left,
        Keyword::Right,
        Keyword::Top,
        Keyword::Bottom,
        Keyword::Center,
    ];
    if let Some(keyword) = super::tokens::try_keyword(input, &keywords) {
        return Some(PositionItem::Keyword(keyword));
    }
    input
        .try_parse(|i| parse_length(i, LengthRules::ANY.quirky(quirks)))
        .ok()
        .map(PositionItem::Length)
}

/// Where an edge keyword puts the image, as a percentage of the free room.
pub fn edge_percent(keyword: Keyword) -> f32 {
    match keyword {
        Keyword::Right | Keyword::Bottom => 100.0,
        Keyword::Center => 50.0,
        _ => 0.0,
    }
}

/// An edge keyword with an offset from that edge: `right 10px` is
/// `calc(100% - 10px)`.
pub fn offset_from(keyword: Keyword, offset: SpecifiedLength) -> SpecifiedLength {
    let edge = SpecifiedLength::percent(edge_percent(keyword));
    match keyword {
        Keyword::Right | Keyword::Bottom => edge.plus(offset.times(-1.0)),
        _ => edge.plus(offset),
    }
}

fn is_vertical(keyword: Keyword) -> bool {
    matches!(keyword, Keyword::Top | Keyword::Bottom)
}

fn is_horizontal(keyword: Keyword) -> bool {
    matches!(keyword, Keyword::Left | Keyword::Right)
}

/// One to four position items as `(x, y)`; `None` if they do not form a
/// position.
pub fn resolve_position(items: &[PositionItem]) -> Option<(SpecifiedLength, SpecifiedLength)> {
    use PositionItem::{Keyword as K, Length as L};
    let center = SpecifiedLength::percent(50.0);
    let at = |keyword| SpecifiedLength::percent(edge_percent(keyword));
    match *items {
        [K(k)] if is_vertical(k) => Some((center, at(k))),
        [K(k)] => Some((at(k), center)),
        [L(x)] => Some((x, center)),
        [K(a), K(b)] if is_vertical(a) || is_horizontal(b) => {
            (!is_vertical(b) && !is_horizontal(a)).then(|| (at(b), at(a)))
        }
        [K(x), K(y)] => Some((at(x), at(y))),
        [K(x), L(y)] if !is_vertical(x) => Some((at(x), y)),
        [L(x), K(y)] if !is_horizontal(y) => Some((x, at(y))),
        [L(x), L(y)] => Some((x, y)),
        [K(a), L(offset), K(b)] => pair_with_offsets(a, Some(offset), b, None),
        [K(a), K(b), L(offset)] => pair_with_offsets(a, None, b, Some(offset)),
        [K(a), L(oa), K(b), L(ob)] => pair_with_offsets(a, Some(oa), b, Some(ob)),
        _ => None,
    }
}

fn pair_with_offsets(
    a: Keyword,
    offset_a: Option<SpecifiedLength>,
    b: Keyword,
    offset_b: Option<SpecifiedLength>,
) -> Option<(SpecifiedLength, SpecifiedLength)> {
    let place = |keyword, offset: Option<SpecifiedLength>| match offset {
        Some(offset) if keyword != Keyword::Center => Some(offset_from(keyword, offset)),
        Some(_) => None,
        None => Some(SpecifiedLength::percent(edge_percent(keyword))),
    };
    let (first, second) = (place(a, offset_a)?, place(b, offset_b)?);
    if is_vertical(a) || is_horizontal(b) {
        (!is_vertical(b) && !is_horizontal(a)).then_some((second, first))
    } else {
        Some((first, second))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::css::tokens::ParseMode;

    fn image(css: &str) -> Option<Value> {
        let context = Context {
            mode: ParseMode::STANDARDS,
            source: css,
        };
        let mut input = Parser::new(css);
        input.parse_entirely(|i| parse_image(i, context)).ok()
    }

    #[test]
    fn urls_are_ranges_of_the_source() {
        let css = "url( 'a b.png' )";
        assert!(matches!(image(css), Some(Value::Url(r)) if r.of(css) == "a b.png"));
        let css = "url(https://x/y.png)";
        assert!(matches!(image(css), Some(Value::Url(r)) if r.of(css) == "https://x/y.png"));
        assert_eq!(image("url(a\\62 c.png)"), None);
        assert_eq!(image("none"), Some(Value::Keyword(Keyword::None)));
    }

    #[test]
    fn gradients() {
        let Some(Value::LinearGradient(g)) = image("linear-gradient(to right, #fff, #000 80%)")
        else {
            panic!("not a gradient");
        };
        assert_eq!(g.angle, 90.0);
        assert_eq!(g.stops.len(), 2);
        assert_eq!(
            g.stops.get(1).and_then(|s| s.1),
            Some(SpecifiedLength::percent(80.0))
        );
        let prefixed = image("-webkit-linear-gradient(top, red, blue)");
        assert!(matches!(prefixed, Some(Value::LinearGradient(g)) if g.angle == 180.0));
        let angled = image("linear-gradient(45deg, red, blue)");
        assert!(matches!(angled, Some(Value::LinearGradient(g)) if g.angle == 45.0));
        assert_eq!(image("linear-gradient(red)"), None);
        assert_eq!(
            image("radial-gradient(circle, red, blue)"),
            Some(Value::Keyword(Keyword::None))
        );
    }

    #[test]
    fn positions_sort_their_axes() {
        use PositionItem::{Keyword as K, Length as L};
        let pct = SpecifiedLength::percent;
        assert_eq!(
            resolve_position(&[K(Keyword::Top)]),
            Some((pct(50.0), pct(0.0)))
        );
        assert_eq!(
            resolve_position(&[K(Keyword::Bottom), K(Keyword::Right)]),
            Some((pct(100.0), pct(100.0)))
        );
        assert_eq!(
            resolve_position(&[L(SpecifiedLength::px(5.0)), K(Keyword::Center)]),
            Some((SpecifiedLength::px(5.0), pct(50.0)))
        );
        let right_10 = resolve_position(&[
            K(Keyword::Right),
            L(SpecifiedLength::px(10.0)),
            K(Keyword::Top),
        ]);
        assert_eq!(
            right_10,
            Some((pct(100.0).plus(SpecifiedLength::px(-10.0)), pct(0.0)))
        );
        assert_eq!(
            resolve_position(&[K(Keyword::Left), K(Keyword::Right)]),
            None
        );
    }
}
