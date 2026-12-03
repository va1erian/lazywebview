//! Hostile input: nesting past every limit, enormous tags, input cut off at
//! every offset, and seeded garbage. None may panic, hang or break the tree.

use super::{assert_well_formed, serialize};
use crate::html::parse;
use crate::limits::{MAX_DOM_DEPTH, MAX_NODES};

fn xorshift(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

#[test]
fn nesting_far_past_the_depth_and_node_limits_stays_within_them() {
    for tag in [
        "<div>",
        "<span>",
        "<b>",
        "<table><tr><td>",
        "<p>",
        "<svg><g>",
        "<ul><li>",
    ] {
        let document = parse(&tag.repeat(MAX_NODES));
        assert_well_formed(&document);
        assert!(document.len() <= MAX_NODES);
    }
}

#[test]
fn the_node_limit_stops_the_parse_without_losing_what_came_before() {
    let document = parse(&format!("<p>first</p>{}", "<i>x".repeat(MAX_NODES)));
    assert_well_formed(&document);
    assert!(serialize(&document).starts_with("html{head{} body{p{\"first\"}"));
    assert_eq!(document.len(), MAX_NODES);
}

#[test]
fn a_tag_with_a_hundred_thousand_attributes_keeps_a_bounded_number() {
    let mut html = String::from("<p");
    for index in 0..100_000 {
        html.push_str(&format!(" a{index}=1"));
    }
    html.push_str(">x");
    let document = parse(&html);
    assert_well_formed(&document);
    let attributes = document
        .descendants(document.root())
        .filter_map(|id| document.element(id))
        .map(|element| element.attributes.len())
        .max();
    assert_eq!(attributes, Some(1024));
}

#[test]
fn many_distinct_formatting_elements_do_not_cost_quadratic_time() {
    let mut html = String::new();
    for index in 0..30_000 {
        html.push_str(&format!("<p><b id={index}>x"));
    }
    assert_well_formed(&parse(&html));
}

#[test]
fn long_runs_of_unusual_input_are_fine() {
    for piece in [
        "&",
        "&#",
        "&#x",
        "&a",
        "<!--",
        "<![CDATA[",
        "<",
        "</",
        "<a ",
        "<a b='",
        "\0",
        "\r",
    ] {
        assert_well_formed(&parse(&piece.repeat(50_000)));
    }
    let name = "a".repeat(100_000);
    assert_well_formed(&parse(&format!("&{name};&{name} <{name}>")));
}

#[test]
fn truncating_fixtures_at_every_offset_never_panics() {
    let fixtures = [
        include_str!("../../../../../corpus/micro/parse-foster-parenting.html"),
        include_str!("../../../../../corpus/micro/parse-entities-comments.html"),
        include_str!("../../../../../corpus/micro/parse-unclosed-inline.html"),
        include_str!("../../../../../corpus/micro/table-spans-valign.html"),
    ];
    for fixture in fixtures {
        for (offset, _) in fixture.char_indices() {
            assert_well_formed(&parse(&fixture[..offset]));
        }
    }
}

#[test]
fn seeded_markup_garbage_always_gives_a_well_formed_tree() {
    const PIECES: [&str; 44] = [
        "<",
        ">",
        "</",
        "/>",
        "<!--",
        "-->",
        "--!>",
        "<!",
        "<?",
        "<![CDATA[",
        "]]>",
        "<!DOCTYPE",
        "html",
        "PUBLIC",
        "\"",
        "'",
        "=",
        "&",
        "&amp",
        "&#",
        "&#x41;",
        "&copy",
        " ",
        "\n",
        "\r",
        "\0",
        "x",
        "é",
        "<table>",
        "<tr>",
        "<td>",
        "</td>",
        "</table>",
        "<b>",
        "</b>",
        "<p>",
        "<a href=x>",
        "<svg>",
        "<math>",
        "<select>",
        "<template>",
        "<form>",
        "<frameset>",
        "<body>",
    ];
    let mut state = 0x9E37_79B9_7F4A_7C15;
    for _ in 0..3000 {
        let mut html = String::new();
        for _ in 0..xorshift(&mut state) % 120 {
            let piece = PIECES[(xorshift(&mut state) % PIECES.len() as u64) as usize];
            html.push_str(piece);
        }
        assert_well_formed(&parse(&html));
    }
}

#[test]
fn seeded_random_characters_always_give_a_well_formed_tree() {
    let mut state = 0xDEAD_BEEF_CAFE_F00D;
    for _ in 0..2000 {
        let html: String = (0..xorshift(&mut state) % 300)
            .filter_map(|_| char::from_u32((xorshift(&mut state) % 0x3000) as u32))
            .collect();
        assert_well_formed(&parse(&html));
    }
}

#[test]
fn what_follows_a_page_nested_past_the_depth_limit_is_not_lost() {
    let deep = "<div>".repeat(MAX_DOM_DEPTH + 8);
    let document = parse(&format!("{deep}</p>after<b>x</b><textarea><b>y</textarea>"));
    assert_well_formed(&document);
    let dumped = serialize(&document);
    assert!(dumped.contains("\"after\""), "{dumped}");
    assert!(
        dumped.contains("\"<b>y\""),
        "text, not an element: {dumped}"
    );
    assert!(dumped.starts_with("html{head{} body{div{"));
}

#[test]
fn reopening_formatting_cannot_multiply_a_huge_attribute_without_bound() {
    let big = "a".repeat(100_000);
    let mut html = format!("<div><b data=\"{big}\">x</div>");
    html.push_str(&"<div>x</div>".repeat(2000));
    let document = parse(&html);
    assert_well_formed(&document);
    let total: usize = document
        .descendants(document.root())
        .filter_map(|id| document.element(id))
        .flat_map(|element| element.attributes.iter())
        .map(|attribute| attribute.value.len())
        .sum();
    assert!(total < 6 * 1024 * 1024, "{total} bytes of attributes");
}

#[test]
fn stale_formatting_entries_at_the_depth_limit_cost_nothing_per_token() {
    let mut html = String::from("<div>");
    for index in 0..300 {
        html.push_str(&format!("<b id={index}>"));
    }
    html.push_str("</div>");
    html.push_str(&"<div>".repeat(MAX_DOM_DEPTH + 8));
    html.push_str(&"x<span></span>".repeat(40_000));
    assert_well_formed(&parse(&html));
}

#[test]
fn tables_and_raw_text_at_the_depth_limit_stay_in_place() {
    let deep = "<div>".repeat(MAX_DOM_DEPTH - 3);
    let table = serialize(&parse(&format!(
        "{deep}<table><td>CELL</td></table><p>after"
    )));
    assert!(
        table.contains("\"CELL\"") && table.contains("\"after\""),
        "{table}"
    );
    assert!(table.starts_with("html{head{} body{div{"), "{table}");
    let script = serialize(&parse(&format!(
        "{deep}<div><div><div><script>X</script><p>y"
    )));
    assert!(script.contains("script{\"X\"}"), "{script}");
}

#[test]
fn formatting_elements_with_huge_attribute_lists_are_not_compared_pairwise() {
    let attributes: String = (0..1000).map(|index| format!(" a{index}=1")).collect();
    let html = format!("<p><b{attributes}>x").repeat(3000);
    assert_well_formed(&parse(&html));
}
