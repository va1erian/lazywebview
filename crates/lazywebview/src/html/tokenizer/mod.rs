//! The HTML tokenizer (HTML spec, "Tokenization"), one function per group of
//! states. The tree builder pulls tokens with [`Tokenizer::next_token`] and
//! switches the state for `<style>`, `<title>` and the like.
//!
//! Differences from the spec, all invisible in the tree:
//! - script data has no escape states (`<!--` and `<script>` inside a script
//!   do not change where it ends): scripts are never run, and mail does not
//!   hide a `</script>` inside one;
//! - the comment "less-than sign" states only report nested comments, so
//!   they are left out;
//! - a character reference is decoded where it is met rather than in states
//!   of its own.
//!
//! The input is UTF-8 with CR and CRLF already turned into LF by the caller.

mod attribute;
mod charref;
mod data;
mod doctype;
mod entities;
mod markup;

use std::collections::VecDeque;

use super::token::{DoctypeToken, RawAttribute, Tag, Token};

/// Most attributes kept from one tag; the rest are dropped. Chrome has no
/// limit, but duplicate detection is linear per attribute, so this keeps a
/// tag with a hundred thousand attributes from costing quadratic time. The
/// corpus's busiest tag has under 30.
const MAX_ATTRIBUTES: usize = 1024;

/// A tokenizer state the tree builder may select.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Data,
    Rcdata,
    Rawtext,
    Plaintext,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Data,
    Rcdata,
    Rawtext,
    Plaintext,
    TagOpen,
    EndTagOpen,
    TagName,
    RcdataLessThan,
    RcdataEndTagOpen,
    RcdataEndTagName,
    RawtextLessThan,
    RawtextEndTagOpen,
    RawtextEndTagName,
    BeforeAttributeName,
    AttributeName,
    AfterAttributeName,
    BeforeAttributeValue,
    AttributeValueDoubleQuoted,
    AttributeValueSingleQuoted,
    AttributeValueUnquoted,
    AfterAttributeValueQuoted,
    SelfClosingStartTag,
    BogusComment,
    MarkupDeclarationOpen,
    CommentStart,
    CommentStartDash,
    Comment,
    CommentEndDash,
    CommentEnd,
    CommentEndBang,
    Doctype,
    BeforeDoctypeName,
    DoctypeName,
    AfterDoctypeName,
    AfterDoctypePublicKeyword,
    BeforeDoctypePublicIdentifier,
    DoctypePublicIdentifierDoubleQuoted,
    DoctypePublicIdentifierSingleQuoted,
    AfterDoctypePublicIdentifier,
    BetweenDoctypePublicAndSystemIdentifiers,
    AfterDoctypeSystemKeyword,
    BeforeDoctypeSystemIdentifier,
    DoctypeSystemIdentifierDoubleQuoted,
    DoctypeSystemIdentifierSingleQuoted,
    AfterDoctypeSystemIdentifier,
    BogusDoctype,
    CdataSection,
    CdataSectionBracket,
    CdataSectionEnd,
}

/// The tag being built, and the attribute within it.
#[derive(Default)]
struct TagBuilder {
    name: String,
    attributes: Vec<RawAttribute>,
    is_end: bool,
    self_closing: bool,
    attribute_open: bool,
    attribute_name: String,
    attribute_value: String,
}

pub struct Tokenizer<'a> {
    input: &'a str,
    /// Always on a character boundary.
    pos: usize,
    state: State,
    /// The character run being collected; flushed before any other token.
    text: String,
    ready: VecDeque<Token>,
    finished: bool,
    tag: TagBuilder,
    /// What an RCDATA or RAWTEXT end tag must name to end the element.
    last_start_tag: String,
    /// The name characters of a candidate end tag, as written, so they can
    /// be given back as text when it turns out not to end the element.
    temporary: String,
    doctype: DoctypeToken,
    allow_cdata: bool,
}

impl<'a> Tokenizer<'a> {
    pub fn new(input: &'a str) -> Self {
        Tokenizer {
            input,
            pos: 0,
            state: State::Data,
            text: String::new(),
            ready: VecDeque::new(),
            finished: false,
            tag: TagBuilder::default(),
            last_start_tag: String::new(),
            temporary: String::new(),
            doctype: DoctypeToken::default(),
            allow_cdata: false,
        }
    }

    /// The next token; [`Token::Eof`] forever once the input is used up.
    pub fn next_token(&mut self) -> Token {
        while self.ready.is_empty() && !self.finished {
            self.step();
        }
        self.ready.pop_front().unwrap_or(Token::Eof)
    }

    /// Switches state, as the tree builder does after `<title>` or `<style>`.
    pub fn set_mode(&mut self, mode: Mode) {
        self.state = match mode {
            Mode::Data => State::Data,
            Mode::Rcdata => State::Rcdata,
            Mode::Rawtext => State::Rawtext,
            Mode::Plaintext => State::Plaintext,
        };
    }

    /// Whether `<![CDATA[` starts a CDATA section: only inside SVG and
    /// MathML, which the tree builder knows.
    pub fn set_allow_cdata(&mut self, allow: bool) {
        self.allow_cdata = allow;
    }

    fn step(&mut self) {
        match self.state {
            State::Data | State::Rcdata | State::Rawtext | State::Plaintext => self.text_state(),
            State::TagOpen => self.tag_open(),
            State::EndTagOpen => self.end_tag_open(),
            State::TagName => self.tag_name(),
            State::RcdataLessThan | State::RawtextLessThan => self.raw_less_than(),
            State::RcdataEndTagOpen | State::RawtextEndTagOpen => self.raw_end_tag_open(),
            State::RcdataEndTagName | State::RawtextEndTagName => self.raw_end_tag_name(),
            State::BeforeAttributeName => self.before_attribute_name(),
            State::AttributeName => self.attribute_name(),
            State::AfterAttributeName => self.after_attribute_name(),
            State::BeforeAttributeValue => self.before_attribute_value(),
            State::AttributeValueDoubleQuoted => self.quoted_attribute_value(b'"'),
            State::AttributeValueSingleQuoted => self.quoted_attribute_value(b'\''),
            State::AttributeValueUnquoted => self.unquoted_attribute_value(),
            State::AfterAttributeValueQuoted => self.after_attribute_value_quoted(),
            State::SelfClosingStartTag => self.self_closing_start_tag(),
            State::BogusComment => self.bogus_comment(),
            State::MarkupDeclarationOpen => self.markup_declaration_open(),
            State::CommentStart
            | State::CommentStartDash
            | State::Comment
            | State::CommentEndDash
            | State::CommentEnd
            | State::CommentEndBang => self.comment(),
            State::CdataSection | State::CdataSectionBracket | State::CdataSectionEnd => {
                self.cdata_section();
            }
            State::Doctype
            | State::BeforeDoctypeName
            | State::DoctypeName
            | State::AfterDoctypeName
            | State::AfterDoctypePublicKeyword
            | State::BeforeDoctypePublicIdentifier
            | State::DoctypePublicIdentifierDoubleQuoted
            | State::DoctypePublicIdentifierSingleQuoted
            | State::AfterDoctypePublicIdentifier
            | State::BetweenDoctypePublicAndSystemIdentifiers
            | State::AfterDoctypeSystemKeyword
            | State::BeforeDoctypeSystemIdentifier
            | State::DoctypeSystemIdentifierDoubleQuoted
            | State::DoctypeSystemIdentifierSingleQuoted
            | State::AfterDoctypeSystemIdentifier
            | State::BogusDoctype => self.doctype_state(),
        }
    }

    // --- Input ---

    fn rest(&self) -> &'a str {
        self.input.get(self.pos..).unwrap_or("")
    }

    fn consume(&mut self) -> Option<char> {
        let c = self.rest().chars().next()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    /// Puts back the character `consume` just returned; `None` (the end of
    /// the input) has nothing to put back.
    fn reconsume(&mut self, c: Option<char>) {
        if let Some(c) = c {
            self.pos = self.pos.saturating_sub(c.len_utf8());
        }
    }

    /// Consumes and returns the longest run that stops at the first byte
    /// `stop` accepts. `stop` must accept only ASCII, so the run ends on a
    /// character boundary.
    fn take_run(&mut self, stop: impl Fn(u8) -> bool) -> &'a str {
        let rest = self.rest();
        let length = rest.bytes().position(stop).unwrap_or(rest.len());
        let run = rest.get(..length).unwrap_or("");
        self.pos += run.len();
        run
    }

    /// Consumes `word` when the input continues with it, ignoring ASCII case.
    fn consume_word(&mut self, word: &str) -> bool {
        let matches = self
            .rest()
            .get(..word.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(word));
        if matches {
            self.pos += word.len();
        }
        matches
    }

    // --- Output ---

    fn emit(&mut self, token: Token) {
        if !self.text.is_empty() {
            self.ready
                .push_back(Token::Characters(std::mem::take(&mut self.text)));
        }
        self.ready.push_back(token);
    }

    fn emit_eof(&mut self) {
        self.emit(Token::Eof);
        self.finished = true;
    }

    fn emit_comment(&mut self) {
        self.state = State::Data;
        self.emit(Token::Comment);
    }

    fn emit_doctype(&mut self) {
        self.state = State::Data;
        let doctype = std::mem::take(&mut self.doctype);
        self.emit(Token::Doctype(doctype));
    }

    fn emit_tag(&mut self) {
        self.finish_attribute();
        self.state = State::Data;
        let tag = Tag {
            name: std::mem::take(&mut self.tag.name),
            attributes: std::mem::take(&mut self.tag.attributes),
            self_closing: self.tag.self_closing,
        };
        if self.tag.is_end {
            self.emit(Token::EndTag(tag));
        } else {
            self.last_start_tag.clone_from(&tag.name);
            self.emit(Token::StartTag(tag));
        }
    }

    fn start_tag(&mut self, is_end: bool) {
        self.tag.name.clear();
        self.tag.attributes.clear();
        self.tag.is_end = is_end;
        self.tag.self_closing = false;
        self.tag.attribute_open = false;
    }

    /// Whether the tag being built is an end tag naming the element whose
    /// RCDATA or RAWTEXT content this is.
    fn is_appropriate_end_tag(&self) -> bool {
        self.tag.is_end && self.tag.name == self.last_start_tag
    }
}

/// ASCII white space as the tokenizer sees it (CR is gone by now).
fn is_space(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{c}' | ' ')
}

#[cfg(test)]
mod tests;
