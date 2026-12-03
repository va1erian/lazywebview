//! The "in select" and "in select in table" insertion modes.

use super::stack::Scope;
use super::{Builder, Tok};
use crate::dom::{LocalName, known};

/// What closes a select that sits in a table.
fn is_table_part(name: LocalName) -> bool {
    matches!(
        name,
        known::CAPTION
            | known::TABLE
            | known::TBODY
            | known::TFOOT
            | known::THEAD
            | known::TR
            | known::TD
            | known::TH
    )
}

impl Builder<'_> {
    pub(super) fn in_select(&mut self, token: Tok) {
        match token {
            Tok::Space(text) | Tok::Text(text) => self.insert_text(text),
            Tok::Comment => self.insert_comment(),
            Tok::Start(start) => match start.name {
                known::HTML => self.in_body(Tok::Start(start)),
                known::OPTION => {
                    if self.current_is(known::OPTION) {
                        self.pop();
                    }
                    self.insert_html_element(start);
                }
                known::OPTGROUP => {
                    if self.current_is(known::OPTION) {
                        self.pop();
                    }
                    if self.current_is(known::OPTGROUP) {
                        self.pop();
                    }
                    self.insert_html_element(start);
                }
                known::HR => {
                    if self.current_is(known::OPTION) {
                        self.pop();
                    }
                    if self.current_is(known::OPTGROUP) {
                        self.pop();
                    }
                    self.insert_void_element(start);
                }
                known::SELECT => {
                    self.close_select();
                }
                known::INPUT | known::KEYGEN | known::TEXTAREA => {
                    if self.close_select() {
                        self.process(self.mode, Tok::Start(start));
                    }
                }
                known::SCRIPT | known::TEMPLATE => self.in_head(Tok::Start(start)),
                _ => {}
            },
            Tok::End(name) => match name {
                known::OPTGROUP => {
                    let below_is_group = self
                        .stack
                        .len()
                        .checked_sub(2)
                        .and_then(|index| self.stack.get(index))
                        .is_some_and(|node| node.is(known::OPTGROUP));
                    if self.current_is(known::OPTION) && below_is_group {
                        self.pop();
                    }
                    if self.current_is(known::OPTGROUP) {
                        self.pop();
                    }
                }
                known::OPTION => {
                    if self.current_is(known::OPTION) {
                        self.pop();
                    }
                }
                known::SELECT => {
                    self.close_select();
                }
                known::TEMPLATE => self.template_end(),
                _ => {}
            },
            Tok::Eof => self.in_body(Tok::Eof),
            Tok::Doctype(_) => {}
        }
    }

    /// Pops through the select and resets the mode; `false` when no select
    /// is in select scope.
    fn close_select(&mut self) -> bool {
        if !self.has_in_scope(Scope::Select, known::SELECT) {
            return false;
        }
        self.pop_until(known::SELECT);
        self.reset_insertion_mode();
        true
    }

    pub(super) fn in_select_in_table(&mut self, token: Tok) {
        match token {
            Tok::Start(ref start) if is_table_part(start.name) => {
                self.pop_until(known::SELECT);
                self.reset_insertion_mode();
                self.process(self.mode, token);
            }
            Tok::End(name) if is_table_part(name) => {
                if self.has_in_scope(Scope::Table, name) {
                    self.pop_until(known::SELECT);
                    self.reset_insertion_mode();
                    self.process(self.mode, Tok::End(name));
                }
            }
            token => self.in_select(token),
        }
    }
}
