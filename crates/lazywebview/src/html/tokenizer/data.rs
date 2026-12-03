//! The data, RCDATA, RAWTEXT and PLAINTEXT states and the tag states.

use super::{State, Tokenizer, is_space};

const REPLACEMENT: char = '\u{fffd}';

impl Tokenizer<'_> {
    /// Data, RCDATA, RAWTEXT and PLAINTEXT: they differ only in which
    /// characters stop a run.
    pub(super) fn text_state(&mut self) {
        let state = self.state;
        let run = match state {
            State::Data | State::Rcdata => self.take_run(|b| matches!(b, b'<' | b'&' | 0)),
            State::Rawtext => self.take_run(|b| matches!(b, b'<' | 0)),
            _ => self.take_run(|b| b == 0),
        };
        self.text.push_str(run);
        match self.consume() {
            None => self.emit_eof(),
            Some('&') => self.push_reference(false),
            Some('<') => {
                self.state = match state {
                    State::Data => State::TagOpen,
                    State::Rcdata => State::RcdataLessThan,
                    _ => State::RawtextLessThan,
                };
            }
            // The tree builder drops NUL in data, where the spec still
            // emits it, and the spec replaces it everywhere else.
            Some('\0') if state == State::Data => self.text.push('\0'),
            Some('\0') => self.text.push(REPLACEMENT),
            Some(c) => self.text.push(c),
        }
    }

    pub(super) fn tag_open(&mut self) {
        match self.consume() {
            Some('!') => self.state = State::MarkupDeclarationOpen,
            Some('/') => self.state = State::EndTagOpen,
            Some(c) if c.is_ascii_alphabetic() => {
                self.start_tag(false);
                self.reconsume(Some(c));
                self.state = State::TagName;
            }
            Some('?') => {
                self.reconsume(Some('?'));
                self.state = State::BogusComment;
            }
            None => {
                self.text.push('<');
                self.emit_eof();
            }
            other => {
                self.text.push('<');
                self.reconsume(other);
                self.state = State::Data;
            }
        }
    }

    pub(super) fn end_tag_open(&mut self) {
        match self.consume() {
            Some(c) if c.is_ascii_alphabetic() => {
                self.start_tag(true);
                self.reconsume(Some(c));
                self.state = State::TagName;
            }
            Some('>') => self.state = State::Data,
            None => {
                self.text.push_str("</");
                self.emit_eof();
            }
            other => {
                self.reconsume(other);
                self.state = State::BogusComment;
            }
        }
    }

    pub(super) fn tag_name(&mut self) {
        match self.consume() {
            Some(c) if is_space(c) => self.state = State::BeforeAttributeName,
            Some('/') => self.state = State::SelfClosingStartTag,
            Some('>') => self.emit_tag(),
            Some('\0') => self.tag.name.push(REPLACEMENT),
            Some(c) => self.tag.name.push(c.to_ascii_lowercase()),
            None => self.emit_eof(),
        }
    }

    /// The text state an RCDATA or RAWTEXT end-tag state falls back to.
    fn raw_text_state(&self) -> State {
        match self.state {
            State::RcdataLessThan | State::RcdataEndTagOpen | State::RcdataEndTagName => {
                State::Rcdata
            }
            _ => State::Rawtext,
        }
    }

    pub(super) fn raw_less_than(&mut self) {
        let fallback = self.raw_text_state();
        match self.consume() {
            Some('/') => {
                self.temporary.clear();
                self.state = if fallback == State::Rcdata {
                    State::RcdataEndTagOpen
                } else {
                    State::RawtextEndTagOpen
                };
            }
            other => {
                self.text.push('<');
                self.reconsume(other);
                self.state = fallback;
            }
        }
    }

    pub(super) fn raw_end_tag_open(&mut self) {
        let fallback = self.raw_text_state();
        match self.consume() {
            Some(c) if c.is_ascii_alphabetic() => {
                self.start_tag(true);
                self.reconsume(Some(c));
                self.state = if fallback == State::Rcdata {
                    State::RcdataEndTagName
                } else {
                    State::RawtextEndTagName
                };
            }
            other => {
                self.text.push_str("</");
                self.reconsume(other);
                self.state = fallback;
            }
        }
    }

    pub(super) fn raw_end_tag_name(&mut self) {
        let fallback = self.raw_text_state();
        let c = self.consume();
        let appropriate = self.is_appropriate_end_tag();
        match c {
            Some(c) if is_space(c) && appropriate => self.state = State::BeforeAttributeName,
            Some('/') if appropriate => self.state = State::SelfClosingStartTag,
            Some('>') if appropriate => self.emit_tag(),
            Some(c) if c.is_ascii_alphabetic() => {
                self.tag.name.push(c.to_ascii_lowercase());
                self.temporary.push(c);
            }
            other => {
                self.text.push_str("</");
                self.text.push_str(&self.temporary);
                self.reconsume(other);
                self.state = fallback;
            }
        }
    }
}
