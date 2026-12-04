//! `inherit` and `initial`: copying one property's computed value from the
//! parent's style or from the initial style.

use crate::css::PropertyId;

use super::ComputedStyle;

use PropertyId as P;

/// Copies `property`'s computed value from `from` into `to`.
pub fn copy(property: PropertyId, from: &ComputedStyle, to: &mut ComputedStyle) {
    let (source, target) = (&from.inherited, &mut to.inherited);
    match property {
        P::Display => to.display = from.display,
        P::Position => to.position = from.position,
        P::Float => to.float = from.float,
        P::Clear => to.clear = from.clear,
        P::Visibility => target.visibility = source.visibility,
        P::OverflowX => to.overflow_x = from.overflow_x,
        P::OverflowY => to.overflow_y = from.overflow_y,
        P::BoxSizing => to.box_sizing = from.box_sizing,
        P::Width => to.width = from.width,
        P::Height => to.height = from.height,
        P::MinWidth => to.min_width = from.min_width,
        P::MinHeight => to.min_height = from.min_height,
        P::MaxWidth => to.max_width = from.max_width,
        P::MaxHeight => to.max_height = from.max_height,
        P::MarginTop => to.margin.top = from.margin.top,
        P::MarginRight => to.margin.right = from.margin.right,
        P::MarginBottom => to.margin.bottom = from.margin.bottom,
        P::MarginLeft => to.margin.left = from.margin.left,
        P::PaddingTop => to.padding.top = from.padding.top,
        P::PaddingRight => to.padding.right = from.padding.right,
        P::PaddingBottom => to.padding.bottom = from.padding.bottom,
        P::PaddingLeft => to.padding.left = from.padding.left,
        P::BorderTopWidth => to.border_width.top = from.border_width.top,
        P::BorderRightWidth => to.border_width.right = from.border_width.right,
        P::BorderBottomWidth => to.border_width.bottom = from.border_width.bottom,
        P::BorderLeftWidth => to.border_width.left = from.border_width.left,
        P::BorderTopStyle => to.border_style.top = from.border_style.top,
        P::BorderRightStyle => to.border_style.right = from.border_style.right,
        P::BorderBottomStyle => to.border_style.bottom = from.border_style.bottom,
        P::BorderLeftStyle => to.border_style.left = from.border_style.left,
        P::BorderTopColor => to.border_color.top = from.border_color.top,
        P::BorderRightColor => to.border_color.right = from.border_color.right,
        P::BorderBottomColor => to.border_color.bottom = from.border_color.bottom,
        P::BorderLeftColor => to.border_color.left = from.border_color.left,
        P::BorderTopLeftRadius => to.border_radius[0] = from.border_radius[0],
        P::BorderTopRightRadius => to.border_radius[1] = from.border_radius[1],
        P::BorderBottomRightRadius => to.border_radius[2] = from.border_radius[2],
        P::BorderBottomLeftRadius => to.border_radius[3] = from.border_radius[3],
        P::BorderCollapse => target.border_collapse = source.border_collapse,
        P::BorderSpacing => target.border_spacing = source.border_spacing,
        P::CaptionSide => target.caption_side = source.caption_side,
        P::TableLayout => to.table_layout = from.table_layout,
        P::VerticalAlign => to.vertical_align = from.vertical_align,
        P::Color => target.color = source.color,
        P::BackgroundColor => to.background_color = from.background_color,
        P::BackgroundImage => to.background_image = from.background_image,
        P::BackgroundPositionX => to.background_position[0] = from.background_position[0],
        P::BackgroundPositionY => to.background_position[1] = from.background_position[1],
        P::BackgroundSize => to.background_size = from.background_size,
        P::BackgroundRepeat => to.background_repeat = from.background_repeat,
        P::Opacity => to.opacity = from.opacity,
        P::FontFamily => target.font_family = source.font_family,
        P::FontSize => {
            target.font_size = source.font_size;
            target.font_size_origin = source.font_size_origin;
        }
        P::FontWeight => target.font_weight = source.font_weight,
        P::FontStyle => target.font_style = source.font_style,
        P::LineHeight => target.line_height = source.line_height,
        P::Direction => target.direction = source.direction,
        P::TextAlign => target.text_align = source.text_align,
        P::TextIndent => target.text_indent = source.text_indent,
        P::TextDecorationLine => to.text_decoration_line = from.text_decoration_line,
        P::TextTransform => target.text_transform = source.text_transform,
        P::LetterSpacing => target.letter_spacing = source.letter_spacing,
        P::WordSpacing => target.word_spacing = source.word_spacing,
        P::WhiteSpace => target.white_space = source.white_space,
        P::WordBreak => target.word_break = source.word_break,
        P::OverflowWrap => target.overflow_wrap = source.overflow_wrap,
        P::ListStyleType => target.list_style_type = source.list_style_type,
        P::ListStylePosition => target.list_style_position = source.list_style_position,
        P::ObjectFit => to.object_fit = from.object_fit,
        P::Top => to.inset.top = from.inset.top,
        P::Right => to.inset.right = from.inset.right,
        P::Bottom => to.inset.bottom = from.inset.bottom,
        P::Left => to.inset.left = from.inset.left,
        P::ZIndex => to.z_index = from.z_index,
        P::TextOverflow => to.text_overflow = from.text_overflow,
        P::EmptyCells => target.empty_cells = source.empty_cells,
    }
}
