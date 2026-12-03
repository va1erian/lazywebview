//! HTML parsing: tokenizer and tree builder (PLAN.md, track A).
//!
//! The contract is [`parse`]: any `&str` in, a [`Document`] out, never a
//! panic. The tree builder owns everything that makes the tree match
//! Chrome's: implied `html`/`head`/`body`/`tbody`, foster parenting, the
//! adoption agency algorithm, [`MAX_DOM_DEPTH`](crate::limits::MAX_DOM_DEPTH)
//! and [`MAX_NODES`](crate::limits::MAX_NODES), the quirks mode and the
//! doctype. It builds the tree only through the mutation API of
//! [`crate::dom`].

mod quirks;
mod token;
mod tokenizer;
mod tree;

#[cfg(test)]
mod tests;

use std::borrow::Cow;

use crate::dom::Document;

/// Parses `html` (already decoded to UTF-8) into a document.
pub fn parse(html: &str) -> Document {
    let html = html.strip_prefix('\u{feff}').unwrap_or(html);
    tree::build(&normalize_newlines(html))
}

/// The spec's input stream preprocessing: CR LF and a lone CR become LF.
fn normalize_newlines(html: &str) -> Cow<'_, str> {
    if !html.contains('\r') {
        return Cow::Borrowed(html);
    }
    let mut normalized = String::with_capacity(html.len());
    let mut chars = html.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' {
            chars.next_if_eq(&'\n');
            normalized.push('\n');
        } else {
            normalized.push(c);
        }
    }
    Cow::Owned(normalized)
}
