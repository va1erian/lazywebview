//! `font-family`, `font-size` and `font-weight`, computed as Blink computes
//! them: keyword sizes come from a table that differs for `monospace`, a
//! change to or from `monospace` rescales an inherited size that was not
//! set in px, and sizes relative to the user's default never go below the
//! 6px minimum.

use std::collections::HashMap;

use crate::css::normalize_font_family;
use crate::css::value::{Keyword as K, Value};
use crate::limits::MAX_FONT_SIZE;

use super::Styles;
use super::computed::{FontFamilyId, FontSizeOrigin, Inherited};
use super::winners::Specified;

/// Keyword sizes, `xx-small` to `xxx-large`, for a 16px default.
const SIZES: [f32; 8] = [9.0, 10.0, 13.0, 16.0, 18.0, 24.0, 32.0, 48.0];
/// The same for `monospace` and its 13px default.
const MONOSPACE_SIZES: [f32; 8] = [9.0, 10.0, 12.0, 13.0, 14.0, 19.0, 26.0, 39.0];
const MONOSPACE_QUIRKS_SIZES: [f32; 8] = [9.0, 9.0, 10.0, 13.0, 14.0, 19.0, 26.0, 40.0];
/// Chrome's default minimum logical font size.
const MINIMUM_SIZE: f32 = 6.0;
const MONOSPACE_SCALE: f32 = 13.0 / 16.0;

/// The `font-family` lists of one document, interned.
pub struct Families {
    /// By normalised list.
    ids: HashMap<Box<str>, FontFamilyId>,
    /// By the text as written, so a list repeated in every `style=` of a
    /// mail is normalised once.
    texts: HashMap<Box<str>, (FontFamilyId, bool)>,
    buffer: String,
}

impl Families {
    pub fn new(styles: &Styles) -> Self {
        let ids = styles
            .families
            .iter()
            .zip(0..)
            .map(|(name, id)| (name.clone(), FontFamilyId(id)))
            .collect();
        Families {
            ids,
            texts: HashMap::new(),
            buffer: String::new(),
        }
    }

    /// The family `value` names (a range of `source`), and whether it is
    /// exactly `monospace`. `None` for a list that does not parse, which
    /// the parser has already ruled out.
    pub fn intern(&mut self, styles: &mut Styles, text: &str) -> Option<(FontFamilyId, bool)> {
        if let Some(&known) = self.texts.get(text) {
            return Some(known);
        }
        let mut input = cssparser::Parser::new(text);
        normalize_font_family(&mut input, &mut self.buffer).ok()?;
        let monospace = self.buffer == "monospace";
        let id = match self.ids.get(self.buffer.as_str()) {
            Some(&id) => id,
            None => {
                let id = FontFamilyId(u32::try_from(styles.families.len()).ok()?);
                let name: Box<str> = self.buffer.as_str().into();
                styles.families.push(name.clone());
                self.ids.insert(name, id);
                id
            }
        };
        self.texts.insert(text.into(), (id, monospace));
        Some((id, monospace))
    }
}

/// What `font-size` needs besides its value.
pub struct SizeContext {
    pub quirks: bool,
    pub root_font_size: f32,
    pub viewport: [f32; 2],
}

/// The computed font size and its origin, for an element whose family is
/// `monospace` or not.
pub fn size(
    value: Specified<'_>,
    parent: &Inherited,
    monospace: bool,
    context: &SizeContext,
) -> (f32, FontSizeOrigin) {
    let from_parent = parent.font_size_origin;
    let (keyword, specified, absolute) = match value {
        Specified::Inherit | Specified::None => (
            from_parent.keyword,
            from_parent.specified,
            from_parent.absolute,
        ),
        Specified::Initial => (4, 0.0, false),
        Specified::Value(Value::Keyword(K::Larger), _) => {
            (0, from_parent.specified * 1.2, from_parent.absolute)
        }
        Specified::Value(Value::Keyword(K::Smaller), _) => {
            (0, from_parent.specified / 1.2, from_parent.absolute)
        }
        Specified::Value(Value::Keyword(keyword), _) => (keyword_index(*keyword), 0.0, false),
        Specified::Value(Value::Length(length), _) => {
            let [width, height] = context.viewport;
            let px = length.px
                + (length.em + length.percent / 100.0) * from_parent.specified
                + length.rem * context.root_font_size
                + length.vw * width / 100.0
                + length.vh * height / 100.0;
            let relative = length.em != 0.0 || length.percent != 0.0 || length.rem != 0.0;
            (0, px, from_parent.absolute || !relative)
        }
        Specified::Value(..) => (
            from_parent.keyword,
            from_parent.specified,
            from_parent.absolute,
        ),
    };
    let specified = if keyword != 0 {
        keyword_size(keyword, monospace, context.quirks)
    } else if !absolute && monospace != from_parent.monospace {
        if monospace {
            specified * MONOSPACE_SCALE
        } else {
            specified / MONOSPACE_SCALE
        }
    } else {
        specified
    };
    let specified = if specified.is_finite() {
        specified.clamp(0.0, MAX_FONT_SIZE)
    } else {
        MAX_FONT_SIZE
    };
    let computed = if specified < f32::EPSILON {
        0.0
    } else if specified < MINIMUM_SIZE && !absolute {
        MINIMUM_SIZE
    } else {
        specified
    };
    let origin = FontSizeOrigin {
        keyword,
        absolute,
        specified,
        monospace,
    };
    (computed, origin)
}

/// `xx-small` is 1, `xxx-large` 8; 0 for anything else.
fn keyword_index(keyword: K) -> u8 {
    match keyword {
        K::XxSmall => 1,
        K::XSmall => 2,
        K::Small => 3,
        K::Medium => 4,
        K::Large => 5,
        K::XLarge => 6,
        K::XxLarge => 7,
        K::XxxLarge | K::WebkitXxxLarge => 8,
        _ => 0,
    }
}

fn keyword_size(keyword: u8, monospace: bool, quirks: bool) -> f32 {
    let table = match (monospace, quirks) {
        (false, _) => &SIZES,
        (true, false) => &MONOSPACE_SIZES,
        (true, true) => &MONOSPACE_QUIRKS_SIZES,
    };
    table
        .get(usize::from(keyword.saturating_sub(1)))
        .copied()
        .unwrap_or(16.0)
}

/// `font-weight`, with `bolder` and `lighter` stepping from the parent's.
pub fn weight(value: Specified<'_>, parent: u16) -> u16 {
    match value {
        Specified::Inherit | Specified::None => parent,
        Specified::Initial => 400,
        Specified::Value(Value::Keyword(K::Bold), _) => 700,
        Specified::Value(Value::Keyword(K::Bolder), _) => match parent {
            0..350 => 400,
            350..550 => 700,
            550..900 => 900,
            _ => parent,
        },
        Specified::Value(Value::Keyword(K::Lighter), _) => match parent {
            0..100 => parent,
            100..550 => 100,
            550..750 => 400,
            _ => 700,
        },
        Specified::Value(Value::Number(weight), _) => weight.round().clamp(1.0, 1000.0) as u16,
        Specified::Value(..) => 400,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::css::value::SpecifiedLength;

    const CONTEXT: SizeContext = SizeContext {
        quirks: false,
        root_font_size: 16.0,
        viewport: [800.0, 600.0],
    };

    fn child(value: Specified<'_>, parent: &Inherited, monospace: bool) -> (f32, Inherited) {
        let (size, origin) = size(value, parent, monospace, &CONTEXT);
        let inherited = Inherited {
            font_size: size,
            font_size_origin: origin,
            ..*parent
        };
        (size, inherited)
    }

    #[test]
    fn monospace_rescales_sizes_not_set_in_px() {
        let root = Inherited::INITIAL;
        assert_eq!(child(Specified::None, &root, true).0, 13.0);
        let em = Value::Length(SpecifiedLength::em(2.0));
        let (size, big) = child(Specified::Value(&em, ""), &root, false);
        assert_eq!(size, 32.0);
        assert_eq!(child(Specified::None, &big, true).0, 26.0);
        let px = Value::Length(SpecifiedLength::px(20.0));
        let (_, fixed) = child(Specified::Value(&px, ""), &root, false);
        assert_eq!(child(Specified::None, &fixed, true).0, 20.0);
        let (_, code) = child(Specified::None, &root, true);
        assert_eq!(child(Specified::None, &code, false).0, 16.0);
        let small = Value::Keyword(K::Small);
        assert_eq!(child(Specified::Value(&small, ""), &root, true).0, 12.0);
    }

    #[test]
    fn relative_sizes_stop_at_the_minimum_but_px_and_zero_do_not() {
        let root = Inherited::INITIAL;
        let tiny = Value::Length(SpecifiedLength::em(0.1));
        assert_eq!(child(Specified::Value(&tiny, ""), &root, false).0, 6.0);
        let one = Value::Length(SpecifiedLength::px(1.0));
        assert_eq!(child(Specified::Value(&one, ""), &root, false).0, 1.0);
        let zero = Value::Length(SpecifiedLength::em(0.0));
        assert_eq!(child(Specified::Value(&zero, ""), &root, false).0, 0.0);
        let smaller = Value::Keyword(K::Smaller);
        let (size, _) = child(Specified::Value(&smaller, ""), &root, false);
        assert!((size - 13.333_333).abs() < 1e-3);
        let huge = Value::Length(SpecifiedLength::px(f32::INFINITY));
        assert_eq!(
            child(Specified::Value(&huge, ""), &root, false).0,
            MAX_FONT_SIZE
        );
    }

    #[test]
    fn weights_step_from_the_parent() {
        let bolder = Value::Keyword(K::Bolder);
        let lighter = Value::Keyword(K::Lighter);
        assert_eq!(weight(Specified::Value(&bolder, ""), 400), 700);
        assert_eq!(weight(Specified::Value(&bolder, ""), 700), 900);
        assert_eq!(weight(Specified::Value(&lighter, ""), 700), 400);
        assert_eq!(
            weight(Specified::Value(&Value::Number(650.0), ""), 400),
            650
        );
        assert_eq!(weight(Specified::Inherit, 300), 300);
    }
}
