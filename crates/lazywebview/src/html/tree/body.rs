//! The "in body" insertion mode: characters and start tags.

use super::stack::{Scope, is_special};
use super::{Builder, Insertion, Start, Tok, TokenizerMode};
use crate::dom::{LocalName, Namespace, QuirksMode, known};

/// Start tags that close an open `<p>` and open a block.
fn is_block_start(name: LocalName) -> bool {
    matches!(
        name,
        known::ADDRESS
            | known::ARTICLE
            | known::ASIDE
            | known::BLOCKQUOTE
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
            | known::MAIN
            | known::MENU
            | known::NAV
            | known::OL
            | known::P
            | known::SEARCH
            | known::SECTION
            | known::SUMMARY
            | known::UL
    )
}

pub(super) fn is_heading(name: LocalName) -> bool {
    matches!(
        name,
        known::H1 | known::H2 | known::H3 | known::H4 | known::H5 | known::H6
    )
}

/// Elements the adoption agency algorithm handles.
pub(super) fn is_formatting(name: LocalName) -> bool {
    matches!(
        name,
        known::A
            | known::B
            | known::BIG
            | known::CODE
            | known::EM
            | known::FONT
            | known::I
            | known::NOBR
            | known::S
            | known::SMALL
            | known::STRIKE
            | known::STRONG
            | known::TT
            | known::U
    )
}

impl Builder<'_> {
    pub(super) fn in_body(&mut self, token: Tok) {
        match token {
            Tok::Space(text) => {
                self.reconstruct_formatting();
                self.insert_text(text);
            }
            Tok::Text(text) => {
                self.reconstruct_formatting();
                self.insert_text(text);
                self.frameset_ok = false;
            }
            Tok::Comment => self.insert_comment(),
            Tok::Doctype(_) | Tok::Eof => {}
            Tok::Start(start) => self.in_body_start(start),
            Tok::End(name) => self.in_body_end(name),
        }
    }

    pub(super) fn in_body_start(&mut self, start: Start) {
        match start.name {
            known::HTML => self.merge_attributes_into(0, start),
            known::BASE
            | known::BASEFONT
            | known::BGSOUND
            | known::LINK
            | known::META
            | known::NOFRAMES
            | known::SCRIPT
            | known::STYLE
            | known::TEMPLATE
            | known::TITLE => self.in_head(Tok::Start(start)),
            known::BODY => self.body_start(start),
            known::FRAMESET => self.frameset_start(start),
            name if is_block_start(name) => {
                self.close_p_in_button_scope();
                self.insert_html_element(start);
            }
            name if is_heading(name) => {
                self.close_p_in_button_scope();
                if self
                    .current()
                    .is_some_and(|node| node.namespace == Namespace::Html && is_heading(node.name))
                {
                    self.pop();
                }
                self.insert_html_element(start);
            }
            known::PRE | known::LISTING => {
                self.close_p_in_button_scope();
                self.insert_html_element(start);
                self.skip_newline = true;
                self.frameset_ok = false;
            }
            known::FORM => self.form_start(start),
            known::LI | known::DD | known::DT => self.list_item_start(start),
            known::PLAINTEXT => {
                self.close_p_in_button_scope();
                if self.insert_html_element(start).is_some() {
                    self.tokenizer.set_mode(TokenizerMode::Plaintext);
                }
            }
            known::BUTTON => {
                if self.has_in_scope(Scope::Default, known::BUTTON) {
                    self.generate_implied_end_tags(None);
                    self.pop_until(known::BUTTON);
                }
                self.reconstruct_formatting();
                self.insert_html_element(start);
                self.frameset_ok = false;
            }
            known::A => self.anchor_start(start),
            name if is_formatting(name) => self.formatting_start(start),
            known::APPLET | known::MARQUEE | known::OBJECT => {
                self.reconstruct_formatting();
                if self.insert_html_element(start).is_some() {
                    self.push_marker();
                }
                self.frameset_ok = false;
            }
            known::TABLE => {
                if self.doc.quirks_mode != QuirksMode::Quirks {
                    self.close_p_in_button_scope();
                }
                if self.insert_html_element(start).is_some() {
                    self.mode = Insertion::InTable;
                }
                self.frameset_ok = false;
            }
            known::AREA | known::BR | known::EMBED | known::IMG | known::KEYGEN | known::WBR => {
                self.reconstruct_formatting();
                self.insert_void_element(start);
                self.frameset_ok = false;
            }
            known::INPUT => {
                self.reconstruct_formatting();
                let hidden = start
                    .attribute(known::TYPE)
                    .is_some_and(|value| value.eq_ignore_ascii_case("hidden"));
                self.insert_void_element(start);
                if !hidden {
                    self.frameset_ok = false;
                }
            }
            known::PARAM | known::SOURCE | known::TRACK => self.insert_void_element(start),
            known::HR => {
                self.close_p_in_button_scope();
                self.insert_void_element(start);
                self.frameset_ok = false;
            }
            known::IMAGE => {
                let start = Start {
                    name: known::IMG,
                    ..start
                };
                self.in_body_start(start);
            }
            known::TEXTAREA => {
                self.parse_text_element(start, TokenizerMode::Rcdata);
                self.skip_newline = true;
                self.frameset_ok = false;
            }
            known::XMP => {
                self.close_p_in_button_scope();
                self.reconstruct_formatting();
                self.frameset_ok = false;
                self.parse_text_element(start, TokenizerMode::Rawtext);
            }
            known::IFRAME => {
                self.frameset_ok = false;
                self.parse_text_element(start, TokenizerMode::Rawtext);
            }
            known::NOEMBED | known::NOSCRIPT => {
                self.parse_text_element(start, TokenizerMode::Rawtext);
            }
            known::SELECT => self.select_start(start),
            known::OPTGROUP | known::OPTION => {
                if self.current_is(known::OPTION) {
                    self.pop();
                }
                self.reconstruct_formatting();
                self.insert_html_element(start);
            }
            known::RB | known::RTC => self.ruby_start(start, None),
            known::RP | known::RT => self.ruby_start(start, Some(known::RTC)),
            known::MATH => self.foreign_root_start(start, Namespace::MathMl),
            known::SVG => self.foreign_root_start(start, Namespace::Svg),
            known::CAPTION
            | known::COL
            | known::COLGROUP
            | known::FRAME
            | known::HEAD
            | known::TBODY
            | known::TD
            | known::TFOOT
            | known::TH
            | known::THEAD
            | known::TR => {}
            _ => {
                self.reconstruct_formatting();
                self.insert_html_element(start);
            }
        }
    }

    /// A second `<html>` or `<body>`: its attributes fill in what the first
    /// lacks. `index` is the element's place on the stack.
    fn merge_attributes_into(&mut self, index: usize, start: Start) {
        if let Some(node) = self.stack.get(index) {
            self.doc.add_missing_attributes(node.id, start.attributes);
        }
    }

    fn body_start(&mut self, start: Start) {
        if self.stack.get(1).is_some_and(|node| node.is(known::BODY)) {
            self.frameset_ok = false;
            self.merge_attributes_into(1, start);
        }
    }

    fn frameset_start(&mut self, start: Start) {
        let Some(body) = self
            .stack
            .get(1)
            .copied()
            .filter(|node| node.is(known::BODY))
        else {
            return;
        };
        if !self.frameset_ok {
            return;
        }
        self.doc.detach(body.id);
        self.stack.truncate(1);
        self.insert_html_element(start);
        self.mode = Insertion::InFrameset;
    }

    fn form_start(&mut self, start: Start) {
        if self.form.is_some() {
            return;
        }
        self.close_p_in_button_scope();
        self.form = self.insert_html_element(start).map(|node| node.id);
    }

    /// `<li>`, `<dd>` and `<dt>` close the item they are in, but not past a
    /// special element other than `address`, `div` and `p`.
    fn list_item_start(&mut self, start: Start) {
        let name = start.name;
        self.frameset_ok = false;
        for index in (0..self.stack.len()).rev() {
            let Some(node) = self.stack.get(index).copied() else {
                break;
            };
            let same_kind = if name == known::LI {
                node.is(known::LI)
            } else {
                node.is(known::DD) || node.is(known::DT)
            };
            if same_kind {
                self.generate_implied_end_tags(Some(node.name));
                self.pop_until(node.name);
                break;
            }
            let transparent = node.is(known::ADDRESS) || node.is(known::DIV) || node.is(known::P);
            if is_special(node) && !transparent {
                break;
            }
        }
        self.close_p_in_button_scope();
        self.insert_html_element(start);
    }

    fn anchor_start(&mut self, start: Start) {
        if let Some(open_anchor) = self.formatting_element_named(known::A) {
            self.adoption_agency(known::A);
            self.remove_from_formatting(open_anchor.id);
            self.stack.retain(|node| node.id != open_anchor.id);
        }
        self.formatting_start(start);
    }

    /// Reconstruct, insert, remember: `<b>`, `<i>`, `<font>` and the rest.
    fn formatting_start(&mut self, start: Start) {
        if start.name == known::NOBR {
            self.reconstruct_formatting();
            if self.has_in_scope(Scope::Default, known::NOBR) {
                self.adoption_agency(known::NOBR);
            }
        }
        self.reconstruct_formatting();
        if let Some(node) = self.insert_html_element(start) {
            self.push_formatting(node);
        }
    }

    fn select_start(&mut self, start: Start) {
        self.reconstruct_formatting();
        if self.insert_html_element(start).is_none() {
            return;
        }
        self.frameset_ok = false;
        self.mode = match self.mode {
            Insertion::InTable
            | Insertion::InCaption
            | Insertion::InTableBody
            | Insertion::InRow
            | Insertion::InCell => Insertion::InSelectInTable,
            _ => Insertion::InSelect,
        };
    }

    /// `<rb>`, `<rt>` and friends end the ruby parts before them.
    fn ruby_start(&mut self, start: Start, except: Option<LocalName>) {
        if self.has_in_scope(Scope::Default, known::RUBY) {
            self.generate_implied_end_tags(except);
        }
        self.insert_html_element(start);
    }
}
