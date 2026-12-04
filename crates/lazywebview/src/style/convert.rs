//! Parsed keywords to computed keyword enums. Each function answers `None`
//! for a keyword its property cannot hold, which the parser never lets
//! through; the caller then keeps the inherited or initial value.

use crate::css::value::Keyword as K;

use super::keywords::*;

/// `display`. The layout models the engine does not have map to the box
/// they look like from outside: `flex` and `grid` to `block`, their inline
/// forms to `inline-block`, `contents` to `inline`.
pub fn display(keyword: K) -> Option<Display> {
    Some(match keyword {
        K::None => Display::None,
        K::Block | K::Flex | K::Grid | K::WebkitBox => Display::Block,
        K::Inline | K::Contents => Display::Inline,
        K::InlineBlock | K::InlineFlex | K::InlineGrid | K::WebkitInlineBox => Display::InlineBlock,
        K::ListItem => Display::ListItem,
        K::FlowRoot => Display::FlowRoot,
        K::Table => Display::Table,
        K::InlineTable => Display::InlineTable,
        K::TableRowGroup => Display::TableRowGroup,
        K::TableHeaderGroup => Display::TableHeaderGroup,
        K::TableFooterGroup => Display::TableFooterGroup,
        K::TableRow => Display::TableRow,
        K::TableColumnGroup => Display::TableColumnGroup,
        K::TableColumn => Display::TableColumn,
        K::TableCell => Display::TableCell,
        K::TableCaption => Display::TableCaption,
        _ => return None,
    })
}

/// The block-level form of a display (CSS Display §2.7), for floats,
/// absolutely positioned boxes and the root.
pub fn blockify(display: Display) -> Display {
    match display {
        Display::Inline
        | Display::InlineBlock
        | Display::TableRowGroup
        | Display::TableHeaderGroup
        | Display::TableFooterGroup
        | Display::TableRow
        | Display::TableColumnGroup
        | Display::TableColumn
        | Display::TableCell
        | Display::TableCaption => Display::Block,
        Display::InlineTable => Display::Table,
        other => other,
    }
}

pub fn position(keyword: K) -> Option<Position> {
    Some(match keyword {
        K::Static => Position::Static,
        K::Relative => Position::Relative,
        K::Absolute => Position::Absolute,
        K::Fixed => Position::Fixed,
        K::Sticky => Position::Sticky,
        _ => return None,
    })
}

pub fn float(keyword: K) -> Option<Float> {
    Some(match keyword {
        K::None => Float::None,
        K::Left => Float::Left,
        K::Right => Float::Right,
        _ => return None,
    })
}

pub fn clear(keyword: K) -> Option<Clear> {
    Some(match keyword {
        K::None => Clear::None,
        K::Left => Clear::Left,
        K::Right => Clear::Right,
        K::Both => Clear::Both,
        _ => return None,
    })
}

pub fn visibility(keyword: K) -> Option<Visibility> {
    Some(match keyword {
        K::Visible => Visibility::Visible,
        K::Hidden => Visibility::Hidden,
        K::Collapse => Visibility::Collapse,
        _ => return None,
    })
}

pub fn overflow(keyword: K) -> Option<Overflow> {
    Some(match keyword {
        K::Visible => Overflow::Visible,
        K::Hidden => Overflow::Hidden,
        K::Clip => Overflow::Clip,
        K::Scroll => Overflow::Scroll,
        K::Auto => Overflow::Auto,
        _ => return None,
    })
}

pub fn box_sizing(keyword: K) -> Option<BoxSizing> {
    Some(match keyword {
        K::ContentBox => BoxSizing::ContentBox,
        K::BorderBox => BoxSizing::BorderBox,
        _ => return None,
    })
}

pub fn line_style(keyword: K) -> Option<LineStyle> {
    Some(match keyword {
        K::None => LineStyle::None,
        K::Hidden => LineStyle::Hidden,
        K::Solid => LineStyle::Solid,
        K::Dashed => LineStyle::Dashed,
        K::Dotted => LineStyle::Dotted,
        K::Double => LineStyle::Double,
        K::Groove => LineStyle::Groove,
        K::Ridge => LineStyle::Ridge,
        K::Inset => LineStyle::Inset,
        K::Outset => LineStyle::Outset,
        _ => return None,
    })
}

pub fn border_collapse(keyword: K) -> Option<BorderCollapse> {
    Some(match keyword {
        K::Separate => BorderCollapse::Separate,
        K::Collapse => BorderCollapse::Collapse,
        _ => return None,
    })
}

pub fn caption_side(keyword: K) -> Option<CaptionSide> {
    Some(match keyword {
        K::Top => CaptionSide::Top,
        K::Bottom => CaptionSide::Bottom,
        _ => return None,
    })
}

pub fn empty_cells(keyword: K) -> Option<EmptyCells> {
    Some(match keyword {
        K::Show => EmptyCells::Show,
        K::Hide => EmptyCells::Hide,
        _ => return None,
    })
}

pub fn text_overflow(keyword: K) -> Option<TextOverflow> {
    Some(match keyword {
        K::Clip => TextOverflow::Clip,
        K::Ellipsis => TextOverflow::Ellipsis,
        _ => return None,
    })
}

pub fn table_layout(keyword: K) -> Option<TableLayout> {
    Some(match keyword {
        K::Auto => TableLayout::Auto,
        K::Fixed => TableLayout::Fixed,
        _ => return None,
    })
}

pub fn font_style(keyword: K) -> Option<FontStyle> {
    Some(match keyword {
        K::Normal => FontStyle::Normal,
        K::Italic => FontStyle::Italic,
        K::Oblique => FontStyle::Oblique,
        _ => return None,
    })
}

pub fn direction(keyword: K) -> Option<Direction> {
    Some(match keyword {
        K::Ltr => Direction::Ltr,
        K::Rtl => Direction::Rtl,
        _ => return None,
    })
}

/// `text-align`, except `match-parent` and `-internal-center`, which
/// depend on the parent.
pub fn text_align(keyword: K) -> Option<TextAlign> {
    Some(match keyword {
        K::Start => TextAlign::Start,
        K::End => TextAlign::End,
        K::Left => TextAlign::Left,
        K::Right => TextAlign::Right,
        K::Center => TextAlign::Center,
        K::Justify => TextAlign::Justify,
        K::WebkitLeft => TextAlign::WebkitLeft,
        K::WebkitRight => TextAlign::WebkitRight,
        K::WebkitCenter => TextAlign::WebkitCenter,
        _ => return None,
    })
}

pub fn text_transform(keyword: K) -> Option<TextTransform> {
    Some(match keyword {
        K::None => TextTransform::None,
        K::Capitalize => TextTransform::Capitalize,
        K::Uppercase => TextTransform::Uppercase,
        K::Lowercase => TextTransform::Lowercase,
        _ => return None,
    })
}

pub fn white_space(keyword: K) -> Option<WhiteSpace> {
    Some(match keyword {
        K::Normal => WhiteSpace::Normal,
        K::Nowrap => WhiteSpace::Nowrap,
        K::Pre => WhiteSpace::Pre,
        K::PreWrap => WhiteSpace::PreWrap,
        K::PreLine => WhiteSpace::PreLine,
        K::BreakSpaces => WhiteSpace::BreakSpaces,
        _ => return None,
    })
}

pub fn word_break(keyword: K) -> Option<WordBreak> {
    Some(match keyword {
        K::Normal => WordBreak::Normal,
        K::BreakAll => WordBreak::BreakAll,
        K::KeepAll => WordBreak::KeepAll,
        K::BreakWord => WordBreak::BreakWord,
        _ => return None,
    })
}

pub fn overflow_wrap(keyword: K) -> Option<OverflowWrap> {
    Some(match keyword {
        K::Normal => OverflowWrap::Normal,
        K::BreakWord => OverflowWrap::BreakWord,
        K::Anywhere => OverflowWrap::Anywhere,
        _ => return None,
    })
}

pub fn list_style_type(keyword: K) -> Option<ListStyleType> {
    Some(match keyword {
        K::Disc => ListStyleType::Disc,
        K::Circle => ListStyleType::Circle,
        K::Square => ListStyleType::Square,
        K::Decimal => ListStyleType::Decimal,
        K::DecimalLeadingZero => ListStyleType::DecimalLeadingZero,
        K::LowerGreek => ListStyleType::LowerGreek,
        K::LowerAlpha => ListStyleType::LowerAlpha,
        K::UpperAlpha => ListStyleType::UpperAlpha,
        K::LowerRoman => ListStyleType::LowerRoman,
        K::UpperRoman => ListStyleType::UpperRoman,
        K::None => ListStyleType::None,
        _ => return None,
    })
}

pub fn list_style_position(keyword: K) -> Option<ListStylePosition> {
    Some(match keyword {
        K::Outside => ListStylePosition::Outside,
        K::Inside => ListStylePosition::Inside,
        _ => return None,
    })
}

pub fn object_fit(keyword: K) -> Option<ObjectFit> {
    Some(match keyword {
        K::Fill => ObjectFit::Fill,
        K::Contain => ObjectFit::Contain,
        K::Cover => ObjectFit::Cover,
        K::None => ObjectFit::None,
        K::ScaleDown => ObjectFit::ScaleDown,
        _ => return None,
    })
}

/// `vertical-align` keywords.
pub fn vertical_align(keyword: K) -> Option<super::computed::VerticalAlign> {
    use super::computed::VerticalAlign as V;
    Some(match keyword {
        K::Baseline => V::Baseline,
        K::Sub => V::Sub,
        K::Super => V::Super,
        K::TextTop => V::TextTop,
        K::TextBottom => V::TextBottom,
        K::Middle => V::Middle,
        K::WebkitBaselineMiddle => V::WebkitBaselineMiddle,
        K::Top => V::Top,
        K::Bottom => V::Bottom,
        _ => return None,
    })
}
