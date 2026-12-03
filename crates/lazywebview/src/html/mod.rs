//! HTML parsing: tokenizer and tree builder (PLAN.md, track A).
//!
//! The contract is [`parse`]: any `&str` in, a [`Document`] out, never a
//! panic. The tree builder owns everything that makes the tree match
//! Chrome's: implied `html`/`head`/`body`/`tbody`, foster parenting, the
//! adoption agency algorithm, [`MAX_DOM_DEPTH`](crate::limits::MAX_DOM_DEPTH)
//! and [`MAX_NODES`](crate::limits::MAX_NODES), the quirks mode and the
//! doctype. It builds the tree only through the mutation API of
//! [`crate::dom`].
//!
//! Until track A lands, this is a placeholder that ignores its input and
//! returns the skeleton every parsed document has, so the rest of the
//! pipeline and the `dom` layer of the scoreboard are live.

use crate::dom::{Document, Namespace, known};

/// Parses `html` (already decoded to UTF-8) into a document.
pub fn parse(html: &str) -> Document {
    let _ = html;
    let mut document = Document::new();
    skeleton(&mut document);
    document
}

/// `html > head, body` under the document's root.
fn skeleton(document: &mut Document) -> Option<()> {
    let html = document.create_element(known::HTML, Namespace::Html, Vec::new())?;
    let head = document.create_element(known::HEAD, Namespace::Html, Vec::new())?;
    let body = document.create_element(known::BODY, Namespace::Html, Vec::new())?;
    let root = document.root();
    document.append(root, html);
    document.append(html, head);
    document.append(html, body);
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_document_has_html_head_and_body() {
        let document = parse("<p>x");
        let html = document.document_element();
        assert!(html.is_some());
        assert!(document.html_child(known::HEAD).is_some());
        assert!(document.html_child(known::BODY).is_some());
    }
}
