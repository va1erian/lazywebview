//! Specified values: what a declaration says, before the cascade resolves
//! it against an element (relative units, `currentcolor`, inheritance).
//!
//! Absolute units are converted to px when parsed; every other length is a
//! [`SpecifiedLength`], a sum of unit terms, which is also what `calc()` of
//! the units in scope reduces to (sums and products by numbers keep it a
//! sum). The cascade resolves one to a computed
//! [`LengthPercentage`](crate::style::computed::LengthPercentage) with no allocation.
//!
//! A value holds no string of its own: a URL or a `font-family` list is a
//! [`TextRange`] into the text the declaration was parsed from, so parsing
//! the thousands of `style=` attributes of a mail allocates nothing per
//! declaration.

use crate::geom::Color;

/// `px + em·font-size + rem·root-font-size + vw·width/100 + vh·height/100 +
/// percent% of a base the property defines`. `12px` is `{ px: 12, .. }`,
/// `50%` is `{ percent: 50, .. }`, `calc(100% - 2em)` is
/// `{ percent: 100, em: -2, .. }`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SpecifiedLength {
    pub px: f32,
    pub em: f32,
    pub rem: f32,
    pub vw: f32,
    pub vh: f32,
    pub percent: f32,
}

impl SpecifiedLength {
    pub const fn px(px: f32) -> Self {
        SpecifiedLength {
            px,
            em: 0.0,
            rem: 0.0,
            vw: 0.0,
            vh: 0.0,
            percent: 0.0,
        }
    }

    pub const fn percent(percent: f32) -> Self {
        SpecifiedLength {
            percent,
            ..SpecifiedLength::px(0.0)
        }
    }

    pub const fn em(em: f32) -> Self {
        SpecifiedLength {
            em,
            ..SpecifiedLength::px(0.0)
        }
    }

    pub fn plus(self, other: SpecifiedLength) -> Self {
        SpecifiedLength {
            px: self.px + other.px,
            em: self.em + other.em,
            rem: self.rem + other.rem,
            vw: self.vw + other.vw,
            vh: self.vh + other.vh,
            percent: self.percent + other.percent,
        }
    }

    pub fn times(self, factor: f32) -> Self {
        SpecifiedLength {
            px: self.px * factor,
            em: self.em * factor,
            rem: self.rem * factor,
            vw: self.vw * factor,
            vh: self.vh * factor,
            percent: self.percent * factor,
        }
    }

    /// Whether every term is zero or positive: the test a property that
    /// rejects negative lengths applies to a plain (non-`calc`) value.
    pub fn is_non_negative(self) -> bool {
        [self.px, self.em, self.rem, self.vw, self.vh, self.percent]
            .iter()
            .all(|&term| term >= 0.0)
    }
}

/// A byte range of the text a declaration was parsed from: a style
/// sheet's source, a `style=` attribute, or the attribute a presentational
/// hint came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TextRange {
    pub start: u32,
    pub end: u32,
}

impl TextRange {
    /// The range of `part`, a sub-slice of `whole` found by address; `None`
    /// when it is not inside `whole`.
    pub fn within(whole: &str, part: &str) -> Option<TextRange> {
        let offset = (part.as_ptr() as usize).checked_sub(whole.as_ptr() as usize)?;
        let end = offset.checked_add(part.len())?;
        if end > whole.len() {
            return None;
        }
        Some(TextRange {
            start: u32::try_from(offset).ok()?,
            end: u32::try_from(end).ok()?,
        })
    }

    /// The text it covers in `source`; empty if it does not fit.
    pub fn of(self, source: &str) -> &str {
        source
            .get(self.start as usize..self.end as usize)
            .unwrap_or("")
    }
}

/// A `linear-gradient()`.
#[derive(Debug, Clone, PartialEq)]
pub struct Gradient {
    /// CSS degrees: 0 points up, 90 right.
    pub angle: f32,
    /// Colour stops; a missing position is spread evenly when computed.
    pub stops: Vec<(Color, Option<SpecifiedLength>)>,
}

/// One component of a two-value longhand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LengthOrAuto {
    Auto,
    Length(SpecifiedLength),
}

/// The `text-decoration-line` keywords a declaration names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DecorationLines {
    pub underline: bool,
    pub overline: bool,
    pub line_through: bool,
}

/// One declaration's value, validated for its property by the parser.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// Property keywords, and the CSS-wide `inherit`, `initial`, `unset`.
    Keyword(Keyword),
    Length(SpecifiedLength),
    /// A bare number: `line-height: 1.5`, `opacity`, `font-weight: 700`.
    Number(f32),
    /// A colour; `currentcolor` is [`Keyword::Currentcolor`].
    Color(Color),
    /// A URL, exactly as written between the quotes or parentheses.
    Url(TextRange),
    LinearGradient(Box<Gradient>),
    /// A validated `font-family` list as written; the cascade normalises it.
    FontFamily(TextRange),
    /// Longhands that take two components (`border-top-left-radius: 4px
    /// 2px`, `background-size: auto 50%`, `border-spacing`).
    Pair([LengthOrAuto; 2]),
    Decoration(DecorationLines),
}

macro_rules! keywords {
    ($($(#[$meta:meta])* $variant:ident = $text:literal,)*) => {
        /// Every keyword a property in scope accepts, spelt as Chrome
        /// serialises it.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Keyword { $($(#[$meta])* $variant,)* }

        impl Keyword {
            /// The keyword for an identifier already lower-cased (CSS
            /// keywords are ASCII case-insensitive).
            pub fn from_name(name: &str) -> Option<Keyword> {
                match name {
                    $($text => Some(Keyword::$variant),)*
                    _ => None,
                }
            }

            pub fn name(self) -> &'static str {
                match self {
                    $(Keyword::$variant => $text,)*
                }
            }
        }
    };
}

keywords! {
    Auto = "auto",
    None = "none",
    Normal = "normal",
    Inherit = "inherit",
    Initial = "initial",
    Unset = "unset",
    Revert = "revert",
    RevertLayer = "revert-layer",
    Currentcolor = "currentcolor",
    Transparent = "transparent",
    Block = "block",
    Inline = "inline",
    InlineBlock = "inline-block",
    ListItem = "list-item",
    Table = "table",
    InlineTable = "inline-table",
    TableRowGroup = "table-row-group",
    TableHeaderGroup = "table-header-group",
    TableFooterGroup = "table-footer-group",
    TableRow = "table-row",
    TableColumnGroup = "table-column-group",
    TableColumn = "table-column",
    TableCell = "table-cell",
    TableCaption = "table-caption",
    FlowRoot = "flow-root",
    Contents = "contents",
    Flex = "flex",
    InlineFlex = "inline-flex",
    Grid = "grid",
    InlineGrid = "inline-grid",
    WebkitBox = "-webkit-box",
    WebkitInlineBox = "-webkit-inline-box",
    Static = "static",
    Relative = "relative",
    Absolute = "absolute",
    Fixed = "fixed",
    Sticky = "sticky",
    WebkitSticky = "-webkit-sticky",
    Left = "left",
    Right = "right",
    Both = "both",
    InlineStart = "inline-start",
    InlineEnd = "inline-end",
    Visible = "visible",
    Hidden = "hidden",
    Ellipsis = "ellipsis",
    Show = "show",
    Hide = "hide",
    Collapse = "collapse",
    Scroll = "scroll",
    Clip = "clip",
    Overlay = "overlay",
    ContentBox = "content-box",
    BorderBox = "border-box",
    PaddingBox = "padding-box",
    Solid = "solid",
    Dashed = "dashed",
    Dotted = "dotted",
    Double = "double",
    Groove = "groove",
    Ridge = "ridge",
    Inset = "inset",
    Outset = "outset",
    Thin = "thin",
    Medium = "medium",
    Thick = "thick",
    Separate = "separate",
    Baseline = "baseline",
    Sub = "sub",
    Super = "super",
    TextTop = "text-top",
    TextBottom = "text-bottom",
    Middle = "middle",
    WebkitBaselineMiddle = "-webkit-baseline-middle",
    Top = "top",
    Bottom = "bottom",
    Italic = "italic",
    Oblique = "oblique",
    Bold = "bold",
    Bolder = "bolder",
    Lighter = "lighter",
    XxSmall = "xx-small",
    XSmall = "x-small",
    Small = "small",
    Large = "large",
    XLarge = "x-large",
    XxLarge = "xx-large",
    XxxLarge = "xxx-large",
    WebkitXxxLarge = "-webkit-xxx-large",
    Smaller = "smaller",
    Larger = "larger",
    Ltr = "ltr",
    Rtl = "rtl",
    Start = "start",
    End = "end",
    Center = "center",
    Justify = "justify",
    WebkitLeft = "-webkit-left",
    WebkitRight = "-webkit-right",
    WebkitCenter = "-webkit-center",
    MatchParent = "match-parent",
    /// `th`'s UA alignment: centred unless the parent aligns otherwise.
    InternalCenter = "-internal-center",
    Underline = "underline",
    Overline = "overline",
    LineThrough = "line-through",
    Blink = "blink",
    Capitalize = "capitalize",
    Uppercase = "uppercase",
    Lowercase = "lowercase",
    Nowrap = "nowrap",
    Pre = "pre",
    PreWrap = "pre-wrap",
    PreLine = "pre-line",
    BreakSpaces = "break-spaces",
    BreakAll = "break-all",
    KeepAll = "keep-all",
    BreakWord = "break-word",
    Anywhere = "anywhere",
    Disc = "disc",
    Circle = "circle",
    Square = "square",
    Decimal = "decimal",
    DecimalLeadingZero = "decimal-leading-zero",
    LowerGreek = "lower-greek",
    LowerAlpha = "lower-alpha",
    UpperAlpha = "upper-alpha",
    LowerRoman = "lower-roman",
    UpperRoman = "upper-roman",
    Outside = "outside",
    Inside = "inside",
    Fill = "fill",
    Contain = "contain",
    Cover = "cover",
    ScaleDown = "scale-down",
    Repeat = "repeat",
    RepeatX = "repeat-x",
    RepeatY = "repeat-y",
    NoRepeat = "no-repeat",
    Light = "light",
    Dark = "dark",
    /// The document's link colour (`<body link>`, else Chrome's blue).
    WebkitLink = "-webkit-link",
    /// Quirks-mode tables: the document's text colour, not the parent's.
    InternalQuirkInherit = "-internal-quirk-inherit",
}

impl Keyword {
    /// `inherit`, `initial`, `unset` and the `revert`s, which every
    /// property accepts.
    pub fn is_css_wide(self) -> bool {
        matches!(
            self,
            Keyword::Inherit
                | Keyword::Initial
                | Keyword::Unset
                | Keyword::Revert
                | Keyword::RevertLayer
        )
    }

    /// Keywords only the UA style sheet may use.
    pub fn is_internal(self) -> bool {
        matches!(
            self,
            Keyword::InternalCenter | Keyword::InternalQuirkInherit
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keywords_round_trip_through_their_names() {
        for name in [
            "auto",
            "inline-block",
            "-webkit-center",
            "currentcolor",
            "dark",
        ] {
            assert_eq!(Keyword::from_name(name).map(Keyword::name), Some(name));
        }
        assert_eq!(Keyword::from_name("Auto"), None);
        assert_eq!(Keyword::from_name("flexbox"), None);
    }

    #[test]
    fn text_ranges_are_found_by_address_and_never_panic() {
        let whole = "color: red; font-family: Arial";
        let part = whole.get(25..).unwrap_or("");
        let range = TextRange::within(whole, part);
        assert_eq!(range.map(|r| r.of(whole)), Some("Arial"));
        assert_eq!(TextRange::within(whole, "elsewhere"), None);
        assert_eq!(TextRange { start: 9, end: 3 }.of(whole), "");
        assert_eq!(TextRange { start: 0, end: 999 }.of(whole), "");
    }

    #[test]
    fn lengths_sum_and_scale_per_unit() {
        let sum = SpecifiedLength::percent(100.0).plus(SpecifiedLength::em(-2.0));
        assert_eq!(sum.times(0.5).percent, 50.0);
        assert_eq!(sum.times(0.5).em, -1.0);
        assert!(!sum.is_non_negative());
    }
}
