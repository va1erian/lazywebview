//! The table insertion modes, which mail leans on: implied sections and
//! rows, foster parenting, and tables nested inside cells.

use super::{body, dump};

#[test]
fn rows_and_sections_are_implied() {
    assert_eq!(
        body("<table><tr><td>a</td></tr></table>"),
        "table{tbody{tr{td{\"a\"}}}}"
    );
    assert_eq!(
        body("<table><td>a<td>b"),
        "table{tbody{tr{td{\"a\"} td{\"b\"}}}}"
    );
    assert_eq!(body("<table><th>a"), "table{tbody{tr{th{\"a\"}}}}");
}

#[test]
fn explicit_sections_are_kept_in_order() {
    assert_eq!(
        body("<table><thead><tr><td>h<tbody><tr><td>b<tfoot><tr><td>f</table>"),
        "table{thead{tr{td{\"h\"}}} tbody{tr{td{\"b\"}}} tfoot{tr{td{\"f\"}}}}"
    );
}

#[test]
fn cells_and_rows_close_each_other() {
    assert_eq!(
        body("<table><tr><td>a<td>b<tr><td>c</table>"),
        "table{tbody{tr{td{\"a\"} td{\"b\"}} tr{td{\"c\"}}}}"
    );
}

#[test]
fn text_and_elements_in_a_table_are_foster_parented_before_it() {
    assert_eq!(
        body("<table><tr><td>c</td></tr>stray<div>d</div></table>"),
        "\"stray\" div{\"d\"} table{tbody{tr{td{\"c\"}}}}"
    );
    assert_eq!(
        body("<table>x<tr><td>y</table>"),
        "\"x\" table{tbody{tr{td{\"y\"}}}}"
    );
}

#[test]
fn a_formatting_element_in_a_table_is_foster_parented_and_a_cell_shields_it() {
    assert_eq!(
        body("<table><b>x<tr><td>y</table>"),
        "b{\"x\"} table{tbody{tr{td{\"y\"}}}}"
    );
}

#[test]
fn white_space_inside_a_table_stays_where_it_is() {
    assert_eq!(
        body("<table> <tr> <td>a</td> </tr> </table>"),
        "table{\" \" tbody{tr{\" \" td{\"a\"} \" \"} \" \"}}"
    );
}

#[test]
fn tables_nest_in_cells() {
    assert_eq!(
        body("<table><tr><td><table><tr><td>x</td></tr></table></td></tr></table>"),
        "table{tbody{tr{td{table{tbody{tr{td{\"x\"}}}}}}}}"
    );
}

#[test]
fn deeply_nested_tables_are_built_without_losing_cells() {
    let depth = 40;
    let mut html = String::new();
    for _ in 0..depth {
        html.push_str("<table><tr><td>");
    }
    html.push('x');
    for _ in 0..depth {
        html.push_str("</td></tr></table>");
    }
    let tables = dump(&html).matches("table{").count();
    assert_eq!(tables, depth);
}

#[test]
fn a_table_inside_a_paragraph_closes_it_in_standards_mode_only() {
    assert_eq!(
        body("<!doctype html><p>a<table><tr><td>b</table>"),
        "p{\"a\"} table{tbody{tr{td{\"b\"}}}}"
    );
    assert_eq!(
        body("<p>a<table><tr><td>b</table>"),
        "p{\"a\" table{tbody{tr{td{\"b\"}}}}}"
    );
}

#[test]
fn caption_and_column_groups() {
    assert_eq!(
        body("<table><caption>c<colgroup><col><col><tr><td>x</table>"),
        "table{caption{\"c\"} colgroup{col{} col{}} tbody{tr{td{\"x\"}}}}"
    );
    assert_eq!(
        body("<table><col><tr><td>x"),
        "table{colgroup{col{}} tbody{tr{td{\"x\"}}}}"
    );
}

#[test]
fn stray_table_tags_are_ignored() {
    assert_eq!(body("<td>a</td><tr>b</tr>"), "\"ab\"");
    assert_eq!(
        body("<table><tr><td>a</tr></td></table>"),
        "table{tbody{tr{td{\"a\"}}}}"
    );
    assert_eq!(
        body("<table><tr><td>a</div></table>"),
        "table{tbody{tr{td{\"a\"}}}}"
    );
}

#[test]
fn a_nested_table_start_closes_the_open_table() {
    assert_eq!(
        body("<table><table><tr><td>x"),
        "table{} table{tbody{tr{td{\"x\"}}}}"
    );
}

#[test]
fn hidden_inputs_and_forms_stay_in_the_table() {
    assert_eq!(
        body("<table><input type=hidden><form><tr><td>x</table>"),
        "table{input{} form{} tbody{tr{td{\"x\"}}}}"
    );
    assert_eq!(
        body("<table><input><tr><td>x</table>"),
        "input{} table{tbody{tr{td{\"x\"}}}}"
    );
}

#[test]
fn a_select_in_a_cell_closes_with_its_cell() {
    assert_eq!(
        body("<table><tr><td><select><option>a<td>b</table>"),
        "table{tbody{tr{td{select{option{\"a\"}}} td{\"b\"}}}}"
    );
}

#[test]
fn a_cell_closes_formatting_started_inside_it() {
    assert_eq!(
        body("<table><tr><td><b>a<td>b</table>"),
        "table{tbody{tr{td{b{\"a\"}} td{\"b\"}}}}"
    );
}

#[test]
fn scripts_and_styles_in_a_table_stay_in_it() {
    assert_eq!(
        body("<table><style>a{}</style><tr><td>x"),
        "table{style{\"a{}\"} tbody{tr{td{\"x\"}}}}"
    );
}
