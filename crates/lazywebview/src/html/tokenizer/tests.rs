//! Tokenizer states, one behaviour per test. The input is what the tree
//! builder sees: newlines already normalised.

use super::{Mode, Tokenizer};
use crate::html::token::{DoctypeToken, Tag, Token};

fn tokens_with(input: &str, setup: impl FnOnce(&mut Tokenizer)) -> Vec<Token> {
    let mut tokenizer = Tokenizer::new(input);
    setup(&mut tokenizer);
    let mut out = Vec::new();
    loop {
        let token = tokenizer.next_token();
        let done = token == Token::Eof;
        out.push(token);
        if done {
            return out;
        }
    }
}

fn tokens(input: &str) -> Vec<Token> {
    tokens_with(input, |_| {})
}

fn text(content: &str) -> Token {
    Token::Characters(content.to_owned())
}

fn start(name: &str, attributes: &[(&str, &str)]) -> Token {
    Token::StartTag(tag(name, attributes, false))
}

fn tag(name: &str, attributes: &[(&str, &str)], self_closing: bool) -> Tag {
    Tag {
        name: name.to_owned(),
        attributes: attributes
            .iter()
            .map(|(name, value)| crate::html::token::RawAttribute {
                name: (*name).to_owned(),
                value: (*value).to_owned(),
            })
            .collect(),
        self_closing,
    }
}

fn end(name: &str) -> Token {
    Token::EndTag(tag(name, &[], false))
}

#[test]
fn text_and_tags_alternate() {
    assert_eq!(
        tokens("a<b>c</b>d"),
        [
            text("a"),
            start("b", &[]),
            text("c"),
            end("b"),
            text("d"),
            Token::Eof
        ]
    );
}

#[test]
fn tag_and_attribute_names_are_lower_cased_values_are_not() {
    assert_eq!(
        tokens("<DIV CLASS=A Id='B'>"),
        [start("div", &[("class", "A"), ("id", "B")]), Token::Eof]
    );
}

#[test]
fn attributes_come_in_every_quoting_form() {
    assert_eq!(
        tokens("<a b=\"1 2\" c='3 4' d=5 e f= g>"),
        [
            start(
                "a",
                &[
                    ("b", "1 2"),
                    ("c", "3 4"),
                    ("d", "5"),
                    ("e", ""),
                    ("f", "g")
                ]
            ),
            Token::Eof
        ]
    );
    assert_eq!(
        tokens("<a b=\"1\"c=\"2\"/>"),
        [
            Token::StartTag(tag("a", &[("b", "1"), ("c", "2")], true)),
            Token::Eof
        ]
    );
}

#[test]
fn unusual_characters_in_attribute_names_and_unquoted_values_are_kept() {
    assert_eq!(
        tokens("<a =b c\"d='e' f=g\"h`i<j=k>"),
        [
            start("a", &[("=b", ""), ("c\"d", "e"), ("f", "g\"h`i<j=k")]),
            Token::Eof
        ]
    );
}

#[test]
fn duplicate_attributes_keep_the_first_and_discard_the_later_value() {
    assert_eq!(
        tokens("<a x=1 y=2 X=3 x>"),
        [start("a", &[("x", "1"), ("y", "2")]), Token::Eof]
    );
}

#[test]
fn self_closing_is_noted_and_a_stray_slash_is_not() {
    assert_eq!(
        tokens("<br/><a / b>"),
        [
            Token::StartTag(tag("br", &[], true)),
            start("a", &[("b", "")]),
            Token::Eof
        ]
    );
}

#[test]
fn a_less_than_sign_that_starts_no_tag_is_text() {
    assert_eq!(
        tokens("a < b <3 </ >c"),
        [text("a < b <3 "), Token::Comment, text("c"), Token::Eof]
    );
    assert_eq!(tokens("a<"), [text("a<"), Token::Eof]);
    assert_eq!(tokens("a</"), [text("a</"), Token::Eof]);
}

#[test]
fn a_tag_cut_off_by_the_end_of_input_is_dropped() {
    for input in ["<a", "<a b", "<a b=", "<a b='c", "<a b=c", "</a", "<a /"] {
        assert_eq!(tokens(input), [Token::Eof], "{input}");
    }
    assert_eq!(tokens("x<a b='c"), [text("x"), Token::Eof]);
}

#[test]
fn comments_end_where_the_spec_says() {
    for input in [
        "<!-- a -->",
        "<!---->",
        "<!-->",
        "<!--->",
        "<!-- a --!>",
        "<!-- a --->",
        "<!--[if mso]><b>x</b><![endif]-->",
        "<!-- <!-- nested --> ",
    ] {
        let found = tokens(input);
        assert_eq!(found[0], Token::Comment, "{input}");
    }
    assert_eq!(
        tokens("<!-- a --> b"),
        [Token::Comment, text(" b"), Token::Eof]
    );
    assert_eq!(
        tokens("<!-- a -- > b -->c"),
        [Token::Comment, text("c"), Token::Eof]
    );
}

#[test]
fn an_unterminated_comment_runs_to_the_end() {
    assert_eq!(tokens("<!-- a"), [Token::Comment, Token::Eof]);
    assert_eq!(tokens("<!--"), [Token::Comment, Token::Eof]);
    assert_eq!(tokens("<!-- a -"), [Token::Comment, Token::Eof]);
}

#[test]
fn bogus_comments() {
    assert_eq!(
        tokens("<?xml version=1?>x"),
        [Token::Comment, text("x"), Token::Eof]
    );
    assert_eq!(tokens("<!foo>x"), [Token::Comment, text("x"), Token::Eof]);
    assert_eq!(tokens("</ a>x"), [Token::Comment, text("x"), Token::Eof]);
    assert_eq!(tokens("<!"), [Token::Comment, Token::Eof]);
}

#[test]
fn an_empty_end_tag_is_dropped() {
    assert_eq!(tokens("a</>b"), [text("ab"), Token::Eof]);
}

#[test]
fn doctypes() {
    let doctype = |name: &str, public: Option<&str>, system: Option<&str>, quirks: bool| {
        Token::Doctype(DoctypeToken {
            name: Some(name.to_owned()),
            public_id: public.map(str::to_owned),
            system_id: system.map(str::to_owned),
            force_quirks: quirks,
        })
    };
    assert_eq!(
        tokens("<!DOCTYPE html>")[0],
        doctype("html", None, None, false)
    );
    assert_eq!(
        tokens("<!doctype HTML>")[0],
        doctype("html", None, None, false)
    );
    assert_eq!(
        tokens("<!DOCTYPE html PUBLIC \"-//W3C//DTD X//EN\" 'u'>")[0],
        doctype("html", Some("-//W3C//DTD X//EN"), Some("u"), false)
    );
    assert_eq!(
        tokens("<!DOCTYPE html SYSTEM \"about:legacy-compat\">")[0],
        doctype("html", None, Some("about:legacy-compat"), false)
    );
    assert_eq!(
        tokens("<!DOCTYPE html PUBLIC\"p\"\"s\">")[0],
        doctype("html", Some("p"), Some("s"), false)
    );
    assert_eq!(
        tokens("<!DOCTYPE html bogus>")[0],
        doctype("html", None, None, true)
    );
    assert_eq!(
        tokens("<!DOCTYPE html PUBLIC 'p'")[0],
        doctype("html", Some("p"), None, true)
    );
    assert_eq!(
        tokens("<!DOCTYPE>")[0],
        Token::Doctype(DoctypeToken {
            force_quirks: true,
            ..DoctypeToken::default()
        })
    );
}

#[test]
fn named_character_references() {
    assert_eq!(
        tokens("&amp;&lt;&gt;&quot;&apos;"),
        [text("&<>\"'"), Token::Eof]
    );
    assert_eq!(
        tokens("&nbsp;&copy;&hellip;&rarr;&check;"),
        [text("\u{a0}©…→✓"), Token::Eof]
    );
    assert_eq!(
        tokens("&NotEqualTilde;"),
        [text("\u{2242}\u{338}"), Token::Eof]
    );
}

#[test]
fn legacy_references_work_without_a_semicolon_and_the_longest_name_wins() {
    assert_eq!(tokens("&copy 2024"), [text("© 2024"), Token::Eof]);
    assert_eq!(tokens("&notit;"), [text("¬it;"), Token::Eof]);
    assert_eq!(tokens("&notin;"), [text("\u{2209}"), Token::Eof]);
    assert_eq!(tokens("&ampx"), [text("&x"), Token::Eof]);
}

#[test]
fn modern_references_need_their_semicolon() {
    assert_eq!(
        tokens("&hellip &check"),
        [text("&hellip &check"), Token::Eof]
    );
}

#[test]
fn unknown_references_stay_as_written() {
    assert_eq!(
        tokens("&unknown; &; & &#; &#x; &#xZ"),
        [text("&unknown; &; & &#; &#x; &#xZ"), Token::Eof]
    );
}

#[test]
fn legacy_references_in_attribute_values_are_left_alone_before_equals_or_letters() {
    assert_eq!(
        tokens("<a href='?a=1&copy=2&amp;b&copy;c&copyz'>"),
        [start("a", &[("href", "?a=1&copy=2&b©c&copyz")]), Token::Eof]
    );
    assert_eq!(
        tokens("<a b=&copy>"),
        [start("a", &[("b", "©")]), Token::Eof]
    );
}

#[test]
fn numeric_references() {
    assert_eq!(
        tokens("&#65;&#x41;&#X41;&#0065"),
        [text("AAAA"), Token::Eof]
    );
    assert_eq!(tokens("&#128512;&#x1F600;"), [text("😀😀"), Token::Eof]);
}

#[test]
fn numeric_references_that_are_not_characters_become_the_replacement_character() {
    assert_eq!(
        tokens("&#0;&#xD800;&#xDFFF;&#x110000;&#99999999999999999999;"),
        [text("\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}"), Token::Eof]
    );
}

#[test]
fn windows_1252_numeric_references_are_mapped() {
    assert_eq!(
        tokens("&#128;&#146;&#153;&#159;"),
        [text("€’™Ÿ"), Token::Eof]
    );
    assert_eq!(tokens("&#129;"), [text("\u{81}"), Token::Eof]);
}

#[test]
fn rcdata_ends_only_at_its_own_end_tag_and_decodes_references() {
    let found = tokens_with("a<b>&amp;</title >c", |t| {
        t.last_start_tag = "title".into();
        t.set_mode(Mode::Rcdata);
    });
    assert_eq!(found, [text("a<b>&"), end("title"), text("c"), Token::Eof]);
}

#[test]
fn rawtext_does_not_decode_references_and_ignores_other_end_tags() {
    let found = tokens_with("a</p>&amp;</styl></STYLE>", |t| {
        t.last_start_tag = "style".into();
        t.set_mode(Mode::Rawtext);
    });
    assert_eq!(found, [text("a</p>&amp;</styl>"), end("style"), Token::Eof]);
}

#[test]
fn an_end_tag_in_raw_text_may_carry_attributes_and_a_slash() {
    let found = tokens_with("x</style foo=bar>y", |t| {
        t.last_start_tag = "style".into();
        t.set_mode(Mode::Rawtext);
    });
    let closing = Token::EndTag(tag("style", &[("foo", "bar")], false));
    assert_eq!(found, [text("x"), closing, text("y"), Token::Eof]);
}

#[test]
fn plaintext_runs_to_the_end_and_replaces_nul() {
    let found = tokens_with("<b>a\0</plaintext>", |t| t.set_mode(Mode::Plaintext));
    assert_eq!(found, [text("<b>a\u{fffd}</plaintext>"), Token::Eof]);
}

#[test]
fn nul_is_replaced_in_names_and_values_and_kept_in_data() {
    assert_eq!(tokens("a\0b"), [text("a\0b"), Token::Eof]);
    assert_eq!(
        tokens("<a\0 b\0=c\0>"),
        [
            start("a\u{fffd}", &[("b\u{fffd}", "c\u{fffd}")]),
            Token::Eof
        ]
    );
}

#[test]
fn cdata_sections_need_foreign_content() {
    let found = tokens_with("<![CDATA[a]b]]c]]>d", |t| t.set_allow_cdata(true));
    assert_eq!(found, [text("a]b]]cd"), Token::Eof]);
    assert_eq!(
        tokens("<![CDATA[a]]>d"),
        [Token::Comment, text("d"), Token::Eof]
    );
}

#[test]
fn non_ascii_text_and_names_pass_through() {
    assert_eq!(
        tokens("é<x-é é='é'>€<é>"),
        [
            text("é"),
            start("x-é", &[("é", "é")]),
            text("€<é>"),
            Token::Eof
        ]
    );
}

#[test]
fn the_end_of_input_repeats() {
    let mut tokenizer = Tokenizer::new("");
    for _ in 0..3 {
        assert_eq!(tokenizer.next_token(), Token::Eof);
    }
}
