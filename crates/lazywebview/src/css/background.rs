//! The `background` shorthand.
//!
//! Each comma-separated layer may name an image, a position with an
//! optional `/ size`, a repeat, an attachment and boxes, in any order; only
//! the last layer may name a colour. Paint draws one image layer, so the
//! first layer's image settings and the last layer's colour are kept.

use cssparser::Parser;

use super::color::parse_color;
use super::image::parse_image;
use super::longhand::{background_repeat, background_size};
use super::property::PropertyId as P;
use super::shorthand::position;
use super::tokens::{Context, PResult, invalid};
use super::value::{Keyword, LengthOrAuto, SpecifiedLength, Value};

/// One layer's components, each `None` when the layer did not name it.
#[derive(Default)]
struct Layer {
    color: Option<Value>,
    image: Option<Value>,
    position: Option<(SpecifiedLength, SpecifiedLength)>,
    size: Option<Value>,
    repeat: Option<Value>,
}

pub fn background(
    input: &mut Parser<'_>,
    context: Context<'_>,
    emit: &mut dyn FnMut(P, Value),
) -> PResult<()> {
    let mut first: Option<Layer> = None;
    let mut last = loop {
        let layer = layer(input, context)?;
        if input.try_parse(|i| i.expect_comma()).is_err() {
            break layer;
        }
        if layer.color.is_some() {
            return invalid();
        }
        first.get_or_insert(layer);
    };
    let color = last.color.take();
    let top = first.unwrap_or(last);
    let (x, y) = top.position.unwrap_or_default();
    emit(
        P::BackgroundColor,
        color.unwrap_or(Value::Keyword(Keyword::Transparent)),
    );
    emit(
        P::BackgroundImage,
        top.image.unwrap_or(Value::Keyword(Keyword::None)),
    );
    emit(P::BackgroundPositionX, Value::Length(x));
    emit(P::BackgroundPositionY, Value::Length(y));
    emit(
        P::BackgroundSize,
        top.size
            .unwrap_or(Value::Pair([LengthOrAuto::Auto, LengthOrAuto::Auto])),
    );
    emit(
        P::BackgroundRepeat,
        top.repeat.unwrap_or(Value::Keyword(Keyword::Repeat)),
    );
    Ok(())
}

/// One layer: its components in any order, each at most once.
fn layer(input: &mut Parser<'_>, context: Context<'_>) -> PResult<Layer> {
    let mut layer = Layer::default();
    let mut attachment = false;
    let mut boxes = 0;
    let mut any = false;
    loop {
        if layer.image.is_none()
            && let Ok(image) = input.try_parse(|i| parse_image(i, context))
        {
            layer.image = Some(image);
        } else if layer.position.is_none()
            && let Ok(at) = input.try_parse(|i| position(i, context.mode.quirks))
        {
            layer.position = Some(at);
            if input.try_parse(|i| i.expect_delim('/')).is_ok() {
                layer.size = Some(background_size(input)?);
            }
        } else if layer.repeat.is_none()
            && let Ok(repeat) = input.try_parse(background_repeat)
        {
            layer.repeat = Some(repeat);
        } else if !attachment && input.try_parse(attachment_keyword).is_ok() {
            attachment = true;
        } else if boxes < 2 && input.try_parse(box_keyword).is_ok() {
            boxes += 1;
        } else if layer.color.is_none()
            && let Ok(color) = input.try_parse(|i| parse_color(i, context))
        {
            layer.color = Some(color);
        } else {
            break;
        }
        any = true;
    }
    if any { Ok(layer) } else { invalid() }
}

fn attachment_keyword(input: &mut Parser<'_>) -> PResult<()> {
    let ident = input.expect_ident_cloned()?;
    if ["scroll", "fixed", "local"]
        .iter()
        .any(|k| ident.eq_ignore_ascii_case(k))
    {
        Ok(())
    } else {
        invalid()
    }
}

fn box_keyword(input: &mut Parser<'_>) -> PResult<()> {
    let ident = input.expect_ident_cloned()?;
    if ["border-box", "padding-box", "content-box", "text"]
        .iter()
        .any(|k| ident.eq_ignore_ascii_case(k))
    {
        Ok(())
    } else {
        invalid()
    }
}
