//! Element and attribute names, interned per document.
//!
//! A [`LocalName`] is a `u32`: the names the engine itself looks at (HTML's
//! tags, the presentational attributes mail uses) are constants in
//! [`known`], fixed at compile time, so the tree builder and the style code
//! `match` on them; any other name a page uses is interned when the document
//! first sees it. Comparing two names is comparing two integers.

use std::collections::HashMap;

/// An interned element or attribute name (lower-case for HTML; SVG keeps
/// its case, e.g. `foreignObject`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LocalName(pub u32);

macro_rules! known_names {
    ($($konst:ident = $text:literal,)*) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[repr(u32)]
        enum Index { $($konst,)* }

        /// The names known at compile time, one constant each.
        pub mod known {
            use super::{Index, LocalName};
            $(pub const $konst: LocalName = LocalName(Index::$konst as u32);)*
        }

        /// The text of every [`known`] name, sorted, so lookup is a binary
        /// search (a test checks the order).
        const KNOWN: &[&str] = &[$($text,)*];
    };
}

known_names! {
    A = "a",
    ABBR = "abbr",
    ADDRESS = "address",
    ALIGN = "align",
    ALT = "alt",
    ANNOTATION_XML = "annotation-xml",
    APPLET = "applet",
    AREA = "area",
    ARTICLE = "article",
    ASIDE = "aside",
    AUDIO = "audio",
    B = "b",
    BACKGROUND = "background",
    BASE = "base",
    BASEFONT = "basefont",
    BDI = "bdi",
    BDO = "bdo",
    BGCOLOR = "bgcolor",
    BGSOUND = "bgsound",
    BIG = "big",
    BLINK = "blink",
    BLOCKQUOTE = "blockquote",
    BODY = "body",
    BORDER = "border",
    BR = "br",
    BUTTON = "button",
    CANVAS = "canvas",
    CAPTION = "caption",
    CELLPADDING = "cellpadding",
    CELLSPACING = "cellspacing",
    CENTER = "center",
    CHARSET = "charset",
    CITE = "cite",
    CLASS = "class",
    CODE = "code",
    COL = "col",
    COLGROUP = "colgroup",
    COLOR = "color",
    COLS = "cols",
    COLSPAN = "colspan",
    CONTENT = "content",
    DATA = "data",
    DATA_LW = "data-lw",
    DATALIST = "datalist",
    DD = "dd",
    DEL = "del",
    DESC = "desc",
    DETAILS = "details",
    DFN = "dfn",
    DIALOG = "dialog",
    DIR = "dir",
    DIV = "div",
    DL = "dl",
    DT = "dt",
    EM = "em",
    EMBED = "embed",
    FACE = "face",
    FIELDSET = "fieldset",
    FIGCAPTION = "figcaption",
    FIGURE = "figure",
    FONT = "font",
    FOOTER = "footer",
    FOREIGNOBJECT = "foreignObject",
    FORM = "form",
    FRAME = "frame",
    FRAMESET = "frameset",
    H1 = "h1",
    H2 = "h2",
    H3 = "h3",
    H4 = "h4",
    H5 = "h5",
    H6 = "h6",
    HEAD = "head",
    HEADER = "header",
    HEIGHT = "height",
    HGROUP = "hgroup",
    HIDDEN = "hidden",
    HR = "hr",
    HREF = "href",
    HSPACE = "hspace",
    HTML = "html",
    HTTP_EQUIV = "http-equiv",
    I = "i",
    ID = "id",
    IFRAME = "iframe",
    IMAGE = "image",
    IMG = "img",
    INPUT = "input",
    INS = "ins",
    KBD = "kbd",
    KEYGEN = "keygen",
    LABEL = "label",
    LANG = "lang",
    LEGEND = "legend",
    LI = "li",
    LINK = "link",
    LISTING = "listing",
    MAIN = "main",
    MALIGNMARK = "malignmark",
    MAP = "map",
    MARK = "mark",
    MARQUEE = "marquee",
    MATH = "math",
    MEDIA = "media",
    MENU = "menu",
    META = "meta",
    METER = "meter",
    MGLYPH = "mglyph",
    MI = "mi",
    MN = "mn",
    MO = "mo",
    MS = "ms",
    MTEXT = "mtext",
    NAME = "name",
    NAV = "nav",
    NOBR = "nobr",
    NOEMBED = "noembed",
    NOFRAMES = "noframes",
    NOSCRIPT = "noscript",
    NOWRAP = "nowrap",
    OBJECT = "object",
    OL = "ol",
    OPTGROUP = "optgroup",
    OPTION = "option",
    OUTPUT = "output",
    P = "p",
    PARAM = "param",
    PICTURE = "picture",
    PLAINTEXT = "plaintext",
    PRE = "pre",
    PROGRESS = "progress",
    Q = "q",
    RB = "rb",
    REL = "rel",
    REVERSED = "reversed",
    ROWS = "rows",
    ROWSPAN = "rowspan",
    RP = "rp",
    RT = "rt",
    RTC = "rtc",
    RUBY = "ruby",
    RULES = "rules",
    S = "s",
    SAMP = "samp",
    SCRIPT = "script",
    SEARCH = "search",
    SECTION = "section",
    SELECT = "select",
    SIZE = "size",
    SLOT = "slot",
    SMALL = "small",
    SOURCE = "source",
    SPAN = "span",
    SRC = "src",
    START = "start",
    STRIKE = "strike",
    STRONG = "strong",
    STYLE = "style",
    SUB = "sub",
    SUMMARY = "summary",
    SUP = "sup",
    SVG = "svg",
    TABLE = "table",
    TBODY = "tbody",
    TD = "td",
    TEMPLATE = "template",
    TEXT = "text",
    TEXTAREA = "textarea",
    TFOOT = "tfoot",
    TH = "th",
    THEAD = "thead",
    TIME = "time",
    TITLE = "title",
    TR = "tr",
    TRACK = "track",
    TT = "tt",
    TYPE = "type",
    U = "u",
    UL = "ul",
    VALIGN = "valign",
    VALUE = "value",
    VAR = "var",
    VIDEO = "video",
    VSPACE = "vspace",
    WBR = "wbr",
    WIDTH = "width",
    XMP = "xmp",
}

/// The names one document uses beyond [`known`].
#[derive(Debug, Default)]
pub struct Names {
    extra: Vec<Box<str>>,
    index: HashMap<Box<str>, u32>,
}

impl Names {
    /// The name for `text`, interning it on first sight. `text` is taken as
    /// is: the HTML tokenizer has already lower-cased what HTML lower-cases.
    pub fn intern(&mut self, text: &str) -> LocalName {
        if let Some(name) = self.lookup(text) {
            return name;
        }
        let id = u32::try_from(KNOWN.len() + self.extra.len()).unwrap_or(u32::MAX);
        self.extra.push(text.into());
        self.index.insert(text.into(), id);
        LocalName(id)
    }

    /// The name for `text` if this document has seen it (or it is known),
    /// without interning: what a selector's type or attribute name resolves
    /// to. `None` means no element in the document can match it.
    pub fn lookup(&self, text: &str) -> Option<LocalName> {
        if let Ok(found) = KNOWN.binary_search(&text) {
            return u32::try_from(found).ok().map(LocalName);
        }
        self.index.get(text).copied().map(LocalName)
    }

    /// The text of `name`; empty for a name no document interned.
    pub fn text(&self, name: LocalName) -> &str {
        let index = name.0 as usize;
        match KNOWN.get(index) {
            Some(text) => text,
            None => self.extra.get(index - KNOWN.len()).map_or("", |text| text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_names_are_sorted_and_unique() {
        assert!(KNOWN.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn known_names_resolve_to_their_constants() {
        let names = Names::default();
        assert_eq!(names.lookup("table"), Some(known::TABLE));
        assert_eq!(names.lookup("data-lw"), Some(known::DATA_LW));
        assert_eq!(names.text(known::TD), "td");
        assert_eq!(names.text(known::A), "a");
    }

    #[test]
    fn unknown_names_are_interned_once() {
        let mut names = Names::default();
        assert_eq!(names.lookup("o:p"), None);
        let first = names.intern("o:p");
        assert_eq!(names.intern("o:p"), first);
        assert_eq!(names.lookup("o:p"), Some(first));
        assert_eq!(names.text(first), "o:p");
        assert_ne!(names.intern("foreignObject"), first);
    }

    #[test]
    fn a_name_from_nowhere_has_empty_text() {
        assert_eq!(Names::default().text(LocalName(u32::MAX)), "");
    }
}
