//! Specified values: what a declaration says, before the cascade resolves
//! it against an element (relative units, `currentcolor`, inheritance).
//!
//! Absolute units are converted to px when parsed; every other length is a
//! [`SpecifiedLength`], a sum of unit terms, which is also what `calc()` of
//! the units in scope reduces to (sums and products by numbers keep it a
//! sum). The cascade resolves one to a computed
//! [`LengthPercentage`](crate::style::computed::LengthPercentage) with no allocation.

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

/// A `linear-gradient()`.
#[derive(Debug, Clone, PartialEq)]
pub struct Gradient {
    /// CSS degrees: 0 points up, 90 right.
    pub angle: f32,
    /// Colour stops; a missing position is spread evenly when computed.
    pub stops: Vec<(Color, Option<SpecifiedLength>)>,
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
    /// A `url(…)`, as written.
    Url(Box<str>),
    LinearGradient(Box<Gradient>),
    /// A `font-family` list, normalised to `a, "b c", sans-serif`.
    FontFamily(Box<str>),
    /// Longhands that take two components (`border-top-left-radius: 4px
    /// 2px`, `background-size: auto 50%`, `border-spacing`).
    Pair(Box<[Value; 2]>),
}

macro_rules! keywords {
    ($($variant:ident = $text:literal,)*) => {
        /// Every keyword a property in scope accepts, spelt as Chrome
        /// serialises it.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Keyword { $($variant,)* }

        impl Keyword {
            /// The keyword for an identifier the tokenizer has already
            /// lower-cased (CSS keywords are ASCII case-insensitive).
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
    Static = "static",
    Relative = "relative",
    Absolute = "absolute",
    Fixed = "fixed",
    Sticky = "sticky",
    Left = "left",
    Right = "right",
    Both = "both",
    Visible = "visible",
    Hidden = "hidden",
    Collapse = "collapse",
    Scroll = "scroll",
    Clip = "clip",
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
    Smaller = "smaller",
    Larger = "larger",
    Start = "start",
    End = "end",
    Center = "center",
    Justify = "justify",
    WebkitLeft = "-webkit-left",
    WebkitRight = "-webkit-right",
    WebkitCenter = "-webkit-center",
    MatchParent = "match-parent",
    Underline = "underline",
    Overline = "overline",
    LineThrough = "line-through",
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
    LowerAlpha = "lower-alpha",
    UpperAlpha = "upper-alpha",
    LowerRoman = "lower-roman",
    UpperRoman = "upper-roman",
    LowerLatin = "lower-latin",
    UpperLatin = "upper-latin",
    Outside = "outside",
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
}
