//! `<!` constructs: comments (whose text is dropped), bogus comments and
//! CDATA sections.

use super::{State, Tokenizer};

const CDATA_OPEN: &str = "[CDATA[";

impl Tokenizer<'_> {
    pub(super) fn markup_declaration_open(&mut self) {
        if self.consume_word("--") {
            self.state = State::CommentStart;
        } else if self.consume_word("doctype") {
            self.state = State::Doctype;
        } else if self.rest().starts_with(CDATA_OPEN) {
            self.pos += CDATA_OPEN.len();
            // Outside foreign content it is a bogus comment.
            self.state = if self.allow_cdata {
                State::CdataSection
            } else {
                State::BogusComment
            };
        } else {
            self.state = State::BogusComment;
        }
    }

    pub(super) fn bogus_comment(&mut self) {
        self.take_run(|b| b == b'>');
        if self.consume().is_none() {
            self.emit_comment();
            self.emit_eof();
        } else {
            self.emit_comment();
        }
    }

    /// The comment states. The comment's text is not kept, so only the
    /// dashes, `!` and `>` that can end it are looked at; the end of the
    /// input ends it too.
    pub(super) fn comment(&mut self) {
        if self.state == State::Comment {
            self.take_run(|b| b == b'-');
        }
        let c = self.consume();
        if c.is_none() {
            self.emit_comment();
            self.emit_eof();
            return;
        }
        let next = match (self.state, c) {
            (State::Comment, _) => State::CommentEndDash,
            (State::CommentStart, Some('-')) => State::CommentStartDash,
            (State::CommentStart | State::CommentStartDash | State::CommentEnd, Some('>'))
            | (State::CommentEndBang, Some('>')) => {
                self.emit_comment();
                return;
            }
            (State::CommentStartDash | State::CommentEndDash, Some('-')) => State::CommentEnd,
            (State::CommentEndBang, Some('-')) => State::CommentEndDash,
            (State::CommentEnd, Some('-')) => State::CommentEnd,
            (State::CommentEnd, Some('!')) => State::CommentEndBang,
            _ => {
                self.reconsume(c);
                State::Comment
            }
        };
        self.state = next;
    }

    pub(super) fn cdata_section(&mut self) {
        match self.state {
            State::CdataSection => {
                let run = self.take_run(|b| b == b']');
                self.text.push_str(run);
                match self.consume() {
                    Some(_) => self.state = State::CdataSectionBracket,
                    None => self.emit_eof(),
                }
            }
            State::CdataSectionBracket => match self.consume() {
                Some(']') => self.state = State::CdataSectionEnd,
                other => {
                    self.text.push(']');
                    self.reconsume(other);
                    self.state = State::CdataSection;
                }
            },
            _ => match self.consume() {
                Some(']') => self.text.push(']'),
                Some('>') => self.state = State::Data,
                other => {
                    self.text.push_str("]]");
                    self.reconsume(other);
                    self.state = State::CdataSection;
                }
            },
        }
    }
}
