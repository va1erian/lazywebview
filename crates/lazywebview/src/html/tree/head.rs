//! The insertion modes from "initial" to "after head", the "text" mode, and
//! the modes that follow `</body>` and the framesets.

use super::{Builder, Insertion, Open, Start, Tok, TokenizerMode};
use crate::dom::{LocalName, Namespace, known};

/// End tags that do not close `head`, `body` or `html` by themselves but
/// make the mode give up waiting: `</br>`, `</html>`, `</body>`, `</head>`.
fn closes_implied_parts(name: LocalName) -> bool {
    matches!(name, known::HEAD | known::BODY | known::HTML | known::BR)
}

impl Builder<'_> {
    /// Switches to `mode` and runs `token` through it.
    pub(super) fn reprocess(&mut self, mode: Insertion, token: Tok) {
        self.mode = mode;
        self.process(mode, token);
    }

    pub(super) fn initial(&mut self, token: Tok) {
        match token {
            Tok::Space(_) | Tok::Comment => {}
            Tok::Doctype(doctype) => {
                self.set_doctype(doctype);
                self.mode = Insertion::BeforeHtml;
            }
            token => {
                self.doc.quirks_mode = crate::dom::QuirksMode::Quirks;
                self.reprocess(Insertion::BeforeHtml, token);
            }
        }
    }

    pub(super) fn before_html(&mut self, token: Tok) {
        match token {
            Tok::Space(_) | Tok::Comment | Tok::Doctype(_) => {}
            Tok::Start(start) if start.name == known::HTML => {
                self.insert_html_element(start);
                self.mode = Insertion::BeforeHead;
            }
            Tok::End(name) if !closes_implied_parts(name) => {}
            token => {
                self.insert_implied(known::HTML);
                self.reprocess(Insertion::BeforeHead, token);
            }
        }
    }

    pub(super) fn before_head(&mut self, token: Tok) {
        match token {
            Tok::Space(_) | Tok::Doctype(_) => {}
            Tok::Comment => self.insert_comment(),
            Tok::Start(start) if start.name == known::HTML => self.in_body(Tok::Start(start)),
            Tok::Start(start) if start.name == known::HEAD => {
                self.head = self.insert_html_element(start).map(|node| node.id);
                self.mode = Insertion::InHead;
            }
            Tok::End(name) if !closes_implied_parts(name) => {}
            token => {
                self.head = self.insert_implied(known::HEAD).map(|node| node.id);
                self.reprocess(Insertion::InHead, token);
            }
        }
    }

    pub(super) fn in_head(&mut self, token: Tok) {
        match token {
            Tok::Space(text) => self.insert_text(text),
            Tok::Comment => self.insert_comment(),
            Tok::Doctype(_) => {}
            Tok::Start(start) => self.in_head_start(start),
            Tok::End(name) if name == known::HEAD => {
                self.pop();
                self.mode = Insertion::AfterHead;
            }
            Tok::End(name) if name == known::TEMPLATE => self.template_end(),
            Tok::End(name) if !closes_implied_parts(name) => {}
            token => {
                self.pop();
                self.reprocess(Insertion::AfterHead, token);
            }
        }
    }

    fn in_head_start(&mut self, start: Start) {
        match start.name {
            known::HTML => self.in_body(Tok::Start(start)),
            known::BASE | known::BASEFONT | known::BGSOUND | known::LINK | known::META => {
                self.insert_void_element(start);
            }
            known::TITLE => self.parse_text_element(start, TokenizerMode::Rcdata),
            // Scripting is on in the reference, so `noscript` holds text.
            known::NOSCRIPT | known::NOFRAMES | known::STYLE | known::SCRIPT => {
                self.parse_text_element(start, TokenizerMode::Rawtext);
            }
            known::TEMPLATE => self.template_start(start),
            known::HEAD => {}
            _ => {
                self.pop();
                self.reprocess(Insertion::AfterHead, Tok::Start(start));
            }
        }
    }

    fn template_start(&mut self, start: Start) {
        if self.insert_html_element(start).is_some() {
            self.push_marker();
            self.frameset_ok = false;
            self.mode = Insertion::InBody;
        }
    }

    /// `</template>`: the element goes, with the content Chrome would keep
    /// in a fragment where the dump cannot see it.
    pub(super) fn template_end(&mut self) {
        let Some(index) = self.stack.iter().rposition(|node| node.is(known::TEMPLATE)) else {
            return;
        };
        self.generate_implied_end_tags(None);
        let template = self.stack.get(index).map(|node| node.id);
        self.pop_until(known::TEMPLATE);
        self.clear_formatting_to_marker();
        if let Some(template) = template {
            while let Some(child) = self.doc.first_child(template) {
                self.doc.detach(child);
            }
        }
        self.reset_insertion_mode();
    }

    pub(super) fn after_head(&mut self, token: Tok) {
        match token {
            Tok::Space(text) => self.insert_text(text),
            Tok::Comment => self.insert_comment(),
            Tok::Doctype(_) => {}
            Tok::Start(start) => self.after_head_start(start),
            Tok::End(name) if name == known::TEMPLATE => self.template_end(),
            Tok::End(name) if name == known::HEAD || !closes_implied_parts(name) => {}
            token => {
                self.insert_implied(known::BODY);
                self.reprocess(Insertion::InBody, token);
            }
        }
    }

    fn after_head_start(&mut self, start: Start) {
        match start.name {
            known::HTML => self.in_body(Tok::Start(start)),
            known::BODY => {
                self.insert_html_element(start);
                self.frameset_ok = false;
                self.mode = Insertion::InBody;
            }
            known::FRAMESET => {
                self.insert_html_element(start);
                self.mode = Insertion::InFrameset;
            }
            known::BASE
            | known::BASEFONT
            | known::BGSOUND
            | known::LINK
            | known::META
            | known::NOFRAMES
            | known::SCRIPT
            | known::STYLE
            | known::TEMPLATE
            | known::TITLE => self.in_head_as_after_head(start),
            known::HEAD => {}
            _ => {
                self.insert_implied(known::BODY);
                self.reprocess(Insertion::InBody, Tok::Start(start));
            }
        }
    }

    /// Head content after `</head>` goes into the head, which is put back on
    /// the stack for the duration.
    fn in_head_as_after_head(&mut self, start: Start) {
        let Some(head) = self.head else {
            return;
        };
        let node = Open {
            id: head,
            name: known::HEAD,
            namespace: Namespace::Html,
            depth: self.stack.len(),
        };
        self.stack.push(node);
        self.in_head(Tok::Start(start));
        self.stack.retain(|open| open.id != head);
    }

    pub(super) fn text(&mut self, token: Tok) {
        match token {
            Tok::Space(text) | Tok::Text(text) => self.insert_text(text),
            Tok::Eof => {
                self.pop();
                self.reprocess(self.original_mode, Tok::Eof);
            }
            Tok::End(_) => {
                self.pop();
                self.mode = self.original_mode;
            }
            Tok::Comment | Tok::Doctype(_) | Tok::Start(_) => {}
        }
    }

    pub(super) fn after_body(&mut self, token: Tok) {
        match token {
            Tok::Space(_) => self.in_body(token),
            Tok::Comment | Tok::Doctype(_) | Tok::Eof => {}
            Tok::Start(start) if start.name == known::HTML => self.in_body(Tok::Start(start)),
            Tok::End(name) if name == known::HTML => self.mode = Insertion::AfterAfterBody,
            token => self.reprocess(Insertion::InBody, token),
        }
    }

    pub(super) fn after_after_body(&mut self, token: Tok) {
        match token {
            Tok::Space(_) => self.in_body(token),
            Tok::Comment | Tok::Doctype(_) | Tok::Eof => {}
            Tok::Start(start) if start.name == known::HTML => self.in_body(Tok::Start(start)),
            token => self.reprocess(Insertion::InBody, token),
        }
    }

    pub(super) fn in_frameset(&mut self, token: Tok) {
        match token {
            Tok::Space(text) => self.insert_text(text),
            Tok::Comment => self.insert_comment(),
            Tok::Start(start) => match start.name {
                known::HTML => self.in_body(Tok::Start(start)),
                known::FRAMESET => {
                    self.insert_html_element(start);
                }
                known::FRAME => self.insert_void_element(start),
                known::NOFRAMES => self.in_head(Tok::Start(start)),
                _ => {}
            },
            Tok::End(name) if name == known::FRAMESET && self.stack.len() > 1 => {
                self.pop();
                if !self.current_is(known::FRAMESET) {
                    self.mode = Insertion::AfterFrameset;
                }
            }
            _ => {}
        }
    }

    pub(super) fn after_frameset(&mut self, token: Tok) {
        match token {
            Tok::Space(text) => self.insert_text(text),
            Tok::Comment => self.insert_comment(),
            Tok::Start(start) => match start.name {
                known::HTML => self.in_body(Tok::Start(start)),
                known::NOFRAMES => self.in_head(Tok::Start(start)),
                _ => {}
            },
            Tok::End(name) if name == known::HTML => self.mode = Insertion::AfterAfterFrameset,
            _ => {}
        }
    }

    pub(super) fn after_after_frameset(&mut self, token: Tok) {
        match token {
            Tok::Space(_) => self.in_body(token),
            Tok::Start(start) => match start.name {
                known::HTML => self.in_body(Tok::Start(start)),
                known::NOFRAMES => self.in_head(Tok::Start(start)),
                _ => {}
            },
            _ => {}
        }
    }

    /// "Reset the insertion mode appropriately": after a table or select
    /// closes, the mode follows from what is now open.
    pub(super) fn reset_insertion_mode(&mut self) {
        for (index, node) in self.stack.iter().enumerate().rev() {
            let last = index == 0;
            let mode = match node.name {
                _ if node.namespace != Namespace::Html => None,
                known::SELECT => Some(self.select_mode(index)),
                known::TD | known::TH if !last => Some(Insertion::InCell),
                known::TR => Some(Insertion::InRow),
                known::TBODY | known::THEAD | known::TFOOT => Some(Insertion::InTableBody),
                known::CAPTION => Some(Insertion::InCaption),
                known::COLGROUP => Some(Insertion::InColumnGroup),
                known::TABLE => Some(Insertion::InTable),
                known::TEMPLATE | known::BODY => Some(Insertion::InBody),
                known::HEAD if !last => Some(Insertion::InHead),
                known::FRAMESET => Some(Insertion::InFrameset),
                known::HTML if self.head.is_none() => Some(Insertion::BeforeHead),
                known::HTML => Some(Insertion::AfterHead),
                _ => None,
            };
            if let Some(mode) = mode {
                self.mode = mode;
                return;
            }
            if last {
                self.mode = Insertion::InBody;
            }
        }
    }

    /// A `select` is "in select in table" when a table encloses it.
    fn select_mode(&self, select_index: usize) -> Insertion {
        for ancestor in self.stack.iter().take(select_index).rev() {
            if ancestor.is(known::TEMPLATE) {
                break;
            }
            if ancestor.is(known::TABLE) {
                return Insertion::InSelectInTable;
            }
        }
        Insertion::InSelect
    }
}
