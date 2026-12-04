use super::*;

const WIDE: MediaEnvironment = MediaEnvironment {
    width: 800.0,
    height: 800.0,
    color_scheme: ColorScheme::Light,
};
const NARROW: MediaEnvironment = MediaEnvironment {
    width: 480.0,
    height: 800.0,
    color_scheme: ColorScheme::Light,
};

fn list(css: &str) -> MediaQueryList {
    let mut input = Parser::new(css);
    parse_media_query_list(&mut input)
}

/// Whether `css` matches at 800 and at 480.
fn at_both(css: &str) -> (bool, bool) {
    let list = list(css);
    (list.matches(&WIDE), list.matches(&NARROW))
}

#[test]
fn width_bounds_are_inclusive() {
    assert!(MediaFeature::MaxWidth(480.0).matches(&NARROW));
    assert!(!MediaFeature::MaxWidth(479.0).matches(&NARROW));
    assert!(MediaFeature::MinWidth(480.0).matches(&NARROW));
}

#[test]
fn mail_breakpoints_at_800_and_480() {
    assert_eq!(at_both("only screen and (max-width:600px)"), (false, true));
    assert_eq!(at_both("screen and (max-width: 480px)"), (false, true));
    assert_eq!(at_both("(min-width:601px)"), (true, false));
    assert_eq!(at_both("all and (max-device-width: 480px)"), (false, true));
    assert_eq!(
        at_both("only screen and (min-device-width: 481px)"),
        (true, false)
    );
    assert_eq!(at_both("screen and (max-width: 37.5em)"), (false, true));
    assert_eq!(at_both("(width: 800px)"), (true, false));
    assert_eq!(at_both("(width <= 600px)"), (false, true));
    assert_eq!(at_both("(400px < width < 700px)"), (false, true));
    assert_eq!(at_both("(600px >= width)"), (false, true));
}

#[test]
fn types_and_negation() {
    assert_eq!(at_both(""), (true, true));
    assert_eq!(at_both("all"), (true, true));
    assert_eq!(at_both("print"), (false, false));
    assert_eq!(at_both("not print"), (true, true));
    assert_eq!(at_both("not screen and (max-width: 600px)"), (true, false));
    assert_eq!(
        at_both("print, screen and (max-width: 600px)"),
        (false, true)
    );
    assert_eq!(at_both("not (max-width: 600px)"), (true, false));
}

#[test]
fn other_features() {
    assert_eq!(at_both("(prefers-color-scheme: dark)"), (false, false));
    assert_eq!(at_both("(prefers-color-scheme: light)"), (true, true));
    assert_eq!(at_both("(orientation: portrait)"), (true, true));
    assert_eq!(at_both("(orientation: landscape)"), (false, false));
    assert_eq!(
        at_both("(-webkit-min-device-pixel-ratio: 2)"),
        (false, false)
    );
    assert_eq!(
        at_both("screen and (-webkit-min-device-pixel-ratio: 0)"),
        (true, true)
    );
    assert_eq!(at_both("(-webkit-max-device-pixel-ratio: 1)"), (true, true));
    assert_eq!(at_both("(-webkit-device-pixel-ratio: 1)"), (true, true));
    assert_eq!(at_both("(min-device-pixel-ratio: 0)"), (false, false));
    assert_eq!(at_both("(-webkit-min-width: 0)"), (false, false));
    assert_eq!(at_both("(min-resolution: 1dppx)"), (true, true));
    assert_eq!(at_both("(color)"), (true, true));
}

#[test]
fn unknown_and_malformed_queries_never_match() {
    assert_eq!(at_both("(hover: hover)"), (false, false));
    assert_eq!(at_both("not (hover: hover)"), (false, false));
    assert_eq!(at_both("screen yahoo"), (false, false));
    assert_eq!(at_both("screen and max-width: 600px"), (false, false));
    assert_eq!(at_both("(min-width: 10%)"), (false, false));
    assert_eq!(at_both("garbage!!, screen"), (true, true));
}

#[test]
fn not_and_unknown_features() {
    let mut dark = MediaQuery {
        negated: false,
        media_type: MediaType::All,
        features: vec![MediaFeature::PrefersColorScheme(ColorScheme::Dark)],
    };
    assert!(!dark.matches(&NARROW));
    dark.negated = true;
    assert!(dark.matches(&NARROW));
    let unknown = MediaQuery {
        negated: true,
        media_type: MediaType::All,
        features: vec![MediaFeature::Unknown],
    };
    assert!(
        !unknown.matches(&NARROW),
        "`not` must not invert an unknown"
    );
}
