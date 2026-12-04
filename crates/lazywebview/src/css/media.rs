//! `@media` conditions, and evaluating them against the render's viewport.
//!
//! Mail uses `@media` for one thing: stacking a layout below a width
//! (`max-width: 480px` is the commonest), plus the odd
//! `prefers-color-scheme`. Anything this cannot represent parses to a query
//! that never matches, as a browser treats an unknown feature; a malformed
//! query in a list is "not all" without spoiling the others (Media Queries
//! 4 §3.2).

use cssparser::{Parser, Token};

use super::length::{LengthRules, parse_length, parse_number};
use super::tokens::{PResult, invalid, lower};
use crate::ColorScheme;

/// What a media query is evaluated against.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MediaEnvironment {
    /// The viewport in CSS px.
    pub width: f32,
    pub height: f32,
    pub color_scheme: ColorScheme,
}

/// A comma-separated list of queries: true when any is. An empty list (no
/// condition, `@media all`) is true.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MediaQueryList(pub Vec<MediaQuery>);

/// `[not] type and (feature) and (feature)…`
#[derive(Debug, Clone, PartialEq)]
pub struct MediaQuery {
    pub negated: bool,
    pub media_type: MediaType,
    pub features: Vec<MediaFeature>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaType {
    All,
    Screen,
    /// `print`, `speech` and unknown types: never this render.
    Other,
}

/// The render's device pixel ratio: the references are taken at 1.
const DEVICE_PIXEL_RATIO: f32 = 1.0;

/// One `(feature)`, lengths already in px (`em` in a media query is the
/// initial font size, 16px).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MediaFeature {
    MinWidth(f32),
    MaxWidth(f32),
    MinHeight(f32),
    MaxHeight(f32),
    PrefersColorScheme(ColorScheme),
    /// `orientation: portrait` is true; `landscape` false.
    Portrait(bool),
    /// Device pixels per CSS px.
    MinResolution(f32),
    MaxResolution(f32),
    /// A feature that holds for every screen this engine renders for
    /// (`(color)`, `(width)`).
    Always,
    /// A feature or syntax not understood; never matches.
    Unknown,
}

impl MediaQueryList {
    pub fn matches(&self, environment: &MediaEnvironment) -> bool {
        self.0.is_empty() || self.0.iter().any(|query| query.matches(environment))
    }
}

impl MediaQuery {
    /// `not all`: what a malformed query becomes.
    const NOT_ALL: MediaQuery = MediaQuery {
        negated: false,
        media_type: MediaType::Other,
        features: Vec::new(),
    };

    pub fn matches(&self, environment: &MediaEnvironment) -> bool {
        // A query with a feature the engine does not know is "not all"
        // (Media Queries 4 §3.2), and `not` does not turn that into a match.
        if self.features.contains(&MediaFeature::Unknown) {
            return false;
        }
        let type_matches = self.media_type != MediaType::Other;
        let features_match = self.features.iter().all(|f| f.matches(environment));
        (type_matches && features_match) != self.negated
    }
}

impl MediaFeature {
    pub fn matches(self, environment: &MediaEnvironment) -> bool {
        match self {
            MediaFeature::MinWidth(px) => environment.width >= px,
            MediaFeature::MaxWidth(px) => environment.width <= px,
            MediaFeature::MinHeight(px) => environment.height >= px,
            MediaFeature::MaxHeight(px) => environment.height <= px,
            MediaFeature::PrefersColorScheme(scheme) => environment.color_scheme == scheme,
            MediaFeature::Portrait(portrait) => {
                (environment.height >= environment.width) == portrait
            }
            MediaFeature::MinResolution(dppx) => DEVICE_PIXEL_RATIO >= dppx,
            MediaFeature::MaxResolution(dppx) => DEVICE_PIXEL_RATIO <= dppx,
            MediaFeature::Always => true,
            MediaFeature::Unknown => false,
        }
    }
}

/// Parses an `@media` prelude (or a `<style media>` attribute).
pub fn parse_media_query_list(input: &mut Parser<'_>) -> MediaQueryList {
    if input.is_exhausted() {
        return MediaQueryList::default();
    }
    let queries = input.parse_comma_separated_ignoring_errors(|input| {
        let state = input.state();
        match input.parse_entirely(query) {
            Ok(query) => Ok::<MediaQuery, cssparser::ParseError<()>>(query),
            Err(_) => {
                input.reset(&state);
                while input.next().is_ok() {}
                Ok(MediaQuery::NOT_ALL)
            }
        }
    });
    MediaQueryList(queries)
}

fn query(input: &mut Parser<'_>) -> PResult<MediaQuery> {
    let mut negated = false;
    let mut media_type = MediaType::All;
    let mut features = Vec::new();
    if let Ok(ident) = input.try_parse(|i| i.expect_ident_cloned()) {
        let mut buffer = [0; 40];
        let mut name = lower(&ident, &mut buffer).unwrap_or("").to_owned();
        if name == "not" || name == "only" {
            negated = name == "not";
            match input.try_parse(|i| i.expect_ident_cloned()) {
                Ok(ident) => name = ident.to_ascii_lowercase(),
                // Level 4: `not (feature)`.
                Err(_) if negated => {
                    features_after(input, &mut features, true)?;
                    return Ok(MediaQuery {
                        negated,
                        media_type,
                        features,
                    });
                }
                Err(_) => return invalid(),
            }
        }
        media_type = match name.as_str() {
            "all" => MediaType::All,
            "screen" => MediaType::Screen,
            "and" | "or" | "not" | "only" | "layer" => return invalid(),
            _ => MediaType::Other,
        };
        features_after(input, &mut features, false)?;
    } else {
        features_after(input, &mut features, true)?;
    }
    Ok(MediaQuery {
        negated,
        media_type,
        features,
    })
}

/// `(feature) and (feature)…`; after a media type every feature is
/// introduced by `and`.
fn features_after(
    input: &mut Parser<'_>,
    features: &mut Vec<MediaFeature>,
    first_bare: bool,
) -> PResult<()> {
    let mut needs_and = !first_bare;
    while !input.is_exhausted() {
        if needs_and {
            input.expect_ident_matching("and")?;
        }
        input.expect_parenthesis_block()?;
        input.parse_nested_block(|i| feature(i, features))?;
        needs_and = true;
    }
    Ok(())
}

/// The inside of one `( … )`.
fn feature(input: &mut Parser<'_>, features: &mut Vec<MediaFeature>) -> PResult<()> {
    if let Ok(name) = input.try_parse(|i| i.expect_ident_cloned()) {
        let mut buffer = [0; 40];
        let name = lower(&name, &mut buffer).unwrap_or("");
        if input.is_exhausted() {
            features.push(boolean_feature(name));
            return Ok(());
        }
        if input.try_parse(|i| i.expect_colon()).is_ok() {
            return plain_feature(name, input, features);
        }
        let operator = comparison(input)?;
        let value = media_length(input)?;
        return range(name, operator, value, features);
    }
    // `value op name [op value]`.
    let low = media_length(input)?;
    let first = comparison(input)?;
    let name = input.expect_ident_cloned()?.to_ascii_lowercase();
    range(&name, first.flipped(), low, features)?;
    if !input.is_exhausted() {
        let second = comparison(input)?;
        let high = media_length(input)?;
        range(&name, second, high, features)?;
    }
    Ok(())
}

/// `<`, `<=`, `>`, `>=` or `=`, as "the feature is … the value".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Comparison {
    Less,
    Greater,
    Equal,
}

impl Comparison {
    fn flipped(self) -> Comparison {
        match self {
            Comparison::Less => Comparison::Greater,
            Comparison::Greater => Comparison::Less,
            Comparison::Equal => Comparison::Equal,
        }
    }
}

/// Strict and non-strict comparisons are treated alike: the viewport is
/// whole pixels and breakpoints are written to avoid the edge.
fn comparison(input: &mut Parser<'_>) -> PResult<Comparison> {
    let comparison = match input.next()? {
        Token::Delim('<') => Comparison::Less,
        Token::Delim('>') => Comparison::Greater,
        Token::Delim('=') => return Ok(Comparison::Equal),
        _ => return invalid(),
    };
    let state = input.state();
    if !matches!(input.next_including_whitespace(), Ok(Token::Delim('='))) {
        input.reset(&state);
    }
    Ok(comparison)
}

/// Builds the feature for one side of a range comparison.
type Bound = fn(f32) -> MediaFeature;

fn range(
    name: &str,
    comparison: Comparison,
    value: f32,
    features: &mut Vec<MediaFeature>,
) -> PResult<()> {
    let (min, max): (Bound, Bound) = match name {
        "width" | "device-width" => (MediaFeature::MinWidth, MediaFeature::MaxWidth),
        "height" | "device-height" => (MediaFeature::MinHeight, MediaFeature::MaxHeight),
        _ => {
            features.push(MediaFeature::Unknown);
            return Ok(());
        }
    };
    match comparison {
        Comparison::Less => features.push(max(value)),
        Comparison::Greater => features.push(min(value)),
        Comparison::Equal => features.extend([min(value), max(value)]),
    }
    Ok(())
}

fn boolean_feature(name: &str) -> MediaFeature {
    match name {
        "width"
        | "height"
        | "device-width"
        | "device-height"
        | "color"
        | "orientation"
        | "prefers-color-scheme" => MediaFeature::Always,
        _ => MediaFeature::Unknown,
    }
}

/// `name: value`.
fn plain_feature(
    name: &str,
    input: &mut Parser<'_>,
    features: &mut Vec<MediaFeature>,
) -> PResult<()> {
    // Chrome knows the pixel ratio only by its prefixed names, with `min-`
    // and `max-` after the prefix: `-webkit-min-device-pixel-ratio`.
    let (webkit, name) = name
        .strip_prefix("-webkit-")
        .map_or((false, name), |rest| (true, rest));
    let prefixes = [("min-", Comparison::Greater), ("max-", Comparison::Less)];
    let (comparison, base) = prefixes
        .iter()
        .find_map(|(prefix, comparison)| name.strip_prefix(prefix).map(|base| (*comparison, base)))
        .unwrap_or((Comparison::Equal, name));
    let feature = match (webkit, base) {
        (true, "device-pixel-ratio") => parse_number(input)?,
        (false, "width" | "height" | "device-width" | "device-height") => {
            return range(base, comparison, media_length(input)?, features);
        }
        (false, "resolution") => resolution(input)?,
        (false, "prefers-color-scheme") if comparison == Comparison::Equal => {
            let scheme = input.expect_ident_cloned()?;
            features.push(match scheme.to_ascii_lowercase().as_str() {
                "dark" => MediaFeature::PrefersColorScheme(ColorScheme::Dark),
                "light" => MediaFeature::PrefersColorScheme(ColorScheme::Light),
                _ => MediaFeature::Unknown,
            });
            return Ok(());
        }
        (false, "orientation") if comparison == Comparison::Equal => {
            let orientation = input.expect_ident_cloned()?;
            features.push(match orientation.to_ascii_lowercase().as_str() {
                "portrait" => MediaFeature::Portrait(true),
                "landscape" => MediaFeature::Portrait(false),
                _ => MediaFeature::Unknown,
            });
            return Ok(());
        }
        _ => {
            while input.next().is_ok() {}
            features.push(MediaFeature::Unknown);
            return Ok(());
        }
    };
    match comparison {
        Comparison::Greater => features.push(MediaFeature::MinResolution(feature)),
        Comparison::Less => features.push(MediaFeature::MaxResolution(feature)),
        Comparison::Equal => features.extend([
            MediaFeature::MinResolution(feature),
            MediaFeature::MaxResolution(feature),
        ]),
    }
    Ok(())
}

/// A length in px, relative units against the initial font size.
fn media_length(input: &mut Parser<'_>) -> PResult<f32> {
    let length = parse_length(input, LengthRules::ANY.without_percent())?;
    if length.vw != 0.0 || length.vh != 0.0 {
        return invalid();
    }
    Ok(length.px + (length.em + length.rem) * 16.0)
}

/// A resolution in dots per CSS px.
fn resolution(input: &mut Parser<'_>) -> PResult<f32> {
    match input.next()?.clone() {
        Token::Dimension { value, unit, .. } => match unit.to_ascii_lowercase().as_str() {
            "dppx" | "x" => Ok(value),
            "dpi" => Ok(value / 96.0),
            "dpcm" => Ok(value * 2.54 / 96.0),
            _ => invalid(),
        },
        _ => invalid(),
    }
}

#[cfg(test)]
#[path = "media_tests.rs"]
mod tests;
