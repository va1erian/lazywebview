//! Anonymous table boxes (`fix_up`), checked on the box tree's shape and,
//! where it changes geometry, on the layout.

use super::*;

/// The tree under `node` as `Kind[children]`: `~` marks an anonymous box,
/// `'` a block container flagged as holding inline content.
fn shape(page: &Page, node: NodeId) -> String {
    let (styles, tree) = page.tree();
    let mut out = String::new();
    if let Some(id) = box_of(&tree, node) {
        write_shape(&tree, &styles, id, &mut out);
    }
    out
}

/// White space between two orphan cells, boxed the way C1's builder will:
/// in an anonymous block, since cells are block-level. It still does not
/// split their table.
#[test]
fn an_anonymous_block_between_orphan_cells_keeps_one_table() {
    use crate::layout::table::fix_up;
    use crate::layout::tree::LayoutBox;
    let mut styles = Styles::new(0);
    let block_style = styles.push(block());
    let cell_style = styles.push(display(Display::TableCell));
    let mut tree = BoxTree::default();
    let root = tree.push(LayoutBox::new(BoxKind::Block, None, block_style));
    tree.set_root(root);
    let first = tree.push(LayoutBox::new(BoxKind::TableCell, None, cell_style));
    let mut gap = LayoutBox::new(BoxKind::Block, None, block_style);
    gap.inline_content = true;
    let gap = tree.push(gap);
    let text = tree.push(LayoutBox::new(BoxKind::Text, None, block_style));
    let second = tree.push(LayoutBox::new(BoxKind::TableCell, None, cell_style));
    for (parent, child) in [(root, first), (root, gap), (gap, text), (root, second)] {
        tree.append(parent, child);
    }
    fix_up(&mut tree, &mut styles);
    let mut out = String::new();
    write_shape(&tree, &styles, root, &mut out);
    assert_eq!(
        out,
        "~Block[~Table[~Group[~Row[~Cell,~Cell[~Block'[~Text]],~Cell]]]]"
    );
}

fn write_shape(tree: &BoxTree, styles: &Styles, id: BoxId, out: &mut String) {
    let Some(b) = tree.get(id) else {
        return;
    };
    if b.node.is_none() {
        out.push('~');
    }
    let inline_table = styles.get(b.style).display == Display::InlineTable;
    out.push_str(match b.kind {
        BoxKind::Table if inline_table => "InlineTable",
        BoxKind::Table => "Table",
        BoxKind::TableRowGroup => "Group",
        BoxKind::TableRow => "Row",
        BoxKind::TableCell => "Cell",
        BoxKind::TableCaption => "Caption",
        BoxKind::TableColumnGroup => "ColGroup",
        BoxKind::TableColumn => "Col",
        BoxKind::Block => "Block",
        BoxKind::Inline => "Inline",
        BoxKind::Text => "Text",
        _ => "Other",
    });
    if b.inline_content {
        out.push('\'');
    }
    let mut children = tree.children(id).peekable();
    if children.peek().is_some() {
        out.push('[');
        for (index, child) in children.enumerate() {
            if index > 0 {
                out.push(',');
            }
            write_shape(tree, styles, child, out);
        }
        out.push(']');
    }
}

#[test]
fn orphan_cells_get_a_whole_table() {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, &[], block());
    page.element(div, known::TD, &[], cell());
    page.element(div, known::TD, &[], cell());
    assert_eq!(shape(&page, div), "Block[~Table[~Group[~Row[Cell,Cell]]]]");
    let span = page.element(page.body, known::SPAN, &[], display(Display::Inline));
    page.element(span, known::TR, &[], row());
    assert_eq!(shape(&page, span), "Inline[~InlineTable[~Group[Row]]]");
}

/// White space between orphan cells does not split their table; text
/// before or after the cells stays outside it.
#[test]
fn white_space_between_orphan_cells_keeps_one_table() {
    let mut page = Page::new();
    let div = page.element(page.body, known::DIV, &[], block());
    page.text(div, "\n");
    let first = page.element(div, known::SPAN, &[], display(Display::TableCell));
    page.text(div, "\n  ");
    let second = page.element(div, known::SPAN, &[], display(Display::TableCell));
    page.text(div, "\n");
    let expected = "Block[Text,~Table[~Group[~Row[Cell,~Cell'[Text],Cell]]],Text]";
    assert_eq!(shape(&page, div), expected);
    page.content(Target::Node(first), words("c1"));
    page.content(Target::Node(second), words("c2"));
    let r = page.render_at(&[(Target::TableOf(first), Point { x: 8.0, y: 8.0 })], 784.0);
    assert_box(&r, first, [8.0, 8.0, 32.0, 16.0]);
    assert_box(&r, second, [40.0, 8.0, 32.0, 16.0]);
}

#[test]
fn rows_get_a_group_and_captions_and_columns_stay() {
    let mut page = Page::new();
    let t = page.element(page.body, known::TABLE, &[], table());
    page.element(t, known::CAPTION, &[], display(Display::TableCaption));
    let colgroup = page.element(t, known::COLGROUP, &[], display(Display::TableColumnGroup));
    page.element(colgroup, known::COL, &[], display(Display::TableColumn));
    let tr = page.element(t, known::TR, &[], row());
    let td = page.element(tr, known::TD, &[], cell());
    page.text(td, "a");
    let expected = "Table[Caption,ColGroup[Col],~Group[Row[Cell[Text]]]]";
    assert_eq!(shape(&page, t), expected);
}

/// `table-cell-display-block`: blocks with text between them share one
/// anonymous cell, the text in an anonymous block.
#[test]
fn stray_content_in_a_row_shares_an_anonymous_cell() {
    let mut page = Page::new();
    let t = page.element(page.body, known::TABLE, &[], table());
    let (_, blocks) = page.group_and_row(t);
    page.element(blocks, known::DIV, &[], block());
    page.text(blocks, "x");
    page.element(blocks, known::DIV, &[], block());
    assert_eq!(
        shape(&page, blocks),
        "Row[~Cell[Block,~Block'[Text],Block]]"
    );
    let (_, inline_blocks) = page.group_and_row(t);
    let inline_block = display(Display::InlineBlock);
    page.element(inline_blocks, known::SPAN, &[], inline_block);
    page.text(inline_blocks, "x");
    page.element(inline_blocks, known::SPAN, &[], inline_block);
    assert_eq!(shape(&page, inline_blocks), "Row[~Cell'[Block,Text,Block]]");
}

/// White space between cells gets an anonymous cell from `fix_up`, which
/// the grid drops: it makes no column.
#[test]
fn white_space_between_cells_makes_no_column() {
    let mut page = Page::new();
    let t = page.element(page.body, known::TABLE, &[], table());
    let (tbody, tr) = page.group_and_row(t);
    page.text(tr, "\n  ");
    let a = page.cell(tr, &[], cell(), words("a"));
    page.text(tr, " ");
    let b = page.cell(tr, &[], cell(), words("b"));
    page.text(tbody, "\n");
    let r = page.render(&[(t, 8.0)]);
    assert_box(&r, t, [8.0, 8.0, 42.0, 22.0]);
    assert_box(&r, a, [10.0, 10.0, 18.0, 18.0]);
    assert_box(&r, b, [30.0, 10.0, 18.0, 18.0]);
}

/// A `<table style="display: block">` is a block; its row group gets an
/// anonymous table, which inherits the spacing.
#[test]
fn a_block_table_wraps_its_rows_in_an_anonymous_table() {
    let mut page = Page::new();
    let as_block = table().with(|s| s.display = Display::Block);
    let t = page.element(page.body, known::TABLE, &[], as_block);
    let (tbody, tr) = page.group_and_row(t);
    let a = page.cell(tr, &[], cell(), words("a"));
    assert_eq!(shape(&page, t), "Block[~Table[Group[Row[Cell]]]]");
    let at = Point { x: 8.0, y: 8.0 };
    let r = page.render_at(&[(Target::ParentOf(tbody), at)], 784.0);
    assert_box(&r, tbody, [10.0, 10.0, 18.0, 18.0]);
    assert_box(&r, a, [10.0, 10.0, 18.0, 18.0]);
}
