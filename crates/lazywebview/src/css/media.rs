//! `@media` conditions, and evaluating them against the render's viewport.
//!
//! Mail uses `@media` for one thing: stacking a layout below a width
//! (`max-width: 480px` is the commonest), plus the odd
//! `prefers-color-scheme`. Anything this cannot represent parses to a query
//! that never matches, as a browser treats an unknown feature.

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

/// One `(feature)`, lengths already in px (`em` in a media query is the
/// initial font size, 16px).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MediaFeature {
    MinWidth(f32),
    MaxWidth(f32),
    MinHeight(f32),
    MaxHeight(f32),
    PrefersColorScheme(ColorScheme),
    /// A feature or syntax not understood; never matches.
    Unknown,
}

impl MediaQueryList {
    pub fn matches(&self, environment: &MediaEnvironment) -> bool {
        self.0.is_empty() || self.0.iter().any(|query| query.matches(environment))
    }
}

impl MediaQuery {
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
            MediaFeature::Unknown => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NARROW: MediaEnvironment = MediaEnvironment {
        width: 480.0,
        height: 800.0,
        color_scheme: ColorScheme::Light,
    };

    fn query(media_type: MediaType, features: Vec<MediaFeature>) -> MediaQuery {
        MediaQuery {
            negated: false,
            media_type,
            features,
        }
    }

    #[test]
    fn width_bounds_are_inclusive() {
        assert!(MediaFeature::MaxWidth(480.0).matches(&NARROW));
        assert!(!MediaFeature::MaxWidth(479.0).matches(&NARROW));
        assert!(MediaFeature::MinWidth(480.0).matches(&NARROW));
    }

    #[test]
    fn a_list_matches_when_any_query_does() {
        let print = query(MediaType::Other, Vec::new());
        let mobile = query(MediaType::Screen, vec![MediaFeature::MaxWidth(600.0)]);
        assert!(MediaQueryList(vec![print.clone(), mobile]).matches(&NARROW));
        assert!(!MediaQueryList(vec![print]).matches(&NARROW));
        assert!(MediaQueryList::default().matches(&NARROW));
    }

    #[test]
    fn not_and_unknown_features() {
        let mut dark = query(
            MediaType::All,
            vec![MediaFeature::PrefersColorScheme(ColorScheme::Dark)],
        );
        assert!(!dark.matches(&NARROW));
        dark.negated = true;
        assert!(dark.matches(&NARROW));
        let mut unknown = query(MediaType::All, vec![MediaFeature::Unknown]);
        assert!(!unknown.matches(&NARROW));
        unknown.negated = true;
        assert!(
            !unknown.matches(&NARROW),
            "`not` must not invert an unknown"
        );
    }
}
