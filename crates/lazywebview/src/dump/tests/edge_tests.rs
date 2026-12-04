//! Which elements report used margins and paddings: those Chrome lays out as
//! a `LayoutBox`. Expectations are Chrome's for `block-float-held-percent-edge`.

use super::super::{Node, Value, build_for_test};
use super::{find, style_value};

fn edge(tag: &str, key: &str) -> Option<Value> {
    let html = format!(
        "<body style=\"margin:0\"><div style=\"width:300px\">\
         <{tag} style=\"padding-left:10%;margin-right:5%\">ab</{tag}></div>"
    );
    let dump = build_for_test(&html);
    let element: &Node = find(dump.root.as_ref()?, tag)?;
    style_value(element, key).cloned()
}

fn keyword(word: &str) -> Option<Value> {
    Some(Value::Keyword(word.to_owned()))
}

#[test]
fn an_inline_box_reports_its_percentages_not_the_used_pixels() {
    assert_eq!(edge("span", "padding-left"), keyword("10%"));
    assert_eq!(edge("span", "margin-right"), keyword("5%"));
}

#[test]
fn a_block_and_an_inline_image_report_used_pixels() {
    assert_eq!(edge("p", "padding-left"), Some(Value::Px(30.0)));
    assert_eq!(edge("img", "margin-right"), Some(Value::Px(15.0)));
}
