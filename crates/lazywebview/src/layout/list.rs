//! List markers (track C4): CSS 2.1 §12.5, CSS Lists 3.
//!
//! Owns: the marker string for a `list-style-type` and ordinal (counting
//! `<ol start>`, `reversed` and `<li value>`), which the box tree builder
//! (C1) stores in a [`BoxKind::Marker`](super::tree::BoxKind) box; and
//! placing an outside marker beside its list item's first line, which block
//! layout calls when it lays out a `list-item`.
//!
//! Until C4 lands, no marker has text.

use crate::style::ListStyleType;

/// Appends the marker text for item number `ordinal` of a list styled
/// `kind` to `out` (`"3. "`, `"\u{2022} "`); nothing for `none`.
pub fn marker_text(kind: ListStyleType, ordinal: i64, out: &mut String) {
    let _ = (kind, ordinal, out);
}
