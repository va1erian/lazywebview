//! Computed values: what the cascade resolved for one element, in the form
//! layout and paint read.
//!
//! [`ComputedStyle`] is `Copy` and holds no heap data: font families and
//! background images are ids into tables in [`Styles`](super::Styles). So a
//! style is built by copying its parent's [`Inherited`] block and then
//! applying declarations, with no allocation per element. Relative units
//! (`em`, `rem`, `vw`, `vh`) are resolved by the cascade; percentages are
//! kept, because what they are a percentage of is only known in layout.

use super::keywords::*;
use crate::geom::{Color, Edges};
use crate::limits::clamp_px;

/// `px + percent% of a base`: a computed length that may contain a
/// percentage (and so may be a `calc()` mixing both).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LengthPercentage {
    pub px: f32,
    pub percent: f32,
}

impl LengthPercentage {
    pub const ZERO: LengthPercentage = LengthPercentage::px(0.0);

    pub const fn px(px: f32) -> Self {
        LengthPercentage { px, percent: 0.0 }
    }

    /// The length against `base` (the containing block's width, mostly).
    pub fn resolve(self, base: f32) -> f32 {
        clamp_px(self.px + self.percent * base / 100.0)
    }

    /// Whether it needs no base: CSS 2.1 treats a percentage whose base is
    /// not definite yet (in intrinsic sizing, say) as `auto`.
    pub fn is_absolute(self) -> bool {
        self.percent == 0.0
    }
}

/// A length that may be `auto`: `width`, `height`, `margin-*`, `min-*`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum LengthAuto {
    #[default]
    Auto,
    Length(LengthPercentage),
}

/// A length that may be `none`: `max-width`, `max-height`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum MaxSize {
    #[default]
    None,
    Length(LengthPercentage),
}

/// `line-height`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum LineHeight {
    /// The font's ascent + descent + line gap.
    #[default]
    Normal,
    /// A multiple of the element's own font size, inherited as the number.
    Number(f32),
    Px(f32),
}

/// `vertical-align`. Percentages are resolved against the line height by
/// the cascade, so a length is px.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum VerticalAlign {
    #[default]
    Baseline,
    Sub,
    Super,
    TextTop,
    TextBottom,
    Middle,
    Top,
    Bottom,
    /// `-webkit-baseline-middle`: the box's middle on the parent's baseline.
    WebkitBaselineMiddle,
    Px(f32),
}

/// `background-size`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum BackgroundSize {
    #[default]
    Auto,
    Cover,
    Contain,
    /// Width and height; `Auto` keeps the image's proportions.
    Explicit(LengthAuto, LengthAuto),
}

/// An index into [`Styles`](super::Styles)' font-family lists. 0 is the
/// initial value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct FontFamilyId(pub u32);

/// An index into [`Styles`](super::Styles)' background images.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BackgroundId(pub u32);

/// How the font size was arrived at, which decides how a descendant's
/// size reacts to a change of font family (Blink's `FontDescription::Size`
/// and generic-family check).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontSizeOrigin {
    /// 1 (`xx-small`) to 8 (`xxx-large`) when it comes from a keyword, else 0.
    pub keyword: u8,
    /// Not relative to the user's default size: set in px somewhere.
    pub absolute: bool,
    /// The size before the minimum font size applies; `em` resolves
    /// against it.
    pub specified: f32,
    /// The family is exactly `monospace`, which has its own default size.
    pub monospace: bool,
}

/// The inherited properties, copied from the parent as one block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Inherited {
    pub color: Color,
    pub font_family: FontFamilyId,
    /// px, at most [`MAX_FONT_SIZE`](crate::limits::MAX_FONT_SIZE).
    pub font_size: f32,
    pub font_size_origin: FontSizeOrigin,
    /// 1 to 1000.
    pub font_weight: u16,
    pub font_style: FontStyle,
    pub line_height: LineHeight,
    pub direction: Direction,
    pub text_align: TextAlign,
    pub text_indent: LengthPercentage,
    pub text_transform: TextTransform,
    /// Extra advance after every character, px (`normal` is 0).
    pub letter_spacing: f32,
    /// Extra advance after every space, px.
    pub word_spacing: f32,
    pub white_space: WhiteSpace,
    pub word_break: WordBreak,
    pub overflow_wrap: OverflowWrap,
    pub visibility: Visibility,
    pub list_style_type: ListStyleType,
    pub list_style_position: ListStylePosition,
    pub border_collapse: BorderCollapse,
    pub caption_side: CaptionSide,
    pub empty_cells: EmptyCells,
    /// Horizontal and vertical `border-spacing`, px.
    pub border_spacing: [f32; 2],
}

/// Everything computed for one element (or anonymous box).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ComputedStyle {
    pub inherited: Inherited,
    pub display: Display,
    pub position: Position,
    /// `top`, `right`, `bottom` and `left`; percentages are kept, as their
    /// base is the containing block.
    pub inset: Edges<LengthAuto>,
    /// `z-index`; `None` is `auto`.
    pub z_index: Option<i32>,
    pub float: Float,
    pub clear: Clear,
    pub overflow_x: Overflow,
    pub overflow_y: Overflow,
    pub box_sizing: BoxSizing,
    pub width: LengthAuto,
    pub height: LengthAuto,
    pub min_width: LengthAuto,
    pub min_height: LengthAuto,
    pub max_width: MaxSize,
    pub max_height: MaxSize,
    pub margin: Edges<LengthAuto>,
    /// Quirks mode only: the top and bottom margins are Chrome's quirky UA
    /// margins (`1__qem`), which layout drops at the top and bottom of the
    /// body and of table cells.
    pub margin_quirk: [bool; 2],
    pub padding: Edges<LengthPercentage>,
    /// px; 0 when the side's style is `none` or `hidden`, as computed.
    pub border_width: Edges<f32>,
    pub border_style: Edges<LineStyle>,
    /// `currentcolor` already resolved.
    pub border_color: Edges<Color>,
    /// Which sides' colour is `currentcolor`: a child inheriting it
    /// resolves it against its own `color`.
    pub border_current_color: Edges<bool>,
    /// Horizontal and vertical radius per corner: top-left, top-right,
    /// bottom-right, bottom-left.
    pub border_radius: [[LengthPercentage; 2]; 4],
    pub vertical_align: VerticalAlign,
    pub table_layout: TableLayout,
    pub background_color: Color,
    pub background_image: Option<BackgroundId>,
    pub background_position: [LengthPercentage; 2],
    pub background_size: BackgroundSize,
    /// Repeat along x and along y.
    pub background_repeat: [bool; 2],
    /// 0 to 1, this element's own; paint multiplies its ancestors'.
    pub opacity: f32,
    pub text_decoration_line: TextDecorationLine,
    pub object_fit: ObjectFit,
    pub text_overflow: TextOverflow,
}

const BLACK: Color = Color {
    r: 0,
    g: 0,
    b: 0,
    a: 255,
};
const TRANSPARENT: Color = Color {
    r: 0,
    g: 0,
    b: 0,
    a: 0,
};

impl Inherited {
    pub const INITIAL: Inherited = Inherited {
        color: BLACK,
        font_family: FontFamilyId(0),
        font_size: 16.0,
        font_size_origin: FontSizeOrigin {
            keyword: 4,
            absolute: false,
            specified: 16.0,
            monospace: false,
        },
        font_weight: 400,
        font_style: FontStyle::Normal,
        line_height: LineHeight::Normal,
        direction: Direction::Ltr,
        text_align: TextAlign::Start,
        text_indent: LengthPercentage::ZERO,
        text_transform: TextTransform::None,
        letter_spacing: 0.0,
        word_spacing: 0.0,
        white_space: WhiteSpace::Normal,
        word_break: WordBreak::Normal,
        overflow_wrap: OverflowWrap::Normal,
        visibility: Visibility::Visible,
        list_style_type: ListStyleType::Disc,
        list_style_position: ListStylePosition::Outside,
        border_collapse: BorderCollapse::Separate,
        caption_side: CaptionSide::Top,
        empty_cells: EmptyCells::Show,
        border_spacing: [0.0, 0.0],
    };
}

impl ComputedStyle {
    /// Every property at its initial value.
    pub const INITIAL: ComputedStyle = ComputedStyle {
        inherited: Inherited::INITIAL,
        display: Display::Inline,
        position: Position::Static,
        inset: edges(LengthAuto::Auto),
        z_index: None,
        float: Float::None,
        clear: Clear::None,
        overflow_x: Overflow::Visible,
        overflow_y: Overflow::Visible,
        box_sizing: BoxSizing::ContentBox,
        width: LengthAuto::Auto,
        height: LengthAuto::Auto,
        min_width: LengthAuto::Auto,
        min_height: LengthAuto::Auto,
        max_width: MaxSize::None,
        max_height: MaxSize::None,
        margin: edges(LengthAuto::Length(LengthPercentage::ZERO)),
        margin_quirk: [false; 2],
        padding: edges(LengthPercentage::ZERO),
        border_width: edges(0.0),
        border_style: edges(LineStyle::None),
        border_color: edges(BLACK),
        border_current_color: edges(true),
        border_radius: [[LengthPercentage::ZERO; 2]; 4],
        vertical_align: VerticalAlign::Baseline,
        table_layout: TableLayout::Auto,
        background_color: TRANSPARENT,
        background_image: None,
        background_position: [LengthPercentage::ZERO; 2],
        background_size: BackgroundSize::Auto,
        background_repeat: [true, true],
        opacity: 1.0,
        text_decoration_line: TextDecorationLine {
            underline: false,
            overline: false,
            line_through: false,
        },
        object_fit: ObjectFit::Fill,
        text_overflow: TextOverflow::Clip,
    };

    /// A child's starting point: the parent's inherited properties, every
    /// other property initial.
    pub fn inheriting(parent: &ComputedStyle) -> ComputedStyle {
        ComputedStyle {
            inherited: parent.inherited,
            ..ComputedStyle::INITIAL
        }
    }

    /// The used `line-height` in px, given the font's `normal` line height.
    pub fn line_height_px(&self, normal: f32) -> f32 {
        let font_size = self.inherited.font_size;
        clamp_px(match self.inherited.line_height {
            LineHeight::Normal => normal,
            LineHeight::Number(factor) => factor * font_size,
            LineHeight::Px(px) => px,
        })
    }
}

const fn edges<T: Copy>(value: T) -> Edges<T> {
    Edges {
        top: value,
        right: value,
        bottom: value,
        left: value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentages_resolve_against_their_base_and_stay_finite() {
        let calc = LengthPercentage {
            px: -20.0,
            percent: 50.0,
        };
        assert_eq!(calc.resolve(600.0), 280.0);
        assert!(!calc.is_absolute());
        let huge = LengthPercentage {
            px: f32::MAX,
            percent: f32::MAX,
        };
        assert!(huge.resolve(f32::MAX).is_finite());
    }

    #[test]
    fn a_child_inherits_only_inherited_properties() {
        let mut parent = ComputedStyle::INITIAL;
        parent.inherited.font_size = 24.0;
        parent.display = Display::Block;
        parent.background_color = BLACK;
        let child = ComputedStyle::inheriting(&parent);
        assert_eq!(child.inherited.font_size, 24.0);
        assert_eq!(child.display, Display::Inline);
        assert_eq!(child.background_color, TRANSPARENT);
    }

    #[test]
    fn line_height_numbers_scale_with_the_font() {
        let mut style = ComputedStyle::INITIAL;
        assert_eq!(style.line_height_px(18.0), 18.0);
        style.inherited.line_height = LineHeight::Number(1.5);
        assert_eq!(style.line_height_px(18.0), 24.0);
    }
}
