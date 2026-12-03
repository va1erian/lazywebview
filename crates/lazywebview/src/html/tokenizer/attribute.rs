//! The attribute states and the self-closing start tag state.

use super::{MAX_ATTRIBUTES, RawAttribute, State, Tokenizer, is_space};

const REPLACEMENT: char = '\u{fffd}';

impl Tokenizer<'_> {
    pub(super) fn start_attribute(&mut self) {
        self.finish_attribute();
        self.tag.attribute_open = true;
    }

    /// Files the attribute being built unless one of that name came first:
    /// the first wins, as in the spec.
    pub(super) fn finish_attribute(&mut self) {
        if !self.tag.attribute_open {
            return;
        }
        self.tag.attribute_open = false;
        let name = std::mem::take(&mut self.tag.attribute_name);
        let value = std::mem::take(&mut self.tag.attribute_value);
        let seen = self.tag.attributes.iter().any(|a| a.name == name);
        if !seen && self.tag.attributes.len() < MAX_ATTRIBUTES {
            self.tag.attributes.push(RawAttribute { name, value });
        }
    }

    pub(super) fn before_attribute_name(&mut self) {
        let c = self.consume();
        match c {
            Some(c) if is_space(c) => {}
            Some('/' | '>') | None => {
                self.reconsume(c);
                self.state = State::AfterAttributeName;
            }
            Some('=') => {
                self.start_attribute();
                self.tag.attribute_name.push('=');
                self.state = State::AttributeName;
            }
            other => {
                self.start_attribute();
                self.reconsume(other);
                self.state = State::AttributeName;
            }
        }
    }

    pub(super) fn attribute_name(&mut self) {
        let c = self.consume();
        match c {
            Some(c) if is_space(c) => self.state = State::AfterAttributeName,
            Some('/' | '>') | None => {
                self.reconsume(c);
                self.state = State::AfterAttributeName;
            }
            Some('=') => self.state = State::BeforeAttributeValue,
            Some('\0') => self.tag.attribute_name.push(REPLACEMENT),
            Some(c) => self.tag.attribute_name.push(c.to_ascii_lowercase()),
        }
    }

    pub(super) fn after_attribute_name(&mut self) {
        match self.consume() {
            Some(c) if is_space(c) => {}
            Some('/') => self.state = State::SelfClosingStartTag,
            Some('=') => self.state = State::BeforeAttributeValue,
            Some('>') => self.emit_tag(),
            None => self.emit_eof(),
            other => {
                self.start_attribute();
                self.reconsume(other);
                self.state = State::AttributeName;
            }
        }
    }

    pub(super) fn before_attribute_value(&mut self) {
        match self.consume() {
            Some(c) if is_space(c) => {}
            Some('"') => self.state = State::AttributeValueDoubleQuoted,
            Some('\'') => self.state = State::AttributeValueSingleQuoted,
            Some('>') => self.emit_tag(),
            other => {
                self.reconsume(other);
                self.state = State::AttributeValueUnquoted;
            }
        }
    }

    /// A quoted value; `quote` is `"` or `'`.
    pub(super) fn quoted_attribute_value(&mut self, quote: u8) {
        let run = self.take_run(|b| b == quote || b == b'&' || b == 0);
        self.tag.attribute_value.push_str(run);
        match self.consume() {
            Some('&') => self.push_reference(true),
            Some('\0') => self.tag.attribute_value.push(REPLACEMENT),
            Some(_) => self.state = State::AfterAttributeValueQuoted,
            None => self.emit_eof(),
        }
    }

    pub(super) fn unquoted_attribute_value(&mut self) {
        match self.consume() {
            Some(c) if is_space(c) => self.state = State::BeforeAttributeName,
            Some('&') => self.push_reference(true),
            Some('>') => self.emit_tag(),
            Some('\0') => self.tag.attribute_value.push(REPLACEMENT),
            Some(c) => self.tag.attribute_value.push(c),
            None => self.emit_eof(),
        }
    }

    pub(super) fn after_attribute_value_quoted(&mut self) {
        match self.consume() {
            Some(c) if is_space(c) => self.state = State::BeforeAttributeName,
            Some('/') => self.state = State::SelfClosingStartTag,
            Some('>') => self.emit_tag(),
            None => self.emit_eof(),
            other => {
                self.reconsume(other);
                self.state = State::BeforeAttributeName;
            }
        }
    }

    pub(super) fn self_closing_start_tag(&mut self) {
        match self.consume() {
            Some('>') => {
                self.tag.self_closing = true;
                self.emit_tag();
            }
            None => self.emit_eof(),
            other => {
                self.reconsume(other);
                self.state = State::BeforeAttributeName;
            }
        }
    }
}
