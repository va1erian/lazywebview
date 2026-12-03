//! The DOCTYPE states.

use super::{State, Tokenizer, is_space};

const REPLACEMENT: char = '\u{fffd}';

impl Tokenizer<'_> {
    pub(super) fn doctype_state(&mut self) {
        match self.state {
            State::Doctype => self.doctype_start(),
            State::BeforeDoctypeName => self.before_doctype_name(),
            State::DoctypeName => self.doctype_name(),
            State::AfterDoctypeName => self.after_doctype_name(),
            State::AfterDoctypePublicKeyword | State::AfterDoctypeSystemKeyword => {
                self.after_doctype_keyword();
            }
            State::BeforeDoctypePublicIdentifier | State::BeforeDoctypeSystemIdentifier => {
                self.before_doctype_identifier();
            }
            State::DoctypePublicIdentifierDoubleQuoted => self.doctype_identifier(false, '"'),
            State::DoctypePublicIdentifierSingleQuoted => self.doctype_identifier(false, '\''),
            State::DoctypeSystemIdentifierDoubleQuoted => self.doctype_identifier(true, '"'),
            State::DoctypeSystemIdentifierSingleQuoted => self.doctype_identifier(true, '\''),
            State::AfterDoctypePublicIdentifier => self.after_doctype_public_identifier(),
            State::BetweenDoctypePublicAndSystemIdentifiers => self.between_identifiers(),
            State::AfterDoctypeSystemIdentifier => self.after_doctype_system_identifier(),
            _ => self.bogus_doctype(),
        }
    }

    fn doctype_start(&mut self) {
        match self.consume() {
            Some(c) if is_space(c) => self.state = State::BeforeDoctypeName,
            None => self.emit_doctype_at_eof(),
            other => {
                self.reconsume(other);
                self.state = State::BeforeDoctypeName;
            }
        }
    }

    fn before_doctype_name(&mut self) {
        match self.consume() {
            Some(c) if is_space(c) => {}
            Some('>') => self.emit_quirky_doctype(),
            None => self.emit_doctype_at_eof(),
            Some(c) => {
                let c = if c == '\0' {
                    REPLACEMENT
                } else {
                    c.to_ascii_lowercase()
                };
                self.doctype.name = Some(c.to_string());
                self.state = State::DoctypeName;
            }
        }
    }

    fn doctype_name(&mut self) {
        match self.consume() {
            Some(c) if is_space(c) => self.state = State::AfterDoctypeName,
            Some('>') => self.emit_doctype(),
            None => self.emit_doctype_at_eof(),
            Some(c) => {
                let c = if c == '\0' {
                    REPLACEMENT
                } else {
                    c.to_ascii_lowercase()
                };
                self.doctype.name.get_or_insert_with(String::new).push(c);
            }
        }
    }

    fn after_doctype_name(&mut self) {
        let c = self.consume();
        match c {
            Some(c) if is_space(c) => {}
            Some('>') => self.emit_doctype(),
            None => self.emit_doctype_at_eof(),
            Some(_) => {
                self.reconsume(c);
                if self.consume_word("public") {
                    self.state = State::AfterDoctypePublicKeyword;
                } else if self.consume_word("system") {
                    self.state = State::AfterDoctypeSystemKeyword;
                } else {
                    self.start_bogus_doctype();
                }
            }
        }
    }

    /// After `PUBLIC` or `SYSTEM`.
    fn after_doctype_keyword(&mut self) {
        let system = self.state == State::AfterDoctypeSystemKeyword;
        let c = self.consume();
        match c {
            Some(c) if is_space(c) => {
                self.state = if system {
                    State::BeforeDoctypeSystemIdentifier
                } else {
                    State::BeforeDoctypePublicIdentifier
                };
            }
            Some(quote @ ('"' | '\'')) => self.begin_identifier(system, quote),
            Some('>') => self.emit_quirky_doctype(),
            None => self.emit_doctype_at_eof(),
            other => {
                self.reconsume(other);
                self.start_bogus_doctype();
            }
        }
    }

    fn before_doctype_identifier(&mut self) {
        let system = self.state == State::BeforeDoctypeSystemIdentifier;
        match self.consume() {
            Some(c) if is_space(c) => {}
            Some(quote @ ('"' | '\'')) => self.begin_identifier(system, quote),
            Some('>') => self.emit_quirky_doctype(),
            None => self.emit_doctype_at_eof(),
            other => {
                self.reconsume(other);
                self.start_bogus_doctype();
            }
        }
    }

    fn after_doctype_public_identifier(&mut self) {
        match self.consume() {
            Some(c) if is_space(c) => self.state = State::BetweenDoctypePublicAndSystemIdentifiers,
            Some('>') => self.emit_doctype(),
            Some(quote @ ('"' | '\'')) => self.begin_identifier(true, quote),
            None => self.emit_doctype_at_eof(),
            other => {
                self.reconsume(other);
                self.start_bogus_doctype();
            }
        }
    }

    fn between_identifiers(&mut self) {
        match self.consume() {
            Some(c) if is_space(c) => {}
            Some('>') => self.emit_doctype(),
            Some(quote @ ('"' | '\'')) => self.begin_identifier(true, quote),
            None => self.emit_doctype_at_eof(),
            other => {
                self.reconsume(other);
                self.start_bogus_doctype();
            }
        }
    }

    fn after_doctype_system_identifier(&mut self) {
        match self.consume() {
            Some(c) if is_space(c) => {}
            Some('>') => self.emit_doctype(),
            None => self.emit_doctype_at_eof(),
            other => {
                self.reconsume(other);
                self.state = State::BogusDoctype;
            }
        }
    }

    /// Inside a quoted public (`system` false) or system identifier.
    fn doctype_identifier(&mut self, system: bool, quote: char) {
        match self.consume() {
            Some(c) if c == quote => {
                self.state = if system {
                    State::AfterDoctypeSystemIdentifier
                } else {
                    State::AfterDoctypePublicIdentifier
                };
            }
            Some('>') => self.emit_quirky_doctype(),
            None => self.emit_doctype_at_eof(),
            Some(c) => {
                let c = if c == '\0' { REPLACEMENT } else { c };
                self.identifier_mut(system)
                    .get_or_insert_with(String::new)
                    .push(c);
            }
        }
    }

    fn bogus_doctype(&mut self) {
        self.take_run(|b| b == b'>');
        match self.consume() {
            Some(_) => self.emit_doctype(),
            None => self.emit_doctype_at_eof(),
        }
    }

    fn identifier_mut(&mut self, system: bool) -> &mut Option<String> {
        if system {
            &mut self.doctype.system_id
        } else {
            &mut self.doctype.public_id
        }
    }

    fn begin_identifier(&mut self, system: bool, quote: char) {
        *self.identifier_mut(system) = Some(String::new());
        self.state = match (system, quote) {
            (false, '"') => State::DoctypePublicIdentifierDoubleQuoted,
            (false, _) => State::DoctypePublicIdentifierSingleQuoted,
            (true, '"') => State::DoctypeSystemIdentifierDoubleQuoted,
            (true, _) => State::DoctypeSystemIdentifierSingleQuoted,
        };
    }

    fn start_bogus_doctype(&mut self) {
        self.doctype.force_quirks = true;
        self.state = State::BogusDoctype;
    }

    fn emit_quirky_doctype(&mut self) {
        self.doctype.force_quirks = true;
        self.emit_doctype();
    }

    fn emit_doctype_at_eof(&mut self) {
        self.emit_quirky_doctype();
        self.emit_eof();
    }
}
