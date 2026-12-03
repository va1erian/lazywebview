//! The table insertion modes: "in table", "in table text", "in caption",
//! "in column group", "in table body", "in row" and "in cell". Mail is built
//! of tables, so these get the most care.

use super::stack::Scope;
use super::{Builder, Insertion, Tok, is_space};
use crate::dom::{LocalName, Namespace, known};

fn is_table_section(name: LocalName) -> bool {
    matches!(name, known::TBODY | known::TFOOT | known::THEAD)
}

fn is_cell(name: LocalName) -> bool {
    matches!(name, known::TD | known::TH)
}

/// Start tags that end a caption, a row or a cell, because they start
/// something at table level.
fn is_table_structure(name: LocalName) -> bool {
    matches!(
        name,
        known::CAPTION
            | known::COL
            | known::COLGROUP
            | known::TBODY
            | known::TD
            | known::TFOOT
            | known::TH
            | known::THEAD
            | known::TR
    )
}

const TABLE_CONTEXT: [LocalName; 1] = [known::TABLE];
const TABLE_BODY_CONTEXT: [LocalName; 3] = [known::TBODY, known::TFOOT, known::THEAD];
const ROW_CONTEXT: [LocalName; 1] = [known::TR];

impl Builder<'_> {
    pub(super) fn in_table(&mut self, token: Tok) {
        match token {
            Tok::Space(_) | Tok::Text(_) if self.current_is_table_like() => {
                self.pending_table_text.clear();
                self.original_mode = self.mode;
                self.reprocess(Insertion::InTableText, token);
            }
            Tok::Comment => self.insert_comment(),
            Tok::Doctype(_) => {}
            Tok::Start(start) => match start.name {
                known::CAPTION => {
                    self.clear_back_to(&TABLE_CONTEXT);
                    if self.insert_html_element(start).is_some() {
                        self.push_marker();
                        self.mode = Insertion::InCaption;
                    }
                }
                known::COLGROUP => {
                    self.clear_back_to(&TABLE_CONTEXT);
                    if self.insert_html_element(start).is_some() {
                        self.mode = Insertion::InColumnGroup;
                    }
                }
                known::COL => {
                    self.clear_back_to(&TABLE_CONTEXT);
                    if self.insert_implied(known::COLGROUP).is_some() {
                        self.reprocess(Insertion::InColumnGroup, Tok::Start(start));
                    }
                }
                name if is_table_section(name) => {
                    self.clear_back_to(&TABLE_CONTEXT);
                    if self.insert_html_element(start).is_some() {
                        self.mode = Insertion::InTableBody;
                    }
                }
                known::TD | known::TH | known::TR => {
                    self.clear_back_to(&TABLE_CONTEXT);
                    if self.insert_implied(known::TBODY).is_some() {
                        self.reprocess(Insertion::InTableBody, Tok::Start(start));
                    }
                }
                known::TABLE => {
                    if self.close_table() {
                        self.process(self.mode, Tok::Start(start));
                    }
                }
                known::STYLE | known::SCRIPT | known::TEMPLATE => {
                    self.in_head(Tok::Start(start));
                }
                known::INPUT
                    if start
                        .attribute(known::TYPE)
                        .is_some_and(|value| value.eq_ignore_ascii_case("hidden")) =>
                {
                    self.insert_void_element(start);
                }
                known::FORM => {
                    if self.form.is_none()
                        && let Some(form) = self.insert_html_element(start)
                    {
                        self.form = Some(form.id);
                        self.pop();
                    }
                }
                _ => self.in_table_anything_else(Tok::Start(start)),
            },
            Tok::End(name) => match name {
                known::TABLE => {
                    self.close_table();
                }
                known::BODY
                | known::CAPTION
                | known::COL
                | known::COLGROUP
                | known::HTML
                | known::TBODY
                | known::TD
                | known::TFOOT
                | known::TH
                | known::THEAD
                | known::TR => {}
                known::TEMPLATE => self.template_end(),
                _ => self.in_table_anything_else(Tok::End(name)),
            },
            Tok::Eof => self.in_body(Tok::Eof),
            token => self.in_table_anything_else(token),
        }
    }

    /// Whether the current node is one text may not be inserted into.
    fn current_is_table_like(&self) -> bool {
        self.current().is_some_and(|node| {
            node.is(known::TABLE)
                || node.is(known::TEMPLATE)
                || node.is(known::TR)
                || node.namespace == Namespace::Html && is_table_section(node.name)
        })
    }

    /// Pops through the table and resets the mode; `false` when no table is
    /// in table scope (the token is then ignored).
    fn close_table(&mut self) -> bool {
        if !self.has_in_scope(Scope::Table, known::TABLE) {
            return false;
        }
        self.pop_until(known::TABLE);
        self.reset_insertion_mode();
        true
    }

    /// What does not belong in a table is processed as in body, but with
    /// foster parenting: whatever it inserts goes before the table.
    fn in_table_anything_else(&mut self, token: Tok) {
        self.foster_parenting = true;
        self.in_body(token);
        self.foster_parenting = false;
    }

    pub(super) fn in_table_text(&mut self, token: Tok) {
        match token {
            Tok::Space(text) | Tok::Text(text) => self.pending_table_text.push_str(text),
            token => {
                let pending = std::mem::take(&mut self.pending_table_text);
                if pending.chars().all(is_space) {
                    self.insert_text(&pending);
                } else {
                    self.in_table_anything_else(Tok::Text(&pending));
                }
                self.reprocess(self.original_mode, token);
            }
        }
    }

    pub(super) fn in_caption(&mut self, token: Tok) {
        match token {
            Tok::End(name) if name == known::CAPTION => {
                self.close_caption();
            }
            Tok::Start(ref start) if is_table_structure(start.name) => {
                if self.close_caption() {
                    self.reprocess(Insertion::InTable, token);
                }
            }
            Tok::End(name) if name == known::TABLE => {
                if self.close_caption() {
                    self.reprocess(Insertion::InTable, token);
                }
            }
            Tok::End(name) if is_table_structure(name) => {}
            Tok::End(known::BODY | known::HTML) => {}
            token => self.in_body(token),
        }
    }

    fn close_caption(&mut self) -> bool {
        if !self.has_in_scope(Scope::Table, known::CAPTION) {
            return false;
        }
        self.generate_implied_end_tags(None);
        self.pop_until(known::CAPTION);
        self.clear_formatting_to_marker();
        self.mode = Insertion::InTable;
        true
    }

    pub(super) fn in_column_group(&mut self, token: Tok) {
        match token {
            Tok::Space(text) => self.insert_text(text),
            Tok::Comment => self.insert_comment(),
            Tok::Doctype(_) => {}
            Tok::Start(start) => match start.name {
                known::HTML => self.in_body(Tok::Start(start)),
                known::COL => self.insert_void_element(start),
                known::TEMPLATE => self.in_head(Tok::Start(start)),
                _ => self.leave_column_group(Tok::Start(start)),
            },
            Tok::End(name) => match name {
                known::COLGROUP => {
                    if self.current_is(known::COLGROUP) {
                        self.pop();
                        self.mode = Insertion::InTable;
                    }
                }
                known::COL => {}
                known::TEMPLATE => self.template_end(),
                _ => self.leave_column_group(Tok::End(name)),
            },
            Tok::Eof => self.in_body(Tok::Eof),
            token => self.leave_column_group(token),
        }
    }

    fn leave_column_group(&mut self, token: Tok) {
        if self.current_is(known::COLGROUP) {
            self.pop();
            self.reprocess(Insertion::InTable, token);
        }
    }

    pub(super) fn in_table_body(&mut self, token: Tok) {
        match token {
            Tok::Start(start) if start.name == known::TR => {
                self.clear_back_to(&TABLE_BODY_CONTEXT);
                if self.insert_html_element(start).is_some() {
                    self.mode = Insertion::InRow;
                }
            }
            Tok::Start(start) if is_cell(start.name) => {
                self.clear_back_to(&TABLE_BODY_CONTEXT);
                if self.insert_implied(known::TR).is_some() {
                    self.reprocess(Insertion::InRow, Tok::Start(start));
                }
            }
            Tok::End(name) if is_table_section(name) => {
                if self.has_in_scope(Scope::Table, name) {
                    self.clear_back_to(&TABLE_BODY_CONTEXT);
                    self.pop();
                    self.mode = Insertion::InTable;
                }
            }
            Tok::Start(ref start)
                if matches!(start.name, known::CAPTION | known::COL | known::COLGROUP)
                    || is_table_section(start.name) =>
            {
                self.leave_table_body(token);
            }
            Tok::End(name) if name == known::TABLE => self.leave_table_body(Tok::End(name)),
            Tok::End(
                known::BODY
                | known::CAPTION
                | known::COL
                | known::COLGROUP
                | known::HTML
                | known::TD
                | known::TH
                | known::TR,
            ) => {}
            token => self.in_table(token),
        }
    }

    fn leave_table_body(&mut self, token: Tok) {
        if self.has_in_scope_where(Scope::Table, is_table_section) {
            self.clear_back_to(&TABLE_BODY_CONTEXT);
            self.pop();
            self.reprocess(Insertion::InTable, token);
        }
    }

    pub(super) fn in_row(&mut self, token: Tok) {
        match token {
            Tok::Start(start) if is_cell(start.name) => {
                self.clear_back_to(&ROW_CONTEXT);
                if self.insert_html_element(start).is_some() {
                    self.mode = Insertion::InCell;
                    self.push_marker();
                }
            }
            Tok::End(name) if name == known::TR => {
                self.leave_row(None);
            }
            Tok::Start(ref start)
                if matches!(start.name, known::CAPTION | known::COL | known::COLGROUP)
                    || is_table_section(start.name)
                    || start.name == known::TR =>
            {
                self.leave_row(Some(token));
            }
            Tok::End(name) if name == known::TABLE => self.leave_row(Some(Tok::End(name))),
            Tok::End(name) if is_table_section(name) => {
                if self.has_in_scope(Scope::Table, name) {
                    self.leave_row(Some(Tok::End(name)));
                }
            }
            Tok::End(
                known::BODY
                | known::CAPTION
                | known::COL
                | known::COLGROUP
                | known::HTML
                | known::TD
                | known::TH,
            ) => {}
            token => self.in_table(token),
        }
    }

    /// Closes the row; the token that caused it, if any, is then processed
    /// in "in table body".
    fn leave_row(&mut self, token: Option<Tok>) {
        if !self.has_in_scope(Scope::Table, known::TR) {
            return;
        }
        self.clear_back_to(&ROW_CONTEXT);
        self.pop();
        self.mode = Insertion::InTableBody;
        if let Some(token) = token {
            self.process(Insertion::InTableBody, token);
        }
    }

    pub(super) fn in_cell(&mut self, token: Tok) {
        match token {
            Tok::End(name) if is_cell(name) => {
                if self.has_in_scope(Scope::Table, name) {
                    self.close_cell();
                }
            }
            Tok::Start(ref start) if is_table_structure(start.name) => {
                if self.has_in_scope_where(Scope::Table, is_cell) {
                    self.close_cell();
                    self.process(Insertion::InRow, token);
                }
            }
            Tok::End(known::BODY | known::CAPTION | known::COL | known::COLGROUP | known::HTML) => {
            }
            Tok::End(name)
                if matches!(name, known::TABLE | known::TR) || is_table_section(name) =>
            {
                if self.has_in_scope(Scope::Table, name) {
                    self.close_cell();
                    self.process(Insertion::InRow, Tok::End(name));
                }
            }
            token => self.in_body(token),
        }
    }

    fn close_cell(&mut self) {
        self.generate_implied_end_tags(None);
        self.pop_until_where(is_cell);
        self.clear_formatting_to_marker();
        self.mode = Insertion::InRow;
    }
}
