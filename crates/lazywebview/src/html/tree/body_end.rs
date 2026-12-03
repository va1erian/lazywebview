//! The "in body" insertion mode: end tags.

use super::body::{is_formatting, is_heading};
use super::stack::{Scope, is_special};
use super::{Builder, Insertion, Start, Tok};
use crate::dom::{LocalName, known};

/// End tags that close their element if it is in scope, and nothing else.
fn closes_block(name: LocalName) -> bool {
    matches!(
        name,
        known::ADDRESS
            | known::ARTICLE
            | known::ASIDE
            | known::BLOCKQUOTE
            | known::BUTTON
            | known::CENTER
            | known::DETAILS
            | known::DIALOG
            | known::DIR
            | known::DIV
            | known::DL
            | known::FIELDSET
            | known::FIGCAPTION
            | known::FIGURE
            | known::FOOTER
            | known::HEADER
            | known::HGROUP
            | known::LISTING
            | known::MAIN
            | known::MENU
            | known::NAV
            | known::OL
            | known::PRE
            | known::SEARCH
            | known::SECTION
            | known::SUMMARY
            | known::UL
    )
}

impl Builder<'_> {
    pub(super) fn in_body_end(&mut self, name: LocalName) {
        match name {
            known::BODY => {
                if self.has_in_scope(Scope::Default, known::BODY) {
                    self.mode = Insertion::AfterBody;
                }
            }
            known::HTML => {
                if self.has_in_scope(Scope::Default, known::BODY) {
                    self.reprocess(Insertion::AfterBody, Tok::End(name));
                }
            }
            name if closes_block(name) => self.close_element_in_scope(name),
            known::FORM => self.form_end(),
            known::P => {
                if !self.has_in_scope(Scope::Button, known::P)
                    && self.insert_implied(known::P).is_none()
                {
                    return;
                }
                self.close_p();
            }
            known::LI => {
                if self.has_in_scope(Scope::ListItem, known::LI) {
                    self.generate_implied_end_tags(Some(known::LI));
                    self.pop_until(known::LI);
                }
            }
            known::DD | known::DT => {
                if self.has_in_scope(Scope::Default, name) {
                    self.generate_implied_end_tags(Some(name));
                    self.pop_until(name);
                }
            }
            name if is_heading(name) => {
                if self.has_in_scope_where(Scope::Default, is_heading) {
                    self.generate_implied_end_tags(None);
                    self.pop_until_where(is_heading);
                }
            }
            name if is_formatting(name) => {
                if !self.adoption_agency(name) {
                    self.any_other_end_tag(name);
                }
            }
            known::APPLET | known::MARQUEE | known::OBJECT => {
                if self.has_in_scope(Scope::Default, name) {
                    self.generate_implied_end_tags(None);
                    self.pop_until(name);
                    self.clear_formatting_to_marker();
                }
            }
            // `</br>` is a `<br>` without attributes.
            known::BR => self.in_body_start(Start {
                name: known::BR,
                attributes: Vec::new(),
                self_closing: false,
            }),
            known::TEMPLATE => self.template_end(),
            name => self.any_other_end_tag(name),
        }
    }

    fn close_element_in_scope(&mut self, name: LocalName) {
        if self.has_in_scope(Scope::Default, name) {
            self.generate_implied_end_tags(None);
            self.pop_until(name);
        }
    }

    fn form_end(&mut self) {
        let Some(form) = self.form.take() else {
            return;
        };
        if self.node_in_scope(Scope::Default, form) {
            self.generate_implied_end_tags(None);
            self.stack.retain(|node| node.id != form);
        }
    }

    /// "Any other end tag": closes the nearest open element of that name
    /// unless a special element is in the way.
    pub(super) fn any_other_end_tag(&mut self, name: LocalName) {
        for index in (0..self.stack.len()).rev() {
            let Some(node) = self.stack.get(index).copied() else {
                return;
            };
            if node.is(name) {
                self.generate_implied_end_tags(Some(name));
                self.stack.truncate(index);
                return;
            }
            if is_special(node) {
                return;
            }
        }
    }
}
