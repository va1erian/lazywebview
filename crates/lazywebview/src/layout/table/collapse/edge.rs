use crate::geom::Color;
use crate::style::{ComputedStyle, LineStyle};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

/// Who an edge's winning border belongs to.
#[derive(Default, Clone, Copy, PartialEq)]
pub(super) enum Owner {
    #[default]
    Nobody,
    Cell(u32),
    Table,
    /// A row, row group, column or column group: no fragment of theirs
    /// carries a border, paint draws these from the segments.
    Part,
}

/// Which kind of box a candidate border comes from, weakest first: on a
/// tie of width and style the stronger kind wins (§17.6.2.1, rule 4).
#[derive(Clone, Copy, PartialEq, PartialOrd)]
pub(super) enum Origin {
    Table,
    ColumnGroup,
    Column,
    RowGroup,
    Row,
    Cell,
}

/// The candidates for one edge, folded as they come: the winner so far.
#[derive(Clone, Copy)]
pub(super) struct Edge {
    width: f32,
    rank: u8,
    origin: Origin,
    owner: Owner,
    hidden: bool,
    /// The winner's style and colour on the winning side.
    line: LineStyle,
    color: Color,
}

impl Default for Edge {
    fn default() -> Self {
        Edge {
            width: 0.0,
            rank: 0,
            origin: Origin::Table,
            owner: Owner::Nobody,
            hidden: false,
            line: LineStyle::None,
            color: Color::default(),
        }
    }
}

/// How strongly a style wins a tie of widths (§17.6.2.1, rule 3).
fn rank(line: LineStyle) -> u8 {
    match line {
        LineStyle::None | LineStyle::Hidden => 0,
        LineStyle::Inset => 1,
        LineStyle::Groove => 2,
        LineStyle::Outset => 3,
        LineStyle::Ridge => 4,
        LineStyle::Dotted => 5,
        LineStyle::Dashed => 6,
        LineStyle::Solid => 7,
        LineStyle::Double => 8,
    }
}

impl Edge {
    /// Folds in `style`'s border on `side`. Candidates of the same kind
    /// come left or top first, which wins a full tie (rule 4).
    pub(super) fn add(
        &mut self,
        style: Option<&ComputedStyle>,
        side: Side,
        origin: Origin,
        owner: Owner,
    ) {
        let Some(style) = style else {
            return;
        };
        let (width, line, color) = match side {
            Side::Top => (
                style.border_width.top,
                style.border_style.top,
                style.border_color.top,
            ),
            Side::Right => (
                style.border_width.right,
                style.border_style.right,
                style.border_color.right,
            ),
            Side::Bottom => (
                style.border_width.bottom,
                style.border_style.bottom,
                style.border_color.bottom,
            ),
            Side::Left => (
                style.border_width.left,
                style.border_style.left,
                style.border_color.left,
            ),
        };
        self.hidden |= line == LineStyle::Hidden;
        let candidate = (width, rank(line), origin);
        if width > 0.0 && candidate > (self.width, self.rank, self.origin) {
            *self = Edge {
                width,
                rank: rank(line),
                origin,
                owner,
                hidden: self.hidden,
                line,
                color,
            };
        }
    }

    pub(super) fn width(self) -> f32 {
        if self.hidden { 0.0 } else { self.width }
    }

    /// How the winner draws, `None` if it draws nothing: the edge is
    /// `hidden`, or the winner's style is `none` (it won on width alone).
    pub(super) fn drawn(self) -> Option<(LineStyle, Color)> {
        let visible = !self.hidden && !matches!(self.line, LineStyle::None | LineStyle::Hidden);
        visible.then_some((self.line, self.color))
    }

    /// Half the edge, if `owner` paints it.
    pub(super) fn painted_by(self, owner: Owner) -> f32 {
        if self.owner == owner {
            self.width() / 2.0
        } else {
            0.0
        }
    }
}
