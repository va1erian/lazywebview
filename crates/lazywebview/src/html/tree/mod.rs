//! The tree builder (HTML spec, "Tree construction"): the insertion modes,
//! the stack of open elements and the list of active formatting elements,
//! building a [`Document`] through its mutation API.
//!
//! Differences from the spec, each chosen to match Chrome on mail:
//! - scripting is on, so `<noscript>` holds raw text, as in the reference;
//! - `<template>` is an ordinary element whose children are dropped when it
//!   closes (Chrome keeps them in a fragment the dump never sees), with none
//!   of the template insertion modes;
//! - NUL is dropped from text outside foreign content, even where the spec
//!   would treat it as "anything else" in the modes before `<body>`;
//! - an element that would be the [`MAX_DOM_DEPTH`]th or deeper open element
//!   is inserted beside the deepest one and not opened. Blink opens it and
//!   attaches it to its grandparent, which keeps the stack growing; every
//!   scope scan of the stack is then as long as the page is deep, and a page
//!   of 100,000 `<div>`s costs quadratic time.

mod adoption;
mod body;
mod body_end;
mod foreign;
mod format;
mod head;
mod select;
mod stack;
mod table;

use super::quirks;
use super::token::{DoctypeToken, Token};
use super::tokenizer::{Mode as TokenizerMode, Tokenizer};
use crate::dom::{Attribute, Doctype, Document, LocalName, Namespace, NodeId};
use crate::limits::MAX_NODES;
use format::Entry;

/// An element on the stack of open elements, with what is looked at most
/// often cached so the stack scans do not go through the document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Open {
    id: NodeId,
    name: LocalName,
    namespace: Namespace,
    /// Where the element was on the stack when it was pushed: a hint that
    /// makes "is it still open" a single lookup in the common case.
    depth: usize,
}

impl Open {
    /// Whether this is the HTML element `name`.
    fn is(self, name: LocalName) -> bool {
        self.namespace == Namespace::Html && self.name == name
    }
}

/// A start tag with its names interned.
#[derive(Debug)]
struct Start {
    name: LocalName,
    attributes: Vec<Attribute>,
    self_closing: bool,
}

impl Start {
    fn attribute(&self, name: LocalName) -> Option<&str> {
        self.attributes
            .iter()
            .find(|attribute| attribute.name == name)
            .map(|attribute| attribute.value.as_str())
    }
}

/// What the insertion modes are given. A run of characters arrives already
/// cut into white space and the rest, NUL gone.
#[derive(Debug)]
enum Tok<'a> {
    Space(&'a str),
    Text(&'a str),
    Comment,
    Doctype(DoctypeToken),
    Start(Start),
    End(LocalName),
    Eof,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Insertion {
    Initial,
    BeforeHtml,
    BeforeHead,
    InHead,
    AfterHead,
    InBody,
    Text,
    InTable,
    InTableText,
    InCaption,
    InColumnGroup,
    InTableBody,
    InRow,
    InCell,
    InSelect,
    InSelectInTable,
    AfterBody,
    InFrameset,
    AfterFrameset,
    AfterAfterBody,
    AfterAfterFrameset,
}

struct Builder<'a> {
    doc: Document,
    tokenizer: Tokenizer<'a>,
    mode: Insertion,
    original_mode: Insertion,
    stack: Vec<Open>,
    formatting: Vec<Entry>,
    head: Option<NodeId>,
    form: Option<NodeId>,
    frameset_ok: bool,
    foster_parenting: bool,
    /// Characters collected by "in table text", flushed by the next token.
    pending_table_text: String,
    /// Bytes of attributes copied by reopening formatting elements so far;
    /// see `format::MAX_CLONED_ATTRIBUTE_BYTES`.
    cloned_attribute_bytes: usize,
    /// Set by `<pre>`, `<listing>` and `<textarea>`: a line feed right after
    /// the start tag is not content.
    skip_newline: bool,
    /// The text node a dropped comment now follows: text after it must start
    /// a new node, as it does in Chrome, where the comment separates them.
    text_before_comment: Option<NodeId>,
}

/// Parses `input` (newlines already normalised) into a document.
pub(super) fn build(input: &str) -> Document {
    let mut builder = Builder::new(input);
    builder.run();
    builder.doc
}

fn is_space(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{c}' | '\r' | ' ')
}

impl<'a> Builder<'a> {
    fn new(input: &'a str) -> Self {
        Builder {
            doc: Document::new(),
            tokenizer: Tokenizer::new(input),
            mode: Insertion::Initial,
            original_mode: Insertion::Initial,
            stack: Vec::new(),
            formatting: Vec::new(),
            head: None,
            form: None,
            frameset_ok: true,
            foster_parenting: false,
            pending_table_text: String::new(),
            cloned_attribute_bytes: 0,
            skip_newline: false,
            text_before_comment: None,
        }
    }

    fn run(&mut self) {
        while self.doc.len() < MAX_NODES {
            let token = self.tokenizer.next_token();
            let last = token == Token::Eof;
            self.dispatch(token);
            self.tokenizer.set_allow_cdata(
                self.stack
                    .last()
                    .is_some_and(|node| node.namespace != Namespace::Html),
            );
            if last {
                break;
            }
        }
    }

    fn dispatch(&mut self, token: Token) {
        let skip_newline = std::mem::take(&mut self.skip_newline);
        match token {
            Token::Characters(text) => {
                let text = if skip_newline {
                    text.strip_prefix('\n').unwrap_or(&text)
                } else {
                    &text
                };
                self.characters(text);
            }
            Token::StartTag(tag) => {
                let name = self.doc.names.intern(&tag.name);
                let attributes = tag
                    .attributes
                    .into_iter()
                    .map(|raw| Attribute {
                        name: self.doc.names.intern(&raw.name),
                        value: raw.value,
                    })
                    .collect();
                let start = Start {
                    name,
                    attributes,
                    self_closing: tag.self_closing,
                };
                self.route(Tok::Start(start));
            }
            Token::EndTag(tag) => {
                let name = self.doc.names.intern(&tag.name);
                self.route(Tok::End(name));
            }
            Token::Comment => self.route(Tok::Comment),
            Token::Doctype(doctype) => self.route(Tok::Doctype(doctype)),
            Token::Eof => self.route(Tok::Eof),
        }
    }

    /// Cuts a run of characters at every change between white space and
    /// other text, because the modes treat them differently, and drops NUL
    /// (replacing it in foreign content, where it is kept as U+FFFD).
    fn characters(&mut self, text: &str) {
        let cleaned;
        let text = if text.contains('\0') {
            let foreign = self.in_foreign_content(&Tok::Text(text));
            cleaned = text.replace('\0', if foreign { "\u{fffd}" } else { "" });
            cleaned.as_str()
        } else {
            text
        };
        let mut rest = text;
        while let Some(first) = rest.chars().next() {
            let space = is_space(first);
            let end = rest.find(|c| is_space(c) != space).unwrap_or(rest.len());
            let (segment, tail) = rest.split_at_checked(end).unwrap_or((rest, ""));
            rest = tail;
            self.route(if space {
                Tok::Space(segment)
            } else {
                Tok::Text(segment)
            });
        }
    }

    /// The tree construction dispatcher: foreign content rules or the
    /// current insertion mode.
    fn route(&mut self, token: Tok) {
        if self.in_foreign_content(&token) {
            self.foreign(token);
        } else {
            self.process(self.mode, token);
        }
    }

    /// Runs `token` through the rules of `mode`, which may differ from the
    /// current one ("process using the rules for").
    fn process(&mut self, mode: Insertion, token: Tok) {
        match mode {
            Insertion::Initial => self.initial(token),
            Insertion::BeforeHtml => self.before_html(token),
            Insertion::BeforeHead => self.before_head(token),
            Insertion::InHead => self.in_head(token),
            Insertion::AfterHead => self.after_head(token),
            Insertion::InBody => self.in_body(token),
            Insertion::Text => self.text(token),
            Insertion::InTable => self.in_table(token),
            Insertion::InTableText => self.in_table_text(token),
            Insertion::InCaption => self.in_caption(token),
            Insertion::InColumnGroup => self.in_column_group(token),
            Insertion::InTableBody => self.in_table_body(token),
            Insertion::InRow => self.in_row(token),
            Insertion::InCell => self.in_cell(token),
            Insertion::InSelect => self.in_select(token),
            Insertion::InSelectInTable => self.in_select_in_table(token),
            Insertion::AfterBody => self.after_body(token),
            Insertion::InFrameset => self.in_frameset(token),
            Insertion::AfterFrameset => self.after_frameset(token),
            Insertion::AfterAfterBody => self.after_after_body(token),
            Insertion::AfterAfterFrameset => self.after_after_frameset(token),
        }
    }

    fn set_doctype(&mut self, token: DoctypeToken) {
        self.doc.quirks_mode = quirks::mode(&token);
        self.doc.doctype = Some(Doctype {
            name: token.name.unwrap_or_default(),
            public_id: token.public_id.unwrap_or_default(),
            system_id: token.system_id.unwrap_or_default(),
        });
    }

    /// The generic raw text and RCDATA element parsing algorithms.
    fn parse_text_element(&mut self, start: Start, mode: TokenizerMode) {
        if self.open_text_element(start) {
            self.tokenizer.set_mode(mode);
            self.original_mode = self.mode;
            self.mode = Insertion::Text;
        }
    }
}
