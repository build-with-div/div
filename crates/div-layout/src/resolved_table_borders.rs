//! Used borders of tables in the collapsing border model.
//!
//! In this model neighbouring cells share one border, centred on the grid line
//! between them, and the cells, rows, row groups, columns, column groups and
//! the table that meet at a cell edge compete for it. This module decides
//! which border wins on every grid-line segment and derives the used border
//! widths, cell boxes and row ranges that layout and paint read from it.
//!
//! Table layout describes every box with a [`TableBox`] and resolves them all
//! at once into [`CollapsedBorders`]. The table fragment carries the result
//! to paint in a [`CollapsedGrid`], and each row group fragment says in
//! [`FragmentRows`] which of the table's rows it shows.
//!
//! Specifications:
//! - CSS 2.2 §17.6.2 "The collapsing border model", §17.6.2.1 "Border
//!   conflict resolution" and §17.6.3 "Border styles";
//! - CSS Tables 3 §3.4 "Missing cells fixup", §3.7 "Border-collapsing",
//!   §3.11 "Positioning of cells, captions and other internal table boxes" and
//!   §5.3.4 "Border styles (collapsed-borders mode)";
//! - CSS Writing Modes 4 §6.4 "Abstract-to-Physical Mappings" and §7.4
//!   "Flow-Relative Mappings";
//! - CSS Backgrounds 3 §3.2 "Line Patterns: the border-style properties" and
//!   §3.3 "Line Thickness: the border-width properties".
//!
//! Where these leave a choice, behaviour measured in Chromium 147 decides; the
//! measurements are recorded in `tests/fidelity/fixtures/collapsed-borders-v1`.
//!
//! Rows are counted from the table's block-start side and columns from its
//! inline-start side (CSS Writing Modes 4 §7.4), so the "left" and "top" of
//! CSS 2.2 are inline-start and block-start here.

use crate::block::resolve_border;
use div_dom::NodeId;
use div_geometry::{
    LayoutUnit, LogicalBoxStrut, LogicalOffset, LogicalRect, LogicalSize, WritingDirectionMode,
};
use div_style::{BorderStyle, ComputedStyle};
use std::ops::Range;

/// The number of rows and columns of a table grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridDimensions {
    /// The number of rows.
    pub rows: usize,
    /// The number of columns.
    pub columns: usize,
}

/// The rows and columns of the table grid that a box covers (CSS Tables 3
/// §2.1.1 "Terminology").
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GridArea {
    /// From the box's first row to just after its last one.
    pub(crate) rows: Range<usize>,
    /// From the box's first column to just after its last one.
    pub(crate) columns: Range<usize>,
}

impl GridArea {
    /// Whether the area covers at least one slot, and only slots of a grid
    /// with these dimensions.
    fn fits(&self, grid: GridDimensions) -> bool {
        !self.rows.is_empty()
            && !self.columns.is_empty()
            && self.rows.end <= grid.rows
            && self.columns.end <= grid.columns
    }

    /// The grid-line segments around the area, with the side of the area each
    /// one is on.
    fn perimeter(&self) -> impl Iterator<Item = (LogicalSide, GridSegment)> + '_ {
        let along_rows = self.columns.clone().flat_map(move |column| {
            [
                (LogicalSide::BlockStart, self.rows.start),
                (LogicalSide::BlockEnd, self.rows.end),
            ]
            .map(|(side, line)| (side, GridSegment::BetweenRows { line, column }))
        });
        let along_columns = self.rows.clone().flat_map(move |row| {
            [
                (LogicalSide::InlineStart, self.columns.start),
                (LogicalSide::InlineEnd, self.columns.end),
            ]
            .map(|(side, line)| (side, GridSegment::BetweenColumns { line, row }))
        });
        along_rows.chain(along_columns)
    }
}

/// One segment of a grid line: the part of the line that passes one row or one
/// column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridSegment {
    /// A segment of a line between rows. Line 0 is the table's block-start
    /// edge, and the line numbered like the row count is its block-end edge.
    BetweenRows {
        /// The number of rows before the line.
        line: usize,
        /// The column the segment passes.
        column: usize,
    },
    /// A segment of a line between columns. Line 0 is the table's inline-start
    /// edge, and the line numbered like the column count is its inline-end
    /// edge.
    BetweenColumns {
        /// The number of columns before the line.
        line: usize,
        /// The row the segment passes.
        row: usize,
    },
}

/// The kinds of table boxes whose borders compete.
///
/// They are declared in the order CSS 2.2 §17.6.2.1 "Border conflict
/// resolution" prefers them when borders differ only in colour: an earlier
/// kind wins over a later one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TableBoxKind {
    /// A table cell, including an anonymous one.
    Cell,
    /// A table row.
    Row,
    /// A row group, header group or footer group.
    RowGroup,
    /// A table column.
    Column,
    /// A table column group.
    ColumnGroup,
    /// The table itself.
    Table,
}

/// A side of a box as the `border-*` properties name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhysicalSide {
    /// `border-top`.
    Top,
    /// `border-right`.
    Right,
    /// `border-bottom`.
    Bottom,
    /// `border-left`.
    Left,
}

/// A side of a box relative to the table's flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LogicalSide {
    BlockStart,
    BlockEnd,
    InlineStart,
    InlineEnd,
}

impl LogicalSide {
    /// The physical side this side maps to: the table in CSS Writing Modes 4
    /// §6.4 "Abstract-to-Physical Mappings".
    fn to_physical(self, direction: WritingDirectionMode) -> PhysicalSide {
        use PhysicalSide::{Bottom, Left, Right, Top};
        let ((block_start, block_end), (inline_start, inline_end)) = if direction.is_horizontal() {
            let inline = if direction.is_rtl() {
                (Right, Left)
            } else {
                (Left, Right)
            };
            ((Top, Bottom), inline)
        } else {
            let block = if direction.is_flipped_blocks() {
                (Right, Left)
            } else {
                (Left, Right)
            };
            let inline = if direction.is_flipped_lines() != direction.is_rtl() {
                (Bottom, Top)
            } else {
                (Top, Bottom)
            };
            (block, inline)
        };
        match self {
            Self::BlockStart => block_start,
            Self::BlockEnd => block_end,
            Self::InlineStart => inline_start,
            Self::InlineEnd => inline_end,
        }
    }
}

/// A border that one side of a table box brings to the collapsing model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollapsedBorder {
    /// The box the border belongs to. Its `border-*-color` on [`Self::side`]
    /// is the border's colour.
    pub owner: NodeId,
    /// The kind of that box.
    pub owner_kind: TableBoxKind,
    /// The box's position in tree order, which decides between equal borders.
    pub tree_position: u32,
    /// The side of the box the border was specified for.
    pub side: PhysicalSide,
    /// The style the border is drawn in, so never `inset` or `outset`.
    pub style: BorderStyle,
    /// The full border width. Half of it lies on either side of the grid line.
    pub width: LayoutUnit,
}

impl CollapsedBorder {
    /// Whether this border replaces `current` at an edge where they conflict.
    ///
    /// CSS 2.2 §17.6.2.1 "Border conflict resolution", rules 3 and 4: the
    /// wider border wins, then the preferred style, then the kind of box, then
    /// the box further to the start. For cells, "further to the start" is the
    /// row they start in and then the column (CSS Tables 3 §3.7.1.1), which is
    /// their tree order. A border equal in all of these does not replace the
    /// current one (CSS Tables 3 §3.7.1.2).
    fn outranks(&self, current: &Self) -> bool {
        self.width
            .cmp(&current.width)
            .then_with(|| style_rank(self.style).cmp(&style_rank(current.style)))
            .then_with(|| current.owner_kind.cmp(&self.owner_kind))
            .then_with(|| current.tree_position.cmp(&self.tree_position))
            .is_gt()
    }
}

/// The style a border has in the collapsing model: `inset` is the same as
/// `ridge` and `outset` the same as `groove` (CSS 2.2 §17.6.3 "Border styles",
/// CSS Tables 3 §5.3.4 "Border styles (collapsed-borders mode)").
///
/// The specifications describe drawing. As measured in Chromium 147
/// (`tests/fidelity/fixtures/collapsed-borders-v1`), the replacement comes
/// before the conflict is resolved, so it also decides how the two styles
/// rank.
fn collapsed_style(specified: BorderStyle) -> BorderStyle {
    match specified {
        BorderStyle::Inset => BorderStyle::Ridge,
        BorderStyle::Outset => BorderStyle::Groove,
        unchanged => unchanged,
    }
}

/// How strongly a style is preferred between borders of equal width: the list
/// in CSS 2.2 §17.6.2.1 rule 3 and CSS Tables 3 §3.7.1.3 "Specificity of a
/// border style", where `inset` and `outset` take the ranks of the styles that
/// replace them (see [`collapsed_style`]). `none` and `hidden` are decided
/// before widths are compared.
fn style_rank(style: BorderStyle) -> u8 {
    match style {
        BorderStyle::None | BorderStyle::Hidden => 0,
        BorderStyle::Groove | BorderStyle::Outset => 1,
        BorderStyle::Ridge | BorderStyle::Inset => 2,
        BorderStyle::Dotted => 3,
        BorderStyle::Dashed => 4,
        BorderStyle::Solid => 5,
        BorderStyle::Double => 6,
    }
}

/// The borders of one box, by flow-relative side.
#[derive(Debug, Clone, Copy)]
struct BoxBorders {
    block_start: CollapsedBorder,
    block_end: CollapsedBorder,
    inline_start: CollapsedBorder,
    inline_end: CollapsedBorder,
}

impl BoxBorders {
    fn on(&self, side: LogicalSide) -> CollapsedBorder {
        match side {
            LogicalSide::BlockStart => self.block_start,
            LogicalSide::BlockEnd => self.block_end,
            LogicalSide::InlineStart => self.inline_start,
            LogicalSide::InlineEnd => self.inline_end,
        }
    }
}

/// One table box taking part in border conflict resolution.
#[derive(Debug, Clone)]
pub(crate) struct TableBox {
    kind: TableBoxKind,
    area: GridArea,
    /// `None` for an anonymous cell, which has no borders to compete with.
    borders: Option<BoxBorders>,
}

impl TableBox {
    /// The box generated by `node`, with the borders of its computed style.
    ///
    /// `direction` is the table's: a table orders its rows and columns by its
    /// own writing mode (CSS Writing Modes 4 §7.4 "Flow-Relative Mappings").
    /// Widths are computed border widths (CSS Backgrounds 3 §3.3).
    pub(crate) fn for_node(
        kind: TableBoxKind,
        area: GridArea,
        tree_position: u32,
        node: NodeId,
        style: &ComputedStyle,
        direction: WritingDirectionMode,
    ) -> Self {
        let widths = resolve_border(style);
        let border_on = |side: LogicalSide| {
            let side = side.to_physical(direction);
            let (width, specified) = match side {
                PhysicalSide::Top => (widths.top, style.border_top_style),
                PhysicalSide::Right => (widths.right, style.border_right_style),
                PhysicalSide::Bottom => (widths.bottom, style.border_bottom_style),
                PhysicalSide::Left => (widths.left, style.border_left_style),
            };
            CollapsedBorder {
                owner: node,
                owner_kind: kind,
                tree_position,
                side,
                style: collapsed_style(specified),
                width,
            }
        };
        Self {
            kind,
            area,
            borders: Some(BoxBorders {
                block_start: border_on(LogicalSide::BlockStart),
                block_end: border_on(LogicalSide::BlockEnd),
                inline_start: border_on(LogicalSide::InlineStart),
                inline_end: border_on(LogicalSide::InlineEnd),
            }),
        }
    }

    /// An anonymous cell, generated around content that is not in a cell. Its
    /// `border-style` is `none` (CSS Tables 3 §2.2.2 "Characteristics of fixup
    /// boxes"), so it has edges for other borders but offers none itself.
    pub(crate) fn anonymous_cell(area: GridArea) -> Self {
        Self {
            kind: TableBoxKind::Cell,
            area,
            borders: None,
        }
    }
}

/// Why a list of boxes does not describe a table grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InvalidGrid {
    /// The box at this index covers no slot or reaches outside the grid.
    MisplacedBox(usize),
    /// The grid has more segments than can be counted.
    TooLarge,
}

/// The state of border conflict resolution on one grid-line segment.
#[derive(Debug, Clone, Copy, PartialEq)]
enum SegmentState {
    /// No cell has an edge here: the segment lies inside a spanning cell or
    /// outside the grid.
    NoCellEdge,
    /// Every border met so far at this cell edge is `none`, which leaves no
    /// border (CSS 2.2 §17.6.2.1 rule 2).
    Vacant,
    /// A `hidden` border suppresses every border at this cell edge (CSS 2.2
    /// §17.6.2.1 rule 1).
    Suppressed,
    /// The strongest border met so far.
    Taken(CollapsedBorder),
}

impl SegmentState {
    /// Lets one more border compete for this segment, following the rules of
    /// CSS 2.2 §17.6.2.1 "Border conflict resolution" in order.
    fn admit(&mut self, border: CollapsedBorder) {
        *self = match *self {
            Self::NoCellEdge | Self::Suppressed => return,
            _ if border.style == BorderStyle::Hidden => Self::Suppressed,
            _ if border.style == BorderStyle::None => return,
            Self::Taken(current) if !border.outranks(&current) => return,
            Self::Vacant | Self::Taken(_) => Self::Taken(border),
        };
    }

    /// The width of the border drawn here.
    fn width(self) -> LayoutUnit {
        match self {
            Self::Taken(border) => border.width,
            Self::NoCellEdge | Self::Vacant | Self::Suppressed => LayoutUnit::zero(),
        }
    }
}

/// The collapsed borders of one table: the winner on every grid-line segment.
///
/// Conflicts are resolved separately on every segment between two adjacent
/// slots, because "borders at every edge of every cell" compete (CSS 2.2
/// §17.6.2.1): a spanning cell can meet a different winner beside each of its
/// neighbours.
#[derive(Debug, Clone, PartialEq)]
pub struct CollapsedBorders {
    dimensions: GridDimensions,
    /// The segments between rows, line by line. Empty in a table without
    /// cells.
    between_rows: Vec<SegmentState>,
    /// The segments between columns, row by row. Empty in a table without
    /// cells.
    between_columns: Vec<SegmentState>,
}

impl CollapsedBorders {
    /// Resolves the border conflicts of a table whose border model is
    /// `collapse`.
    ///
    /// `boxes` holds the table and every cell, row, row group, column and
    /// column group that generates a box, in any order of kinds. Boxes of one
    /// kind that share a tree position are listed from the inline-start side.
    /// Slots that no cell covers act as anonymous cells without borders (CSS
    /// 2.2 §17.5.1 "Table layers and transparency", CSS Tables 3 §3.4 "Missing
    /// cells fixup"), so the borders of rows, columns and the table continue
    /// around them; such slots are not listed as cells. Where cells overlap,
    /// which CSS 2.2 §17.5 leaves undefined, the edges of each of them take
    /// part.
    ///
    /// A table without cells has no collapsed borders, whatever other boxes it
    /// has: none is drawn, and none takes up space, not even the table's own.
    /// This was measured in Chromium 147
    /// (`tests/fidelity/fixtures/collapsed-borders-v1`). It goes further than CSS
    /// Tables 3 §5.3.1.1 "Changes in collapsed-borders mode", where only a
    /// non-empty table leaves its borders to its cells. [`Self::has_cells`]
    /// tells this result from others.
    pub(crate) fn resolve(
        dimensions: GridDimensions,
        boxes: &[TableBox],
    ) -> Result<Self, InvalidGrid> {
        let mut resolved = Self {
            dimensions,
            between_rows: Vec::new(),
            between_columns: Vec::new(),
        };
        if !boxes.iter().any(|item| item.kind == TableBoxKind::Cell) {
            return Ok(resolved);
        }
        if let Some(index) = boxes.iter().position(|item| !item.area.fits(dimensions)) {
            return Err(InvalidGrid::MisplacedBox(index));
        }

        let segment_count = |lines_between: usize, tracks_passed: usize| {
            lines_between
                .checked_add(1)
                .and_then(|lines| lines.checked_mul(tracks_passed))
                .ok_or(InvalidGrid::TooLarge)
        };
        let GridDimensions { rows, columns } = dimensions;
        resolved.between_rows = vec![SegmentState::NoCellEdge; segment_count(rows, columns)?];
        resolved.between_columns = vec![SegmentState::NoCellEdge; segment_count(columns, rows)?];
        resolved.open_cell_edges(boxes);
        for item in boxes {
            let Some(borders) = &item.borders else {
                continue;
            };
            for (side, segment) in item.area.perimeter() {
                resolved.state_mut(segment).admit(borders.on(side));
            }
        }
        Ok(resolved)
    }

    /// The number of rows and columns of the table grid.
    pub fn dimensions(&self) -> GridDimensions {
        self.dimensions
    }

    /// Whether the table has any cells. Without them it has no collapsed
    /// borders at all, and the table's own border does not come back in their
    /// place: it is neither drawn nor given space (measured in Chromium 147,
    /// `tests/fidelity/fixtures/collapsed-borders-v1`).
    pub fn has_cells(&self) -> bool {
        !self.between_rows.is_empty()
    }

    /// The border to draw on a segment, or `None` where nothing is drawn:
    /// where the border is `none`, `hidden` or has no width, inside a spanning
    /// cell, and outside the grid.
    pub fn border_at(&self, segment: GridSegment) -> Option<CollapsedBorder> {
        match self.state(segment) {
            SegmentState::Taken(border) if border.width > LayoutUnit::zero() => Some(border),
            _ => None,
        }
    }

    /// The border widths that the cell covering `area` uses for layout: half
    /// of the winning width on each side (CSS 2.2 §17.6.2, CSS Tables 3 §3.8.2
    /// "Computing Cell Measures").
    ///
    /// Where a spanning cell meets several winners on one side, the widest
    /// counts, so that the cell's content clears all of them.
    pub(crate) fn cell_border_widths(&self, area: &GridArea) -> LogicalBoxStrut {
        self.half_widest_around(area)
    }

    /// The table's own used border widths: on each side, half of the widest
    /// border found there (CSS Tables 3 §3.7.1.1 "Conflict Resolution
    /// Algorithm for Collapsed Borders"). Zero for a table without cells.
    pub(crate) fn table_border_widths(&self) -> LogicalBoxStrut {
        self.half_widest_around(&GridArea {
            rows: 0..self.dimensions.rows,
            columns: 0..self.dimensions.columns,
        })
    }

    /// Half of the widest border on each side of `area`. Halves are exact in
    /// layout units; whole-pixel rounding is left to paint.
    fn half_widest_around(&self, area: &GridArea) -> LogicalBoxStrut {
        let mut widest = LogicalBoxStrut::zero();
        for (side, segment) in area.perimeter() {
            let widest_on_side = match side {
                LogicalSide::BlockStart => &mut widest.block_start,
                LogicalSide::BlockEnd => &mut widest.block_end,
                LogicalSide::InlineStart => &mut widest.inline_start,
                LogicalSide::InlineEnd => &mut widest.inline_end,
            };
            *widest_on_side = widest_on_side.max_of(self.state(segment).width());
        }
        LogicalBoxStrut::new(
            widest.inline_start / 2,
            widest.inline_end / 2,
            widest.block_start / 2,
            widest.block_end / 2,
        )
    }

    /// Opens the edges of every cell to competing borders, those of slots
    /// without a cell included. What stays closed lies inside a cell.
    fn open_cell_edges(&mut self, boxes: &[TableBox]) {
        let GridDimensions { rows, columns } = self.dimensions;
        let mut is_covered = vec![false; rows * columns];
        for cell in boxes.iter().filter(|item| item.kind == TableBoxKind::Cell) {
            for row in cell.area.rows.clone() {
                let slots_in_row = &mut is_covered[row * columns..][..columns];
                slots_in_row[cell.area.columns.clone()].fill(true);
            }
            self.open_perimeter(&cell.area);
        }
        for (slot, is_covered) in is_covered.into_iter().enumerate() {
            if !is_covered {
                let (row, column) = (slot / columns, slot % columns);
                self.open_perimeter(&GridArea {
                    rows: row..row + 1,
                    columns: column..column + 1,
                });
            }
        }
    }

    fn open_perimeter(&mut self, area: &GridArea) {
        for (_, segment) in area.perimeter() {
            *self.state_mut(segment) = SegmentState::Vacant;
        }
    }

    fn state(&self, segment: GridSegment) -> SegmentState {
        let GridDimensions { rows, columns } = self.dimensions;
        let state = match segment {
            GridSegment::BetweenRows { line, column } if line <= rows && column < columns => {
                self.between_rows.get(line * columns + column)
            }
            GridSegment::BetweenColumns { line, row } if row < rows && line <= columns => {
                self.between_columns.get(row * (columns + 1) + line)
            }
            _ => None,
        };
        state.copied().unwrap_or(SegmentState::NoCellEdge)
    }

    /// The state of a segment that is known to belong to the grid.
    fn state_mut(&mut self, segment: GridSegment) -> &mut SegmentState {
        let columns = self.dimensions.columns;
        match segment {
            GridSegment::BetweenRows { line, column } => {
                &mut self.between_rows[line * columns + column]
            }
            GridSegment::BetweenColumns { line, row } => {
                &mut self.between_columns[row * (columns + 1) + line]
            }
        }
    }
}

/// One column of a laid-out table grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColumnTrack {
    /// Distance from the inline-start edge of the grid to the column. The grid
    /// begins with one strip of inline border spacing, so the first column
    /// starts after that.
    pub start: LayoutUnit,
    /// The column's inline size.
    pub inline_size: LayoutUnit,
    /// Whether the column or its group has `visibility: collapse`.
    pub collapsed: bool,
}

/// One row of a laid-out table grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowTrack {
    /// The row's block size.
    pub block_size: LayoutUnit,
    /// Whether the row or its row group has `visibility: collapse`.
    pub collapsed: bool,
}

/// Where a cell lies among the tracks it spans.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CellPlacement {
    /// The cell's border box relative to the box of the row it starts in.
    pub(crate) rect: LogicalRect,
    /// Whether every column or every row the cell spans is collapsed, which
    /// removes the whole cell from the display (CSS 2.2 §17.5.5 "Dynamic row
    /// and column effects").
    pub(crate) hidden: bool,
}

/// Places the cell covering `area` in a laid-out grid with this border
/// spacing.
///
/// CSS Tables 3 §3.11 "Positioning of cells, captions and other internal table
/// boxes": a cell measures the sum of the tracks it spans plus the border
/// spacing between them. Row boxes leave out the spacing before the first
/// column, so the cell's offset does as well.
///
/// Returns `None` when `area` is empty or names a track that does not exist.
pub(crate) fn locate_cell(
    area: &GridArea,
    columns: &[ColumnTrack],
    rows: &[RowTrack],
    spacing: LogicalSize,
) -> Option<CellPlacement> {
    if !area.fits(GridDimensions {
        rows: rows.len(),
        columns: columns.len(),
    }) {
        return None;
    }
    let columns = &columns[area.columns.clone()];
    let rows = &rows[area.rows.clone()];
    let inline_size = spanned_size(
        columns.iter().map(|column| column.inline_size),
        spacing.inline_size,
    );
    let block_size = spanned_size(rows.iter().map(|row| row.block_size), spacing.block_size);
    Some(CellPlacement {
        rect: LogicalRect::new(
            LogicalOffset::new(columns[0].start - spacing.inline_size, LayoutUnit::zero()),
            LogicalSize::new(inline_size, block_size),
        ),
        hidden: columns.iter().all(|column| column.collapsed)
            || rows.iter().all(|row| row.collapsed),
    })
}

/// The extent of consecutive tracks, with `spacing` between each two.
fn spanned_size(sizes: impl Iterator<Item = LayoutUnit>, spacing: LayoutUnit) -> LayoutUnit {
    sizes
        .reduce(|extent, size| extent + spacing + size)
        .unwrap_or(LayoutUnit::zero())
}

/// A laid-out table grid with its collapsed borders: everything paint needs to
/// draw them.
///
/// It describes the whole table, so all fragments of the table can share one
/// value. Which rows a fragment shows is recorded per row group, in
/// [`FragmentRows`].
#[derive(Debug, Clone, PartialEq)]
pub struct CollapsedGrid {
    /// The winning border on every grid-line segment.
    pub resolved_borders: CollapsedBorders,
    /// The columns of the grid, from inline-start.
    pub column_tracks: Vec<ColumnTrack>,
    /// The rows of the grid, from block-start.
    pub row_tracks: Vec<RowTrack>,
    /// The grid's block-start, inline-start corner in the unfragmented table.
    pub origin: LogicalOffset,
    /// The size of the unfragmented grid.
    pub extent: LogicalSize,
    /// The table's writing mode and direction.
    pub flow: WritingDirectionMode,
}

/// The rows of a table that one fragment of a row group shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FragmentRows {
    /// The table row that the first of these rows is.
    pub first_row: usize,
    /// The row boundaries from the fragment's block-start edge, in ascending
    /// order: one more than there are rows, beginning with zero.
    pub boundaries: Vec<LayoutUnit>,
    /// Whether the first row began in an earlier fragment. Its block-start
    /// border is not repeated here (CSS Tables 3 §6.1 "Breaking across
    /// fragmentainers").
    pub first_row_is_cut: bool,
    /// Whether the last row continues in a later fragment.
    pub last_row_is_cut: bool,
}

impl FragmentRows {
    /// Narrows this fragment to a slice of its block size, and measures the
    /// remaining rows from the start of the slice.
    ///
    /// `consumed` is the block size that earlier slices took from the
    /// fragment, and `available` the block size of this one. Rows that the
    /// slice cuts through stay, and are marked at the cut. A row without
    /// height that lies exactly on a cut goes with the content before it, so
    /// each row belongs to one slice. A slice that holds no part of the
    /// fragment leaves no rows, and one that holds all of it changes nothing.
    /// An already narrowed fragment can be narrowed again.
    pub fn narrow_to_slice(&mut self, consumed: LayoutUnit, available: LayoutUnit) {
        let (Some(&start), Some(&end)) = (self.boundaries.first(), self.boundaries.last()) else {
            return;
        };
        let slice_end = consumed + available;
        if consumed <= start && slice_end >= end {
            return;
        }
        let visible_start = consumed.max_of(start);
        let visible_end = slice_end.min_of(end);
        if visible_end <= visible_start {
            self.boundaries = vec![LayoutUnit::zero()];
            self.first_row_is_cut = false;
            self.last_row_is_cut = false;
            return;
        }

        // Both cuts lie past the first boundary, so there is always one before.
        let boundary_at_or_before =
            |cut: LayoutUnit| self.boundaries.partition_point(|&offset| offset <= cut) - 1;
        let mut first = 0;
        if visible_start > start {
            first = boundary_at_or_before(visible_start);
            self.first_row_is_cut = self.boundaries[first] < visible_start;
        }
        let mut last = self.boundaries.len() - 1;
        if visible_end < end {
            last = boundary_at_or_before(visible_end);
            self.last_row_is_cut = self.boundaries[last] < visible_end;
            if self.last_row_is_cut {
                last += 1;
            }
        }
        self.first_row += first;
        self.boundaries = self.boundaries[first..=last]
            .iter()
            .map(|&offset| offset.max_of(visible_start).min_of(visible_end) - visible_start)
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_dom::{Document, ElementTag};
    use div_geometry::BoxStrut;
    use div_style::{Direction, WritingMode};

    type Border = (i32, BorderStyle);
    /// Borders in the order of the `border` shorthand: top, right, bottom,
    /// left.
    type Borders = [Border; 4];

    const NONE: Border = (0, BorderStyle::None);
    const HIDDEN: Border = (0, BorderStyle::Hidden);
    /// From the most to the least preferred style (CSS 2.2 §17.6.2.1 rule 3),
    /// without `inset` and `outset`, which the collapsing model replaces.
    const STYLES: [BorderStyle; 6] = [
        BorderStyle::Double,
        BorderStyle::Solid,
        BorderStyle::Dashed,
        BorderStyle::Dotted,
        BorderStyle::Ridge,
        BorderStyle::Groove,
    ];
    const KINDS: [TableBoxKind; 6] = [
        TableBoxKind::Cell,
        TableBoxKind::Row,
        TableBoxKind::RowGroup,
        TableBoxKind::Column,
        TableBoxKind::ColumnGroup,
        TableBoxKind::Table,
    ];

    fn px(value: i32) -> LayoutUnit {
        LayoutUnit::from_i32(value)
    }

    fn solid(width: i32) -> Border {
        (width, BorderStyle::Solid)
    }

    fn area(row: usize, column: usize, row_span: usize, column_span: usize) -> GridArea {
        GridArea {
            rows: row..row + row_span,
            columns: column..column + column_span,
        }
    }

    fn row_line(line: usize, column: usize) -> GridSegment {
        GridSegment::BetweenRows { line, column }
    }

    fn column_line(line: usize, row: usize) -> GridSegment {
        GridSegment::BetweenColumns { line, row }
    }

    /// The top, right, bottom and left edges of the only cell in a
    /// left-to-right table.
    const SINGLE_CELL_EDGES: [GridSegment; 4] = [
        GridSegment::BetweenRows { line: 0, column: 0 },
        GridSegment::BetweenColumns { line: 1, row: 0 },
        GridSegment::BetweenRows { line: 1, column: 0 },
        GridSegment::BetweenColumns { line: 0, row: 0 },
    ];

    /// A table under construction. Boxes are positioned in the order they are
    /// added.
    struct Table {
        doc: Document,
        direction: WritingDirectionMode,
        dimensions: GridDimensions,
        next_position: u32,
        boxes: Vec<TableBox>,
    }

    impl Table {
        fn new(rows: usize, columns: usize) -> Self {
            Self::with_direction(rows, columns, WritingDirectionMode::horizontal_ltr())
        }

        fn with_direction(rows: usize, columns: usize, direction: WritingDirectionMode) -> Self {
            Self {
                doc: Document::new(),
                direction,
                dimensions: GridDimensions { rows, columns },
                next_position: 0,
                boxes: Vec::new(),
            }
        }

        fn add(&mut self, kind: TableBoxKind, area: GridArea, borders: Borders) -> NodeId {
            let position = self.next_position;
            self.next_position += 1;
            self.add_at_position(kind, area, borders, position)
        }

        fn add_at_position(
            &mut self,
            kind: TableBoxKind,
            area: GridArea,
            [top, right, bottom, left]: Borders,
            tree_position: u32,
        ) -> NodeId {
            let node = self.doc.create_node(ElementTag::Div);
            self.doc.update_resolved_style(node, |style| {
                (style.border_top_width, style.border_top_style) = top;
                (style.border_right_width, style.border_right_style) = right;
                (style.border_bottom_width, style.border_bottom_style) = bottom;
                (style.border_left_width, style.border_left_style) = left;
            });
            self.boxes.push(TableBox::for_node(
                kind,
                area,
                tree_position,
                node,
                &self.doc.node(node).style,
                self.direction,
            ));
            node
        }

        fn cell(&mut self, row: usize, column: usize, borders: Borders) -> NodeId {
            self.add(TableBoxKind::Cell, area(row, column, 1, 1), borders)
        }

        fn row(&mut self, row: usize, borders: Borders) -> NodeId {
            let area = area(row, 0, 1, self.dimensions.columns);
            self.add(TableBoxKind::Row, area, borders)
        }

        fn whole_grid(&mut self, kind: TableBoxKind, borders: Borders) -> NodeId {
            let area = area(0, 0, self.dimensions.rows, self.dimensions.columns);
            self.add(kind, area, borders)
        }

        fn try_resolve(&self) -> Result<CollapsedBorders, InvalidGrid> {
            CollapsedBorders::resolve(self.dimensions, &self.boxes)
        }

        fn resolve(&self) -> CollapsedBorders {
            self.try_resolve().expect("the boxes describe the grid")
        }
    }

    fn winner(borders: &CollapsedBorders, segment: GridSegment) -> CollapsedBorder {
        borders
            .border_at(segment)
            .unwrap_or_else(|| panic!("expected a border at {segment:?}"))
    }

    fn writing_directions() -> Vec<(WritingMode, Direction, WritingDirectionMode)> {
        [
            WritingMode::HorizontalTb,
            WritingMode::VerticalRl,
            WritingMode::VerticalLr,
            WritingMode::SidewaysRl,
            WritingMode::SidewaysLr,
        ]
        .into_iter()
        .flat_map(|mode| {
            [Direction::Ltr, Direction::Rtl]
                .map(|direction| (mode, direction, direction.writing_direction(mode)))
        })
        .collect()
    }

    // CSS 2.2 §17.6.2.1 rule 1.
    #[test]
    fn hidden_suppresses_every_other_border_whatever_its_source() {
        for hidden_kind in KINDS {
            let mut table = Table::new(1, 1);
            for kind in KINDS {
                let border = if kind == hidden_kind {
                    HIDDEN
                } else {
                    (40, BorderStyle::Double)
                };
                table.whole_grid(kind, [border; 4]);
            }
            let borders = table.resolve();
            for segment in SINGLE_CELL_EDGES {
                assert_eq!(borders.state(segment), SegmentState::Suppressed);
                assert_eq!(borders.border_at(segment), None);
            }
            assert_eq!(borders.table_border_widths(), LogicalBoxStrut::zero());
        }
    }

    // CSS 2.2 §17.6.2.1 rule 1: only the edges the hidden border is on.
    #[test]
    fn hidden_only_affects_the_edges_of_its_own_side() {
        let mut table = Table::new(1, 2);
        table.cell(0, 0, [solid(1), HIDDEN, solid(1), solid(1)]);
        table.cell(0, 1, [solid(9); 4]);
        let borders = table.resolve();
        assert_eq!(borders.border_at(column_line(1, 0)), None);
        assert_eq!(winner(&borders, column_line(0, 0)).width, px(1));
        assert_eq!(winner(&borders, row_line(0, 0)).width, px(1));
        assert_eq!(winner(&borders, column_line(2, 0)).width, px(9));
    }

    // CSS 2.2 §17.6.2.1 rule 2.
    #[test]
    fn none_loses_to_any_other_style_and_leaves_no_border_when_alone() {
        for visible_kind in KINDS {
            let mut table = Table::new(1, 1);
            let mut visible = None;
            for kind in KINDS {
                let border = if kind == visible_kind {
                    (1, BorderStyle::Inset)
                } else {
                    NONE
                };
                let node = table.whole_grid(kind, [border; 4]);
                if kind == visible_kind {
                    visible = Some(node);
                }
            }
            let borders = table.resolve();
            for segment in SINGLE_CELL_EDGES {
                assert_eq!(Some(winner(&borders, segment).owner), visible);
            }
        }
        let mut table = Table::new(1, 1);
        for kind in KINDS {
            table.whole_grid(kind, [NONE; 4]);
        }
        let borders = table.resolve();
        for segment in SINGLE_CELL_EDGES {
            assert_eq!(borders.state(segment), SegmentState::Vacant);
            assert_eq!(borders.border_at(segment), None);
        }
    }

    // A width given with `none` is not a border width (CSS Backgrounds 3 §3.3).
    #[test]
    fn a_wide_border_with_style_none_does_not_compete() {
        let mut table = Table::new(1, 1);
        table.cell(0, 0, [(30, BorderStyle::None); 4]);
        let row = table.row(0, [solid(1); 4]);
        let borders = table.resolve();
        for segment in SINGLE_CELL_EDGES {
            assert_eq!(winner(&borders, segment).owner, row);
        }
    }

    // CSS Backgrounds 3 §3.3: a border without width is not drawn.
    #[test]
    fn a_visible_style_without_width_draws_nothing() {
        let mut table = Table::new(1, 1);
        table.cell(0, 0, [solid(0); 4]);
        let borders = table.resolve();
        for segment in SINGLE_CELL_EDGES {
            assert_eq!(borders.border_at(segment), None);
        }
        assert_eq!(borders.table_border_widths(), LogicalBoxStrut::zero());
    }

    // CSS 2.2 §17.6.2.1 rule 3, first half: width before style and source.
    #[test]
    fn a_wider_border_wins_over_a_preferred_style_and_source() {
        let mut table = Table::new(1, 1);
        for (index, kind) in KINDS.into_iter().enumerate() {
            let narrower_but_preferred = (index as i32 + 1, STYLES[index]);
            table.whole_grid(kind, [narrower_but_preferred; 4]);
        }
        let borders = table.resolve();
        for segment in SINGLE_CELL_EDGES {
            let border = winner(&borders, segment);
            assert_eq!(border.owner_kind, TableBoxKind::Table);
            assert_eq!((border.width, border.style), (px(6), STYLES[5]));
        }
    }

    // CSS 2.2 §17.6.2.1 rule 3, second half: style before source and position.
    #[test]
    fn equal_widths_are_decided_by_style_in_the_specified_order() {
        for (preferred_index, preferred) in STYLES.into_iter().enumerate() {
            for other in STYLES.into_iter().skip(preferred_index + 1) {
                let mut table = Table::new(1, 1);
                table.cell(0, 0, [(4, other); 4]);
                let owner = table.whole_grid(TableBoxKind::Table, [(4, preferred); 4]);
                let borders = table.resolve();
                for segment in SINGLE_CELL_EDGES {
                    assert_eq!(
                        winner(&borders, segment).owner,
                        owner,
                        "{preferred:?} over {other:?}"
                    );
                }

                let mut table = Table::new(1, 2);
                table.cell(0, 0, [(4, other); 4]);
                let second = table.cell(0, 1, [(4, preferred); 4]);
                let shared = winner(&table.resolve(), column_line(1, 0));
                assert_eq!(shared.owner, second, "{preferred:?} over {other:?}");
                assert_eq!(shared.side, PhysicalSide::Left);
            }
        }
    }

    // Measured in Chromium 147: `tests/fidelity/fixtures/collapsed-borders-v1`.
    #[test]
    fn inset_and_outset_compete_as_ridge_and_groove() {
        use BorderStyle::{Dashed, Dotted, Double, Groove, Inset, Outset, Ridge, Solid};
        // The winning style, or `None` where the first of the two cells wins
        // whichever style it has.
        let mut pairs = vec![
            (Inset, Groove, Some(Inset)),
            (Inset, Outset, Some(Inset)),
            (Inset, Ridge, None),
            (Outset, Groove, None),
            (Outset, Ridge, Some(Ridge)),
            (Ridge, Groove, Some(Ridge)),
        ];
        for shaded in [Inset, Outset, Ridge, Groove] {
            for flat in [Solid, Double, Dashed, Dotted] {
                pairs.push((shaded, flat, Some(flat)));
            }
        }
        for (one, other, winning_style) in pairs {
            for styles in [[one, other], [other, one]] {
                for width in [12, 3] {
                    for side_by_side in [true, false] {
                        let (mut table, shared) = if side_by_side {
                            (Table::new(1, 2), column_line(1, 0))
                        } else {
                            (Table::new(2, 1), row_line(1, 0))
                        };
                        let cells = [0, 1].map(|index| {
                            let (row, column) = if side_by_side { (0, index) } else { (index, 0) };
                            table.cell(row, column, [(width, styles[index]); 4])
                        });
                        let expected = match winning_style {
                            Some(style) if style == styles[1] => cells[1],
                            _ => cells[0],
                        };
                        let border = winner(&table.resolve(), shared);
                        assert_eq!(
                            border.owner, expected,
                            "{styles:?}, width {width}, side by side: {side_by_side}"
                        );
                        assert_eq!(border.width, px(width));
                    }
                }
            }
        }
    }

    // CSS 2.2 §17.6.3 and CSS Tables 3 §5.3.4; measured in Chromium 147:
    // `tests/fidelity/fixtures/collapsed-borders-v1`.
    #[test]
    fn inset_and_outset_are_drawn_as_ridge_and_groove() {
        let replaced = [
            (BorderStyle::Inset, BorderStyle::Ridge),
            (BorderStyle::Outset, BorderStyle::Groove),
        ];
        let unchanged = STYLES.map(|style| (style, style));
        for (specified, drawn) in replaced.into_iter().chain(unchanged) {
            for kind in KINDS {
                let mut table = Table::new(1, 1);
                table.cell(0, 0, [NONE; 4]);
                table.whole_grid(kind, [(4, specified); 4]);
                let borders = table.resolve();
                for segment in SINGLE_CELL_EDGES {
                    assert_eq!(winner(&borders, segment).style, drawn);
                }
            }
        }
    }

    // CSS 2.2 §17.6.2.1 rule 4, first half.
    #[test]
    fn equal_borders_are_decided_by_the_kind_of_box() {
        for strongest in 0..KINDS.len() {
            // Adding the weakest kind first gives it the first tree position,
            // which must not matter between different kinds.
            let mut table = Table::new(1, 1);
            for kind in KINDS[strongest..].iter().rev() {
                table.whole_grid(*kind, [solid(5); 4]);
            }
            if strongest > 0 {
                table.cell(0, 0, [NONE; 4]);
            }
            let borders = table.resolve();
            for segment in SINGLE_CELL_EDGES {
                assert_eq!(winner(&borders, segment).owner_kind, KINDS[strongest]);
            }
        }
    }

    // CSS 2.2 §17.6.2.1 rule 4, second half.
    #[test]
    fn equal_borders_of_one_kind_are_decided_by_position() {
        let mut table = Table::new(2, 2);
        let cells = [(0, 0), (0, 1), (1, 0), (1, 1)]
            .map(|(row, column)| table.cell(row, column, [solid(5); 4]));
        let borders = table.resolve();
        for (segment, expected, side) in [
            (column_line(1, 0), cells[0], PhysicalSide::Right),
            (column_line(1, 1), cells[2], PhysicalSide::Right),
            (row_line(1, 0), cells[0], PhysicalSide::Bottom),
            (row_line(1, 1), cells[1], PhysicalSide::Bottom),
        ] {
            let border = winner(&borders, segment);
            assert_eq!((border.owner, border.side), (expected, side));
        }

        for kind in [TableBoxKind::Row, TableBoxKind::RowGroup] {
            let mut table = Table::new(2, 1);
            table.cell(0, 0, [NONE; 4]);
            table.cell(1, 0, [NONE; 4]);
            let first = table.add(kind, area(0, 0, 1, 1), [solid(5); 4]);
            let second = table.add(kind, area(1, 0, 1, 1), [solid(5); 4]);
            let borders = table.resolve();
            assert_eq!(winner(&borders, row_line(1, 0)).owner, first);
            assert_eq!(winner(&borders, row_line(2, 0)).owner, second);
        }
    }

    // CSS 2.2 §17.6.2.1 rule 4, second half, for boxes at one tree position.
    #[test]
    fn equal_columns_at_one_tree_position_are_decided_by_grid_position() {
        for kind in [TableBoxKind::Column, TableBoxKind::ColumnGroup] {
            for (_, _, direction) in writing_directions() {
                let mut table = Table::with_direction(1, 2, direction);
                table.cell(0, 0, [NONE; 4]);
                let nodes = [0, 1].map(|column| {
                    table.add_at_position(kind, area(0, column, 1, 1), [solid(5); 4], 7)
                });
                let borders = table.resolve();
                for (line, expected) in [(0, nodes[0]), (1, nodes[0]), (2, nodes[1])] {
                    assert_eq!(winner(&borders, column_line(line, 0)).owner, expected);
                }
            }
        }
    }

    // CSS Tables 3 §3.7.1.1 orders cells by starting row, then starting column.
    #[test]
    fn the_cell_starting_in_an_earlier_row_wins_a_tie_across_a_rowspan() {
        let mut table = Table::new(2, 2);
        table.cell(0, 0, [solid(5); 4]);
        let spanning = table.add(TableBoxKind::Cell, area(0, 1, 2, 1), [solid(5); 4]);
        table.cell(1, 0, [solid(5); 4]);
        let shared = winner(&table.resolve(), column_line(1, 1));
        assert_eq!((shared.owner, shared.side), (spanning, PhysicalSide::Left));
    }

    // The first example of CSS 2.2 §17.6.2.1.
    #[test]
    fn the_specification_example_resolves_as_described() {
        let mut table = Table::new(5, 3);
        let mut cells = Vec::new();
        for row in 0..5 {
            for column in 0..3 {
                let border = match (row, column) {
                    (1, 1) => (5, BorderStyle::Dashed),
                    (1, 2) => solid(5),
                    _ => solid(1),
                };
                cells.push(table.cell(row, column, [border; 4]));
            }
        }
        let first_column = table.add(TableBoxKind::Column, area(0, 0, 5, 1), [solid(3); 4]);
        let owner = table.whole_grid(TableBoxKind::Table, [solid(5); 4]);
        let (fifth, sixth) = (cells[4], cells[5]);
        let borders = table.resolve();

        // The table's border surrounds the grid, except beside the sixth cell,
        // whose equal border wins as a cell's.
        for column in 0..3 {
            assert_eq!(winner(&borders, row_line(0, column)).owner, owner);
            assert_eq!(winner(&borders, row_line(5, column)).owner, owner);
        }
        for row in 0..5 {
            assert_eq!(winner(&borders, column_line(0, row)).owner, owner);
            let expected = if row == 1 { sixth } else { owner };
            assert_eq!(winner(&borders, column_line(3, row)).owner, expected);
        }
        // The first column's border separates it from the second, except
        // beside the wider border of the fifth cell.
        for row in 0..5 {
            let expected = if row == 1 { fifth } else { first_column };
            assert_eq!(winner(&borders, column_line(1, row)).owner, expected);
        }
        // Solid wins over dashed between the fifth and sixth cells.
        assert_eq!(winner(&borders, column_line(2, 1)).owner, sixth);
        for (line, column, expected) in [(1, 1, fifth), (2, 1, fifth), (1, 2, sixth), (2, 2, sixth)]
        {
            assert_eq!(winner(&borders, row_line(line, column)).owner, expected);
        }
        // Elsewhere the cells' own thin borders remain.
        for (segment, expected) in [
            (column_line(2, 0), cells[1]),
            (row_line(1, 0), cells[0]),
            (row_line(3, 1), cells[7]),
            (row_line(4, 2), cells[11]),
        ] {
            assert_eq!(winner(&borders, segment).owner, expected);
        }
    }

    // CSS Writing Modes 4 §6.4, the abstract-to-physical mapping table.
    #[test]
    fn logical_sides_map_to_the_specified_physical_sides() {
        use PhysicalSide::{Bottom, Left, Right, Top};
        for (mode, direction, writing_direction) in writing_directions() {
            let (block_start, block_end) = match mode {
                WritingMode::HorizontalTb => (Top, Bottom),
                WritingMode::VerticalRl | WritingMode::SidewaysRl => (Right, Left),
                WritingMode::VerticalLr | WritingMode::SidewaysLr => (Left, Right),
            };
            let (line_left, line_right) = match mode {
                WritingMode::HorizontalTb => (Left, Right),
                WritingMode::SidewaysLr => (Bottom, Top),
                WritingMode::VerticalRl | WritingMode::SidewaysRl | WritingMode::VerticalLr => {
                    (Top, Bottom)
                }
            };
            let (inline_start, inline_end) = match direction {
                Direction::Ltr => (line_left, line_right),
                Direction::Rtl => (line_right, line_left),
            };
            for (side, expected) in [
                (LogicalSide::BlockStart, block_start),
                (LogicalSide::BlockEnd, block_end),
                (LogicalSide::InlineStart, inline_start),
                (LogicalSide::InlineEnd, inline_end),
            ] {
                assert_eq!(
                    side.to_physical(writing_direction),
                    expected,
                    "{side:?} in {mode:?} {direction:?}"
                );
            }
        }
    }

    #[test]
    fn borders_are_taken_from_the_mapped_side_in_every_writing_direction() {
        let physical = BoxStrut::new(px(2), px(4), px(6), px(8));
        for (_, _, direction) in writing_directions() {
            let mut table = Table::with_direction(1, 1, direction);
            table.cell(0, 0, [solid(2), solid(4), solid(6), solid(8)]);
            let borders = table.resolve();
            assert_eq!(
                LogicalBoxStrut::new(
                    winner(&borders, column_line(0, 0)).width,
                    winner(&borders, column_line(1, 0)).width,
                    winner(&borders, row_line(0, 0)).width,
                    winner(&borders, row_line(1, 0)).width,
                ),
                physical.to_logical(direction)
            );
            assert_eq!(
                borders.table_border_widths().to_physical(direction),
                BoxStrut::new(px(1), px(2), px(3), px(4))
            );
            for segment in SINGLE_CELL_EDGES {
                let border = winner(&borders, segment);
                let expected = match border.side {
                    PhysicalSide::Top => physical.top,
                    PhysicalSide::Right => physical.right,
                    PhysicalSide::Bottom => physical.bottom,
                    PhysicalSide::Left => physical.left,
                };
                assert_eq!(border.width, expected);
            }
        }
    }

    // CSS 2.2 §17.6.2.1: further to the right wins in a right-to-left table.
    #[test]
    fn the_inline_start_cell_wins_a_tie_in_every_writing_direction() {
        for (_, _, direction) in writing_directions() {
            let mut table = Table::with_direction(1, 2, direction);
            let first = table.cell(0, 0, [solid(5); 4]);
            table.cell(0, 1, [solid(5); 4]);
            let shared = winner(&table.resolve(), column_line(1, 0));
            assert_eq!(shared.owner, first);
            assert_eq!(shared.side, LogicalSide::InlineEnd.to_physical(direction));
        }
    }

    #[test]
    fn no_border_is_drawn_inside_a_spanning_cell() {
        let mut table = Table::new(3, 3);
        table.add(TableBoxKind::Cell, area(0, 0, 2, 2), [solid(3); 4]);
        table.cell(0, 2, [solid(3); 4]);
        table.cell(1, 2, [solid(3); 4]);
        for column in 0..3 {
            table.cell(2, column, [solid(3); 4]);
        }
        for row in 0..3 {
            table.row(row, [(9, BorderStyle::Dashed); 4]);
        }
        for column in 0..3 {
            table.add(TableBoxKind::Column, area(0, column, 3, 1), [solid(10); 4]);
        }
        table.whole_grid(TableBoxKind::Table, [(11, BorderStyle::Groove); 4]);
        let borders = table.resolve();
        for inside in [
            row_line(1, 0),
            row_line(1, 1),
            column_line(1, 0),
            column_line(1, 1),
        ] {
            assert_eq!(borders.state(inside), SegmentState::NoCellEdge);
            assert_eq!(borders.border_at(inside), None);
        }
        for (segment, expected) in [
            (row_line(1, 2), TableBoxKind::Row),
            (row_line(2, 0), TableBoxKind::Row),
            (column_line(1, 2), TableBoxKind::Column),
            (row_line(0, 0), TableBoxKind::Table),
        ] {
            assert_eq!(winner(&borders, segment).owner_kind, expected);
        }
    }

    #[test]
    fn a_row_group_border_lies_only_on_the_boundary_of_the_group() {
        let mut table = Table::new(3, 1);
        for row in 0..3 {
            table.cell(row, 0, [NONE; 4]);
        }
        let first = table.add(TableBoxKind::RowGroup, area(0, 0, 2, 1), [solid(5); 4]);
        let second = table.add(TableBoxKind::RowGroup, area(2, 0, 1, 1), [solid(7); 4]);
        let borders = table.resolve();
        assert_eq!(winner(&borders, row_line(0, 0)).owner, first);
        assert_eq!(borders.state(row_line(1, 0)), SegmentState::Vacant);
        assert_eq!(winner(&borders, row_line(2, 0)).owner, second);
        assert_eq!(winner(&borders, row_line(3, 0)).owner, second);
        assert_eq!(winner(&borders, column_line(0, 1)).owner, first);
        assert_eq!(winner(&borders, column_line(1, 2)).owner, second);
    }

    // CSS Tables 3 §3.4 "Missing cells fixup".
    #[test]
    fn slots_without_a_cell_have_edges_for_the_other_borders() {
        let mut table = Table::new(2, 3);
        let cell = table.cell(0, 0, [solid(1); 4]);
        let row = table.row(1, [solid(4), solid(4), solid(4), NONE]);
        let column = table.add(
            TableBoxKind::Column,
            area(0, 1, 2, 1),
            [NONE, solid(2), NONE, NONE],
        );
        let borders = table.resolve();
        assert_eq!(winner(&borders, column_line(1, 0)).owner, cell);
        assert_eq!(winner(&borders, column_line(2, 0)).owner, column);
        assert_eq!(winner(&borders, column_line(2, 1)).owner, column);
        assert_eq!(borders.state(column_line(1, 1)), SegmentState::Vacant);
        for passed_column in 0..3 {
            assert_eq!(winner(&borders, row_line(1, passed_column)).owner, row);
        }
        assert_eq!(winner(&borders, column_line(3, 1)).owner, row);
        assert_eq!(borders.state(row_line(0, 2)), SegmentState::Vacant);
    }

    // CSS Tables 3 §2.2.2: anonymous boxes have no border.
    #[test]
    fn an_anonymous_cell_has_edges_but_no_border_of_its_own() {
        let mut table = Table::new(1, 1);
        table.boxes.push(TableBox::anonymous_cell(area(0, 0, 1, 1)));
        let borders = table.resolve();
        assert!(borders.has_cells());
        for segment in SINGLE_CELL_EDGES {
            assert_eq!(borders.state(segment), SegmentState::Vacant);
        }

        let owner = table.whole_grid(TableBoxKind::Table, [(1, BorderStyle::Inset); 4]);
        let borders = table.resolve();
        for segment in SINGLE_CELL_EDGES {
            assert_eq!(winner(&borders, segment).owner, owner);
        }
    }

    #[test]
    fn every_edge_of_overlapping_cells_takes_part() {
        let mut table = Table::new(2, 2);
        table.cell(0, 0, [solid(1); 4]);
        let tall = table.add(TableBoxKind::Cell, area(0, 1, 2, 1), [solid(2); 4]);
        let wide = table.add(TableBoxKind::Cell, area(1, 0, 1, 2), [solid(3); 4]);
        let borders = table.resolve();
        assert_eq!(winner(&borders, row_line(1, 1)).owner, wide);
        assert_eq!(winner(&borders, column_line(1, 1)).owner, tall);
        assert_eq!(winner(&borders, column_line(2, 1)).owner, wide);
    }

    // CSS 2.2 §17.6.2: each cell uses half of the shared border.
    #[test]
    fn cells_use_half_of_the_winning_width_without_rounding() {
        let mut table = Table::new(1, 2);
        table.cell(0, 0, [NONE, solid(1), NONE, solid(1)]);
        table.cell(0, 1, [NONE, solid(1), NONE, solid(7)]);
        let borders = table.resolve();
        let half = LayoutUnit::from_raw(32);
        assert_eq!(
            borders.cell_border_widths(&area(0, 0, 1, 1)),
            LogicalBoxStrut::new(half, px(3) + half, px(0), px(0))
        );
        assert_eq!(
            borders.cell_border_widths(&area(0, 1, 1, 1)),
            LogicalBoxStrut::new(px(3) + half, half, px(0), px(0))
        );
    }

    #[test]
    fn a_spanning_cell_uses_the_widest_border_on_each_side() {
        let mut table = Table::new(2, 3);
        table.add(TableBoxKind::Cell, area(0, 0, 2, 2), [solid(2); 4]);
        table.cell(0, 2, [solid(4); 4]);
        table.cell(1, 2, [solid(8); 4]);
        let borders = table.resolve();
        assert_eq!(
            borders.cell_border_widths(&area(0, 0, 2, 2)),
            LogicalBoxStrut::new(px(1), px(4), px(1), px(1))
        );
        assert_eq!(
            borders.cell_border_widths(&area(0, 2, 1, 1)),
            LogicalBoxStrut::new(px(2), px(2), px(2), px(4))
        );
    }

    // CSS Tables 3 §3.7.1.1: half the maximum width found on each side.
    #[test]
    fn the_table_uses_half_of_the_widest_border_on_each_side() {
        let mut table = Table::new(2, 2);
        table.cell(0, 0, [solid(4), NONE, NONE, solid(2)]);
        table.cell(0, 1, [solid(6), solid(2), NONE, NONE]);
        table.cell(1, 0, [NONE, NONE, solid(10), solid(8)]);
        table.cell(1, 1, [NONE, solid(12), NONE, NONE]);
        table.whole_grid(TableBoxKind::Table, [solid(2); 4]);
        assert_eq!(
            table.resolve().table_border_widths(),
            LogicalBoxStrut::new(px(4), px(6), px(3), px(5))
        );
    }

    // Measured in Chromium 147: `tests/fidelity/fixtures/collapsed-borders-v1`.
    #[test]
    fn a_table_without_cells_has_no_collapsed_borders() {
        for (rows, columns) in [(0, 0), (1, 0), (0, 2), (2, 2)] {
            let mut table = Table::new(rows, columns);
            for row in 0..rows {
                table.row(row, [solid(4); 4]);
            }
            for column in 0..columns {
                table.add(
                    TableBoxKind::Column,
                    area(0, column, rows, 1),
                    [solid(6); 4],
                );
            }
            for kind in [
                TableBoxKind::RowGroup,
                TableBoxKind::ColumnGroup,
                TableBoxKind::Table,
            ] {
                table.whole_grid(kind, [solid(10); 4]);
            }
            let borders = table.resolve();
            assert!(!borders.has_cells());
            assert_eq!(borders.dimensions(), GridDimensions { rows, columns });
            assert_eq!(borders.table_border_widths(), LogicalBoxStrut::zero());
            for line in 0..=rows {
                for column in 0..=columns {
                    assert_eq!(borders.border_at(row_line(line, column)), None);
                }
            }
            for line in 0..=columns {
                for row in 0..=rows {
                    assert_eq!(borders.border_at(column_line(line, row)), None);
                }
            }
        }
    }

    // Measured in Chromium 147: `tests/fidelity/fixtures/collapsed-borders-v1`.
    #[test]
    fn one_empty_cell_brings_the_border_of_the_table_back() {
        let mut table = Table::new(1, 1);
        table.cell(0, 0, [NONE; 4]);
        let owner = table.whole_grid(TableBoxKind::Table, [solid(10); 4]);
        let borders = table.resolve();
        assert!(borders.has_cells());
        let half = LogicalBoxStrut::new(px(5), px(5), px(5), px(5));
        assert_eq!(borders.table_border_widths(), half);
        assert_eq!(borders.cell_border_widths(&area(0, 0, 1, 1)), half);
        for segment in SINGLE_CELL_EDGES {
            let border = winner(&borders, segment);
            assert_eq!((border.owner, border.width), (owner, px(10)));
        }
    }

    #[test]
    fn boxes_that_do_not_describe_the_grid_are_rejected() {
        for misplaced in [
            area(0, 0, 3, 1),
            area(0, 1, 1, 2),
            area(2, 0, 1, 1),
            area(0, 0, 0, 1),
            area(0, 0, 1, 0),
        ] {
            for kind in [TableBoxKind::Cell, TableBoxKind::Column] {
                let mut table = Table::new(2, 2);
                table.cell(0, 0, [solid(1); 4]);
                table.add(kind, misplaced.clone(), [solid(1); 4]);
                assert_eq!(table.try_resolve(), Err(InvalidGrid::MisplacedBox(1)));
            }
        }
        for (rows, columns) in [(usize::MAX, 1), (usize::MAX / 2, 3)] {
            let mut table = Table::new(rows, columns);
            table.cell(0, 0, [solid(1); 4]);
            assert_eq!(table.try_resolve(), Err(InvalidGrid::TooLarge));
        }
    }

    #[test]
    fn nothing_is_drawn_outside_the_grid() {
        let mut table = Table::new(1, 2);
        table.cell(0, 0, [solid(1); 4]);
        table.whole_grid(TableBoxKind::Table, [solid(1); 4]);
        let borders = table.resolve();
        assert_eq!(
            borders.dimensions(),
            GridDimensions {
                rows: 1,
                columns: 2
            }
        );
        for outside in [
            row_line(0, 2),
            row_line(2, 0),
            column_line(3, 0),
            column_line(0, 1),
        ] {
            assert_eq!(borders.border_at(outside), None);
        }
    }

    fn tracks(
        columns: [(i32, bool); 3],
        rows: [(i32, bool); 3],
        inline_spacing: i32,
    ) -> (Vec<ColumnTrack>, Vec<RowTrack>) {
        let mut start = px(inline_spacing);
        let columns = columns
            .into_iter()
            .map(|(size, collapsed)| {
                let column = ColumnTrack {
                    start,
                    inline_size: px(size),
                    collapsed,
                };
                start = start + px(size) + px(inline_spacing);
                column
            })
            .collect();
        let rows = rows
            .into_iter()
            .map(|(size, collapsed)| RowTrack {
                block_size: px(size),
                collapsed,
            })
            .collect();
        (columns, rows)
    }

    // CSS Tables 3 §3.11.
    #[test]
    fn a_cell_box_covers_its_tracks_and_the_spacing_between_them() {
        let (columns, rows) = tracks(
            [(20, false), (30, false), (40, false)],
            [(5, false), (6, false), (7, false)],
            3,
        );
        let spacing = LogicalSize::new(px(3), px(2));
        for (cell, inline_offset, inline_size, block_size) in [
            (area(0, 0, 1, 1), 0, 20, 5),
            (area(1, 1, 1, 1), 23, 30, 6),
            (area(0, 0, 2, 2), 0, 53, 13),
            (area(1, 1, 2, 2), 23, 73, 15),
            (area(0, 0, 3, 3), 0, 96, 22),
        ] {
            let placement = locate_cell(&cell, &columns, &rows, spacing).unwrap();
            assert_eq!(
                placement.rect,
                LogicalRect::new(
                    LogicalOffset::new(px(inline_offset), px(0)),
                    LogicalSize::new(px(inline_size), px(block_size)),
                )
            );
            assert!(!placement.hidden);
        }
        for outside in [area(0, 2, 1, 2), area(3, 0, 1, 1), area(0, 0, 0, 1)] {
            assert_eq!(locate_cell(&outside, &columns, &rows, spacing), None);
        }
    }

    // CSS 2.2 §17.5.5 "Dynamic row and column effects".
    #[test]
    fn a_cell_is_hidden_when_all_its_columns_or_rows_are_collapsed() {
        let (columns, rows) = tracks(
            [(0, true), (0, true), (40, false)],
            [(5, false), (0, true), (0, true)],
            0,
        );
        for (cell, hidden) in [
            (area(0, 0, 1, 2), true),
            (area(0, 1, 1, 2), false),
            (area(1, 2, 2, 1), true),
            (area(0, 2, 2, 1), false),
            (area(0, 2, 1, 1), false),
        ] {
            let placement = locate_cell(&cell, &columns, &rows, LogicalSize::zero()).unwrap();
            assert_eq!(placement.hidden, hidden, "{cell:?}");
        }
    }

    fn fragment_rows(
        first_row: usize,
        boundaries: &[i32],
        first_row_is_cut: bool,
        last_row_is_cut: bool,
    ) -> FragmentRows {
        FragmentRows {
            first_row,
            boundaries: boundaries.iter().copied().map(px).collect(),
            first_row_is_cut,
            last_row_is_cut,
        }
    }

    fn sliced(mut rows: FragmentRows, consumed: i32, available: i32) -> FragmentRows {
        rows.narrow_to_slice(px(consumed), px(available));
        rows
    }

    #[test]
    fn a_slice_keeps_the_rows_it_reaches_and_marks_the_ones_it_cuts() {
        let source = fragment_rows(2, &[0, 10, 20, 30], false, false);
        for (consumed, available, expected) in [
            (15, 10, fragment_rows(3, &[0, 5, 10], true, true)),
            (0, 10, fragment_rows(2, &[0, 10], false, false)),
            (10, 10, fragment_rows(3, &[0, 10], false, false)),
            (0, 15, fragment_rows(2, &[0, 10, 15], false, true)),
            (15, 15, fragment_rows(3, &[0, 5, 15], true, false)),
            (12, 3, fragment_rows(3, &[0, 3], true, true)),
            (20, 40, fragment_rows(4, &[0, 10], false, false)),
        ] {
            assert_eq!(sliced(source.clone(), consumed, available), expected);
        }
    }

    #[test]
    fn a_slice_holding_the_whole_fragment_changes_nothing() {
        for source in [
            fragment_rows(1, &[0, 10, 20], false, false),
            fragment_rows(1, &[0, 4, 20], true, true),
            fragment_rows(1, &[0, 0], false, false),
        ] {
            assert_eq!(sliced(source.clone(), 0, 20), source);
            assert_eq!(sliced(source.clone(), 0, 90), source);
        }
    }

    #[test]
    fn a_slice_beside_the_fragment_leaves_no_rows() {
        let source = fragment_rows(1, &[0, 10, 20], true, true);
        for (consumed, available) in [(0, 0), (20, 5), (35, 0), (10, 0)] {
            let empty = sliced(source.clone(), consumed, available);
            assert_eq!(empty.boundaries, [px(0)]);
            assert!(!empty.first_row_is_cut && !empty.last_row_is_cut);
            assert_eq!(sliced(empty.clone(), 5, 5), empty);
        }
    }

    #[test]
    fn slicing_again_keeps_the_marks_of_ends_that_stay() {
        let source = fragment_rows(1, &[0, 5, 10, 20], true, true);
        assert_eq!(
            sliced(source.clone(), 0, 7),
            fragment_rows(1, &[0, 5, 7], true, true)
        );
        assert_eq!(
            sliced(source.clone(), 0, 5),
            fragment_rows(1, &[0, 5], true, false)
        );
        assert_eq!(
            sliced(source, 10, 10),
            fragment_rows(3, &[0, 10], false, true)
        );
    }

    #[test]
    fn consecutive_slices_hold_every_row_without_height_once() {
        let source = fragment_rows(0, &[0, 0, 10, 10, 20, 20], false, false);
        assert_eq!(
            sliced(source.clone(), 0, 10),
            fragment_rows(0, &[0, 0, 10, 10], false, false)
        );
        assert_eq!(
            sliced(source, 10, 10),
            fragment_rows(3, &[0, 10, 10], false, false)
        );
    }
}
