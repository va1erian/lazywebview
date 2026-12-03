//! The `display` part of the UA style sheet, as a tag table: enough for the
//! placeholder cascade to give the box tree something to build. Track B
//! replaces it with the real UA sheets (HTML spec §15, Chrome's quirks
//! sheet).

use super::Display;
use crate::dom::{Element, Namespace, known};

/// The UA `display` of `element`.
pub fn display(element: &Element) -> Display {
    if element.namespace != Namespace::Html {
        return Display::Inline;
    }
    match element.name {
        known::HEAD
        | known::STYLE
        | known::SCRIPT
        | known::TITLE
        | known::META
        | known::LINK
        | known::BASE
        | known::TEMPLATE => Display::None,
        known::HTML
        | known::BODY
        | known::DIV
        | known::P
        | known::CENTER
        | known::BLOCKQUOTE
        | known::H1
        | known::H2
        | known::H3
        | known::H4
        | known::H5
        | known::H6
        | known::UL
        | known::OL
        | known::DL
        | known::DD
        | known::DT
        | known::HR
        | known::PRE
        | known::ADDRESS
        | known::ARTICLE
        | known::ASIDE
        | known::FOOTER
        | known::HEADER
        | known::MAIN
        | known::NAV
        | known::SECTION
        | known::FIGURE
        | known::FORM => Display::Block,
        known::LI => Display::ListItem,
        known::TABLE => Display::Table,
        known::CAPTION => Display::TableCaption,
        known::COLGROUP => Display::TableColumnGroup,
        known::COL => Display::TableColumn,
        known::THEAD => Display::TableHeaderGroup,
        known::TBODY => Display::TableRowGroup,
        known::TFOOT => Display::TableFooterGroup,
        known::TR => Display::TableRow,
        known::TD | known::TH => Display::TableCell,
        _ => Display::Inline,
    }
}
