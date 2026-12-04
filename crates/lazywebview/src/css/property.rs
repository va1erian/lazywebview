//! The longhand properties the engine implements.
//!
//! Shorthands (`margin`, `border`, `background`, `font`, …) are expanded by
//! the parser into these, so the cascade only ever sees longhands. Adding a
//! property is local: a line here, its value grammar in the parser, a field
//! in [`ComputedStyle`](crate::style::ComputedStyle) and the arm in the
//! cascade that computes it. Unknown properties are dropped at parse time.

macro_rules! properties {
    ($($variant:ident = $text:literal, $inherited:literal;)*) => {
        /// A longhand property.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum PropertyId { $($variant,)* }

        impl PropertyId {
            /// Every property, in declaration order.
            pub const ALL: &[PropertyId] = &[$(PropertyId::$variant,)*];

            /// How many properties there are: the length of a table indexed
            /// by [`PropertyId::index`].
            pub const COUNT: usize = Self::ALL.len();

            pub fn index(self) -> usize {
                self as usize
            }

            /// The property for a lower-cased name; `None` for a shorthand
            /// or anything not implemented.
            pub fn from_name(name: &str) -> Option<PropertyId> {
                match name {
                    $($text => Some(PropertyId::$variant),)*
                    _ => None,
                }
            }

            pub fn name(self) -> &'static str {
                match self {
                    $(PropertyId::$variant => $text,)*
                }
            }

            /// Whether an element takes the property from its parent when
            /// no declaration sets it.
            pub fn inherited(self) -> bool {
                match self {
                    $(PropertyId::$variant => $inherited,)*
                }
            }
        }
    };
}

properties! {
    Display = "display", false;
    Position = "position", false;
    Float = "float", false;
    Clear = "clear", false;
    Visibility = "visibility", true;
    OverflowX = "overflow-x", false;
    OverflowY = "overflow-y", false;
    BoxSizing = "box-sizing", false;
    Width = "width", false;
    Height = "height", false;
    MinWidth = "min-width", false;
    MinHeight = "min-height", false;
    MaxWidth = "max-width", false;
    MaxHeight = "max-height", false;
    MarginTop = "margin-top", false;
    MarginRight = "margin-right", false;
    MarginBottom = "margin-bottom", false;
    MarginLeft = "margin-left", false;
    PaddingTop = "padding-top", false;
    PaddingRight = "padding-right", false;
    PaddingBottom = "padding-bottom", false;
    PaddingLeft = "padding-left", false;
    BorderTopWidth = "border-top-width", false;
    BorderRightWidth = "border-right-width", false;
    BorderBottomWidth = "border-bottom-width", false;
    BorderLeftWidth = "border-left-width", false;
    BorderTopStyle = "border-top-style", false;
    BorderRightStyle = "border-right-style", false;
    BorderBottomStyle = "border-bottom-style", false;
    BorderLeftStyle = "border-left-style", false;
    BorderTopColor = "border-top-color", false;
    BorderRightColor = "border-right-color", false;
    BorderBottomColor = "border-bottom-color", false;
    BorderLeftColor = "border-left-color", false;
    BorderTopLeftRadius = "border-top-left-radius", false;
    BorderTopRightRadius = "border-top-right-radius", false;
    BorderBottomRightRadius = "border-bottom-right-radius", false;
    BorderBottomLeftRadius = "border-bottom-left-radius", false;
    BorderCollapse = "border-collapse", true;
    BorderSpacing = "border-spacing", true;
    CaptionSide = "caption-side", true;
    TableLayout = "table-layout", false;
    VerticalAlign = "vertical-align", false;
    Color = "color", true;
    BackgroundColor = "background-color", false;
    BackgroundImage = "background-image", false;
    BackgroundPositionX = "background-position-x", false;
    BackgroundPositionY = "background-position-y", false;
    BackgroundSize = "background-size", false;
    BackgroundRepeat = "background-repeat", false;
    Opacity = "opacity", false;
    FontFamily = "font-family", true;
    FontSize = "font-size", true;
    FontWeight = "font-weight", true;
    FontStyle = "font-style", true;
    LineHeight = "line-height", true;
    Direction = "direction", true;
    TextAlign = "text-align", true;
    TextIndent = "text-indent", true;
    TextDecorationLine = "text-decoration-line", false;
    TextTransform = "text-transform", true;
    LetterSpacing = "letter-spacing", true;
    WordSpacing = "word-spacing", true;
    WhiteSpace = "white-space", true;
    WordBreak = "word-break", true;
    OverflowWrap = "overflow-wrap", true;
    ListStyleType = "list-style-type", true;
    ListStylePosition = "list-style-position", true;
    ObjectFit = "object-fit", false;
    Top = "top", false;
    Right = "right", false;
    Bottom = "bottom", false;
    Left = "left", false;
    ZIndex = "z-index", false;
    TextOverflow = "text-overflow", false;
    EmptyCells = "empty-cells", true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_shorthands_are_unknown() {
        for &property in PropertyId::ALL {
            assert_eq!(PropertyId::from_name(property.name()), Some(property));
        }
        assert_eq!(PropertyId::from_name("margin"), None);
        assert!(PropertyId::Color.inherited());
        assert!(!PropertyId::Width.inherited());
        for (index, &property) in PropertyId::ALL.iter().enumerate() {
            assert_eq!(property.index(), index);
        }
    }
}
