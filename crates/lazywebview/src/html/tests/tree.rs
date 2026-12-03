//! Tree construction outside tables: implied elements, `<p>`, formatting
//! elements and the adoption agency, text elements, foreign content.

use super::{body, dump};
use crate::dom::{Namespace, known};
use crate::html::parse;

#[test]
fn an_empty_document_has_html_head_and_body() {
    assert_eq!(dump(""), "html{head{} body{}}");
}

#[test]
fn newlines_are_normalized_and_a_byte_order_mark_is_dropped() {
    assert_eq!(body("a\r\nb\rc\n\r\nd"), "\"a\nb\nc\n\nd\"");
    assert_eq!(body("a&#13;b"), "\"a\rb\"");
    assert_eq!(dump("\u{feff}<p>x"), "html{head{} body{p{\"x\"}}}");
    assert_eq!(body("<pre>\r\nx</pre>"), "pre{\"x\"}");
}

#[test]
fn html_head_and_body_are_implied() {
    assert_eq!(dump("<p>x"), "html{head{} body{p{\"x\"}}}");
    assert_eq!(dump("x"), "html{head{} body{\"x\"}}");
}

#[test]
fn head_content_stays_in_the_head() {
    assert_eq!(
        dump("<title>t</title><meta><link><p>x"),
        "html{head{title{\"t\"} meta{} link{}} body{p{\"x\"}}}"
    );
}

#[test]
fn head_content_after_the_head_returns_to_it() {
    assert_eq!(
        dump("<head></head><meta><body><p>x"),
        "html{head{meta{}} body{p{\"x\"}}}"
    );
}

#[test]
fn title_holds_text_and_style_holds_raw_text() {
    assert_eq!(
        dump("<title><b>x&amp;</b></title>"),
        "html{head{title{\"<b>x&</b>\"}} body{}}"
    );
    assert_eq!(
        dump("<style>a<b{}</style>"),
        "html{head{style{\"a<b{}\"}} body{}}"
    );
}

#[test]
fn noscript_holds_raw_text_because_scripting_is_on() {
    assert_eq!(
        body("<p>a</p><noscript><p>x</noscript>"),
        "p{\"a\"} noscript{\"<p>x\"}"
    );
}

#[test]
fn text_elements_stop_at_their_own_end_tag_only() {
    assert_eq!(body("<xmp><b></xmp>y"), "xmp{\"<b>\"} \"y\"");
    assert_eq!(body("<textarea></p>&lt;</textarea>"), "textarea{\"</p><\"}");
    assert_eq!(
        body("<plaintext><b>x</plaintext>"),
        "plaintext{\"<b>x</plaintext>\"}"
    );
    assert_eq!(body("<iframe><p></iframe>"), "iframe{\"<p>\"}");
}

#[test]
fn a_line_feed_after_pre_and_textarea_is_not_content() {
    assert_eq!(body("<pre>\nx</pre>"), "pre{\"x\"}");
    assert_eq!(body("<pre>\n\nx</pre>"), "pre{\"\nx\"}");
    assert_eq!(body("<textarea>\nx</textarea>"), "textarea{\"x\"}");
    assert_eq!(body("<pre>a\nb</pre>"), "pre{\"a\nb\"}");
}

#[test]
fn a_paragraph_closes_at_the_next_block() {
    assert_eq!(body("<p>1<p>2<div>3</div>"), "p{\"1\"} p{\"2\"} div{\"3\"}");
    assert_eq!(body("<p>a<ul><li>b</ul>"), "p{\"a\"} ul{li{\"b\"}}");
}

#[test]
fn an_end_tag_without_a_start_tag_for_p_and_br_makes_one() {
    assert_eq!(body("a</br>b"), "\"a\" br{} \"b\"");
    assert_eq!(body("a</p>"), "\"a\" p{}");
}

#[test]
fn list_items_close_each_other() {
    assert_eq!(body("<ul><li>a<li>b</ul>"), "ul{li{\"a\"} li{\"b\"}}");
    assert_eq!(
        body("<dl><dt>a<dd>b<dt>c</dl>"),
        "dl{dt{\"a\"} dd{\"b\"} dt{\"c\"}}"
    );
    assert_eq!(
        body("<ul><li>a<ul><li>b</ul><li>c</ul>"),
        "ul{li{\"a\" ul{li{\"b\"}}} li{\"c\"}}"
    );
}

#[test]
fn headings_do_not_nest() {
    assert_eq!(body("<h1>a<h2>b"), "h1{\"a\"} h2{\"b\"}");
}

#[test]
fn void_elements_take_no_children() {
    assert_eq!(
        body("<br><img src=x>a<input><hr>b"),
        "br{} img{} \"a\" input{} hr{} \"b\""
    );
    assert_eq!(body("<image src=x>"), "img{}");
}

#[test]
fn formatting_elements_are_reconstructed_across_paragraphs() {
    assert_eq!(body("<p><b>x<p>y"), "p{b{\"x\"}} p{b{\"y\"}}");
    assert_eq!(body("<b><p>x</p>y"), "b{p{\"x\"} \"y\"}");
}

#[test]
fn misnested_formatting_is_repaired() {
    assert_eq!(body("<b><i>x</b>y</i>"), "b{i{\"x\"}} i{\"y\"}");
    assert_eq!(
        body("<p>1<b>2<i>3</b>4</i>5</p>"),
        "p{\"1\" b{\"2\" i{\"3\"}} i{\"4\"} \"5\"}"
    );
}

#[test]
fn the_adoption_agency_moves_a_block_out_of_a_formatting_element() {
    assert_eq!(body("<b>1<p>2</b>3</p>"), "b{\"1\"} p{b{\"2\"} \"3\"}");
    assert_eq!(body("<a>1<p>2</a>3</a>"), "a{\"1\"} p{a{\"2\"} \"3\"}");
    assert_eq!(
        body("<font color=red>a<p>b</font>c"),
        "font{\"a\"} p{font{\"b\"} \"c\"}"
    );
}

#[test]
fn an_anchor_inside_an_anchor_closes_the_first() {
    assert_eq!(body("<a href=1>x<a href=2>y"), "a{\"x\"} a{\"y\"}");
}

#[test]
fn nobr_does_not_nest() {
    assert_eq!(body("<nobr>a<nobr>b"), "nobr{\"a\"} nobr{\"b\"}");
}

#[test]
fn identical_formatting_elements_are_capped_at_three_when_reconstructing() {
    let document = parse("<p><b><b><b><b>x<p>y");
    let mut bolds = 0;
    for id in document.descendants(document.root()) {
        if document.text(id) == Some("y") {
            bolds = document
                .ancestors(id)
                .filter(|&a| document.element(a).is_some_and(|e| e.name == known::B))
                .count();
        }
    }
    assert_eq!(bolds, 3);
}

#[test]
fn a_button_closes_an_open_button() {
    assert_eq!(body("<button>a<button>b"), "button{\"a\"} button{\"b\"}");
}

#[test]
fn a_second_form_is_ignored_while_one_is_open() {
    assert_eq!(body("<form><form><p>x</form>"), "form{p{\"x\"}}");
}

#[test]
fn unknown_elements_nest_like_any_other() {
    assert_eq!(
        body("<o:p>x</o:p><v:roundrect><v:fill/>y"),
        "o:p{\"x\"} v:roundrect{v:fill{\"y\"}}"
    );
}

#[test]
fn select_collects_its_options() {
    assert_eq!(
        body("<select><option>a<option>b<optgroup><option>c</select>d"),
        "select{option{\"a\"} option{\"b\"} optgroup{option{\"c\"}}} \"d\""
    );
}

#[test]
fn other_content_stays_inside_a_select_as_in_chrome() {
    assert_eq!(
        body("<select><div>x</div><b>y</select>z"),
        "select{div{\"x\"} b{\"y\"}} b{\"z\"}"
    );
    assert_eq!(
        body("<select><p>x<p>y</select>"),
        "select{p{\"x\"} p{\"y\"}}"
    );
    assert_eq!(
        body("<select><textarea>t</textarea></select>"),
        "select{textarea{\"t\"}}"
    );
}

#[test]
fn input_and_a_second_select_close_the_select() {
    assert_eq!(
        body("<select><input><option>a</select>"),
        "select{} input{} option{\"a\"}"
    );
    assert_eq!(body("<select><select>x</select>"), "select{} \"x\"");
}

#[test]
fn a_comment_separates_the_text_around_it() {
    assert_eq!(body("a<!--x-->b"), "\"a\" \"b\"");
    assert_eq!(body("a<!--[if mso]><b>x</b><![endif]-->b"), "\"a\" \"b\"");
    assert_eq!(body("a<!-- x --><!-- y -->b<p>c"), "\"a\" \"b\" p{\"c\"}");
}

#[test]
fn character_references_are_decoded_in_text() {
    assert_eq!(
        body("&amp;&lt;&gt;&quot;&nbsp;&eacute &#233;&#xe9;"),
        "\"&<>\"\u{a0}é éé\""
    );
}

#[test]
fn white_space_between_blocks_is_kept() {
    assert_eq!(body("<p>a</p> <p>b</p>"), "p{\"a\"} \" \" p{\"b\"}");
}

#[test]
fn white_space_before_the_root_is_dropped() {
    assert_eq!(
        dump("  \n<!-- c -->\n<html> <head> </head> <body>x"),
        "html{head{\" \"} \" \" body{\"x\"}}"
    );
}

#[test]
fn nul_is_dropped_from_text_and_replaced_in_foreign_content() {
    assert_eq!(body("a\0b"), "\"ab\"");
    assert_eq!(body("<svg><desc>a\0b</desc></svg>"), "svg{desc{\"ab\"}}");
    assert_eq!(body("<svg>a\0b</svg>"), "svg{\"a\u{fffd}b\"}");
}

#[test]
fn a_second_html_or_body_tag_only_adds_missing_attributes() {
    let document = parse("<html a=1><body b=2><body b=3 c=4><html d=5 a=9>");
    let html = document.document_element();
    let body = document.html_child(known::BODY);
    let attrs = |node: Option<crate::dom::NodeId>| {
        node.and_then(|n| document.element(n))
            .map(|e| {
                e.attributes
                    .iter()
                    .map(|a| format!("{}={}", document.names.text(a.name), a.value))
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default()
    };
    assert_eq!(attrs(html), "a=1,d=5");
    assert_eq!(attrs(body), "b=2,c=4");
}

#[test]
fn the_first_of_duplicate_attributes_wins() {
    let document = parse("<p id=a id=b class=c ID=d>");
    let p = document
        .descendants(document.root())
        .find(|&n| document.element(n).is_some_and(|e| e.name == known::P));
    let element = p.and_then(|n| document.element(n));
    let values: Vec<_> = element
        .map(|e| e.attributes.iter().map(|a| a.value.as_str()).collect())
        .unwrap_or_default();
    assert_eq!(values, ["a", "c"]);
}

#[test]
fn content_after_the_end_of_the_document_lands_in_the_body() {
    assert_eq!(
        dump("<p>a</p></body></html><p>b"),
        "html{head{} body{p{\"a\"} p{\"b\"}}}"
    );
    assert_eq!(
        dump("<p>a</html>\n<style data-lw>x</style>"),
        "html{head{} body{p{\"a\n\" style{\"x\"}}}}"
    );
}

#[test]
fn framesets_replace_the_body() {
    assert_eq!(
        dump("<frameset><frame><frame></frameset>"),
        "html{head{} frameset{frame{} frame{}}}"
    );
    assert_eq!(dump("<body><frameset>"), "html{head{} body{}}");
}

#[test]
fn template_content_is_not_part_of_the_tree() {
    assert_eq!(
        body("a<template><p>x</p></template>y"),
        "\"a\" template{} \"y\""
    );
}

#[test]
fn svg_elements_keep_their_case_and_namespace() {
    let document = parse("<svg><foreignobject><div>x</div></foreignobject><circle/></svg>");
    let names: Vec<_> = document
        .descendants(document.root())
        .filter_map(|n| document.element(n))
        .map(|e| (document.names.text(e.name).to_owned(), e.namespace))
        .collect();
    assert!(names.contains(&("foreignObject".to_owned(), Namespace::Svg)));
    assert!(names.contains(&("div".to_owned(), Namespace::Html)));
    assert!(names.contains(&("circle".to_owned(), Namespace::Svg)));
}

#[test]
fn html_breaks_out_of_svg() {
    assert_eq!(body("<svg><g><p>x"), "svg{g{}} p{\"x\"}");
    assert_eq!(body("<svg><g></svg>y"), "svg{g{}} \"y\"");
    assert_eq!(body("<math><mi>x</mi></math>y"), "math{mi{\"x\"}} \"y\"");
}

#[test]
fn p_and_br_end_tags_leave_foreign_content() {
    assert_eq!(body("<svg></p>x"), "svg{} p{} \"x\"");
    assert_eq!(body("<svg><g></br>x"), "svg{g{}} br{} \"x\"");
    // Inside a MathML text integration point the tag stays where it is.
    assert_eq!(body("<math><mi></p>x"), "math{mi{p{} \"x\"}}");
}

#[test]
fn cdata_is_text_in_svg_and_a_comment_elsewhere() {
    assert_eq!(body("<svg><![CDATA[a<b]]></svg>"), "svg{\"a<b\"}");
    assert_eq!(body("<p><![CDATA[a]]>b"), "p{\"b\"}");
}

#[test]
fn nesting_deeper_than_the_limit_is_attached_beside_the_parent() {
    let html = "<div>".repeat(crate::limits::MAX_DOM_DEPTH + 100);
    let document = parse(&html);
    super::assert_well_formed(&document);
    assert!(document.len() > crate::limits::MAX_DOM_DEPTH);
}

#[test]
fn a_second_head_end_tag_is_ignored() {
    assert_eq!(
        dump("<html><head></head>\n</head>\n<body>x"),
        "html{head{} \"\n\n\" body{\"x\"}}"
    );
}
