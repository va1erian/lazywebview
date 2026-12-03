//! What the tokenizer hands the tree builder (HTML spec, "Tokenization").
//!
//! Comments are tokens without data because nothing after parsing reads
//! them; the tree builder only needs to know one happened (it separates two
//! text nodes). Runs of characters arrive as one token, the tree builder
//! splits them where the insertion modes treat white space differently.

/// One attribute as written, name already lower-cased.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawAttribute {
    pub name: String,
    pub value: String,
}

/// A start or end tag. End tags never carry attributes the tree builder
/// reads, but the tokenizer still has to scan them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Tag {
    pub name: String,
    pub attributes: Vec<RawAttribute>,
    pub self_closing: bool,
}

/// A `<!DOCTYPE>`: a missing part is `None`, which differs from the empty
/// string only for the name (a missing name forces quirks mode).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DoctypeToken {
    pub name: Option<String>,
    pub public_id: Option<String>,
    pub system_id: Option<String>,
    pub force_quirks: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    Doctype(DoctypeToken),
    StartTag(Tag),
    EndTag(Tag),
    Comment,
    Characters(String),
    Eof,
}
