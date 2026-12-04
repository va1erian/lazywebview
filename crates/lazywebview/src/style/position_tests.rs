//! Positioned boxes' and `text-overflow`'s computed values.

use super::computed::{LengthAuto, LengthPercentage};
use super::test_dom::{TestDom, style_of};
use super::*;

fn px(px: f32) -> LengthAuto {
    LengthAuto::Length(LengthPercentage::px(px))
}

#[test]
fn insets_z_index_text_overflow_and_empty_cells_compute() {
    let mut dom = TestDom::new();
    let body = dom.body;
    let outer = dom.add(
        body,
        "div",
        &[(
            "style",
            "position: absolute; inset: 1px 10% auto -4px; z-index: 3; \
             text-overflow: ellipsis; empty-cells: hide",
        )],
    );
    let inner = dom.add(outer, "div", &[]);
    let plain = dom.add(body, "div", &[]);
    let styles = dom.cascade(800.0);
    let style = style_of(&styles, outer);
    assert_eq!(style.inset.top, px(1.0));
    assert_eq!(
        style.inset.right,
        LengthAuto::Length(LengthPercentage {
            px: 0.0,
            percent: 10.0
        })
    );
    assert_eq!(style.inset.bottom, LengthAuto::Auto);
    assert_eq!(style.inset.left, px(-4.0));
    assert_eq!(style.z_index, Some(3));
    assert_eq!(style.text_overflow, TextOverflow::Ellipsis);
    assert_eq!(style.inherited.empty_cells, EmptyCells::Hide);
    // Only `empty-cells` is inherited.
    let child = style_of(&styles, inner);
    assert_eq!(child.inset.top, LengthAuto::Auto);
    assert_eq!(child.z_index, None);
    assert_eq!(child.text_overflow, TextOverflow::Clip);
    assert_eq!(child.inherited.empty_cells, EmptyCells::Hide);
    assert_eq!(
        style_of(&styles, plain).inherited.empty_cells,
        EmptyCells::Show
    );
}
