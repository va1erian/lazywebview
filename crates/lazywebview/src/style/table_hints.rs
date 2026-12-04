//! `<table>`'s presentational attributes, and what they hand down to its
//! cells (Blink's `HTMLTableElement` and its shared cell style).

use crate::css::PropertyId;
use crate::css::value::{Keyword, Value};
use crate::dom::{Document, Element, NodeId, known};

use super::hints::{Emitter, HintNames};
use super::legacy;

use Keyword as K;
use PropertyId as P;

const WIDTHS: [PropertyId; 4] = [
    P::BorderTopWidth,
    P::BorderRightWidth,
    P::BorderBottomWidth,
    P::BorderLeftWidth,
];
const STYLES: [PropertyId; 4] = [
    P::BorderTopStyle,
    P::BorderRightStyle,
    P::BorderBottomStyle,
    P::BorderLeftStyle,
];
const COLORS: [PropertyId; 4] = [
    P::BorderTopColor,
    P::BorderRightColor,
    P::BorderBottomColor,
    P::BorderLeftColor,
];

/// The table attributes the table itself and its cells read.
struct TableAttributes {
    /// `border`, in px; `None` when absent.
    border: Option<u32>,
    /// A non-empty `bordercolor`.
    border_color: bool,
    /// `cellpadding`, in px.
    padding: u32,
}

fn attributes(table: &Element, names: &HintNames) -> TableAttributes {
    let border = table.attribute(known::BORDER).map(|value| {
        // Unlike `<img border>`, an empty or unparsable value means 1.
        legacy::non_negative_integer(value).unwrap_or(1)
    });
    let border_color = names
        .bordercolor
        .and_then(|name| table.attribute(name))
        .is_some_and(|value| !value.is_empty());
    let padding = match table.attribute(known::CELLPADDING) {
        Some(value) if !value.is_empty() => {
            let parsed = legacy::strict_integer(value).unwrap_or(0).max(0);
            u32::try_from(parsed).unwrap_or(u32::MAX)
        }
        _ => 1,
    };
    TableAttributes {
        border,
        border_color,
        padding,
    }
}

/// The table's own hints beyond the generic ones.
pub fn table<'d>(emit: &mut Emitter<'_, 'd>, names: &HintNames, table: &'d Element) {
    for attribute in &table.attributes {
        let value = attribute.value.as_str();
        match attribute.name {
            known::WIDTH => emit.length(&[P::Width], value, true, false),
            known::HEIGHT => emit.length(&[P::Height], value, true, false),
            known::CELLSPACING => emit.length(&[P::BorderSpacing], value, false, true),
            known::ALIGN if value.eq_ignore_ascii_case("center") => {
                emit.set(P::MarginLeft, Value::Keyword(K::Auto));
                emit.set(P::MarginRight, Value::Keyword(K::Auto));
            }
            known::ALIGN if !value.is_empty() => emit.css("float", value),
            known::VALIGN if !value.is_empty() => emit.css("vertical-align", value),
            name if Some(name) == names.bordercolor && !value.is_empty() => {
                emit.color(&COLORS, value);
            }
            _ => {}
        }
    }
    let attributes = attributes(table, names);
    if let Some(border) = attributes.border {
        for property in WIDTHS {
            emit.px(property, border as f32);
        }
    }
    // `bordercolor` alone gives a solid border of the initial width.
    if attributes.border.is_some_and(|b| b > 0) || attributes.border_color {
        let style = if attributes.border_color {
            K::Solid
        } else {
            K::Outset
        };
        for property in STYLES {
            emit.set(property, Value::Keyword(style));
        }
    }
}

/// `<caption align=bottom>` is `caption-side: bottom`; `left` and `right`
/// are not caption sides and do nothing.
pub fn caption<'d>(emit: &mut Emitter<'_, 'd>, caption: &'d Element) {
    if let Some(value) = caption.attribute(known::ALIGN) {
        emit.css("caption-side", value);
    }
}

/// What a `<td>` or `<th>` takes from its table: 1px borders when the
/// table has a border, and `cellpadding`.
pub fn cell(emit: &mut Emitter<'_, '_>, document: &Document, names: &HintNames, node: NodeId) {
    let Some(table) = parent_table(document, node) else {
        return;
    };
    let attributes = attributes(table, names);
    if attributes.border.is_some_and(|b| b > 0) {
        let style = if attributes.border_color {
            K::Solid
        } else {
            K::Inset
        };
        for property in WIDTHS {
            emit.px(property, 1.0);
        }
        for property in STYLES {
            emit.set(property, Value::Keyword(style));
        }
        for property in COLORS {
            emit.set(property, Value::Keyword(K::Inherit));
        }
    }
    if attributes.padding > 0 {
        let padding = attributes.padding as f32;
        for property in [
            P::PaddingTop,
            P::PaddingRight,
            P::PaddingBottom,
            P::PaddingLeft,
        ] {
            emit.px(property, padding);
        }
    }
}

/// The table a cell belongs to by structure: `table > tr > td`, or with a
/// row group between.
fn parent_table(document: &Document, cell: NodeId) -> Option<&Element> {
    let row = document.parent(cell)?;
    if !document.element(row)?.is_html(known::TR) {
        return None;
    }
    let mut table = document.parent(row)?;
    let group = document.element(table)?;
    if [known::THEAD, known::TBODY, known::TFOOT]
        .into_iter()
        .any(|name| group.is_html(name))
    {
        table = document.parent(table)?;
    }
    document.element(table).filter(|e| e.is_html(known::TABLE))
}
