//! Table span attributes: `colspan` and `rowspan` on `td` and `th`, and
//! `span` on `col` and `colgroup`.
//!
//! The HTML Standard gives each attribute one numeric reading, shared by its
//! IDL reflection (section 4.9, "Tabular data": the `[ReflectDefault]` and
//! `[ReflectRange]` annotations of `HTMLTableColElement` and
//! `HTMLTableCellElement`) and by layout (section 4.9.12.1, "Forming a
//! table"). The engine therefore parses an attribute once, when it changes,
//! and stores the result in the node's `table_col_span` or `table_row_span`.
//! Table layout and the getters below both read those fields, so a generic
//! attribute change, a typed setter and a cloned node cannot disagree.
//!
//! A stored row span of zero means "the rest of the row group". Table layout
//! resolves it, and cuts every longer span off at the end of the group,
//! because only layout knows the group's rows.

use crate::{Engine, EngineError, NodeHandle};
use div_dom::{ElementTag, NodeData, NodeId};

/// The span of an element whose attribute is absent or does not parse:
/// `ReflectDefault=1` in both IDL interfaces, and the "let span be 1" steps of
/// "Forming a table".
const DEFAULT_SPAN: u32 = 1;

/// The largest number a setter writes as given. Setting a larger one writes
/// [`DEFAULT_SPAN`], as `native_table_spans.rs` records for Chromium 147.
const MAX_REFLECTED_SPAN: u32 = i32::MAX.unsigned_abs();

/// The table axis that a span attribute extends its element along.
#[derive(Clone, Copy)]
enum SpanAxis {
    Column,
    Row,
}

impl SpanAxis {
    /// The content attribute that spans an element of kind `tag` along this
    /// axis, or `None` if the kind has no such attribute. From the "Content
    /// attributes" lists of the `colgroup`, `col`, `td` and `th` elements.
    fn attribute_name(self, tag: ElementTag) -> Option<&'static str> {
        match (self, tag) {
            (Self::Column, ElementTag::TableCell | ElementTag::TableHeaderCell) => Some("colspan"),
            (Self::Column, ElementTag::TableColumn | ElementTag::TableColumnGroup) => Some("span"),
            (Self::Row, ElementTag::TableCell | ElementTag::TableHeaderCell) => Some("rowspan"),
            _ => None,
        }
    }

    /// The axis that attribute `name` controls on an element of kind `tag`.
    /// `name` is ASCII-lowercase.
    fn of_attribute(tag: ElementTag, name: &str) -> Option<Self> {
        [Self::Column, Self::Row]
            .into_iter()
            .find(|axis| axis.attribute_name(tag) == Some(name))
    }

    /// The smallest and largest span: `ReflectRange=(1, 1000)` for `colSpan`
    /// and `span`, and `ReflectRange=(0, 65534)` for `rowSpan`.
    fn limits(self) -> (u32, u32) {
        match self {
            Self::Column => (1, 1000),
            Self::Row => (0, 65534),
        }
    }

    /// The span that an attribute value stands for, as "Forming a table"
    /// computes it. `None` is an absent attribute.
    fn span_from_attribute(self, value: Option<&str>) -> u32 {
        let (min, max) = self.limits();
        value
            .and_then(parse_non_negative_integer)
            .map_or(DEFAULT_SPAN, |span| span.clamp(min, max))
    }

    fn stored(self, node: &NodeData) -> u32 {
        match self {
            Self::Column => node.table_col_span,
            Self::Row => node.table_row_span,
        }
    }

    fn stored_mut(self, node: &mut NodeData) -> &mut u32 {
        match self {
            Self::Column => &mut node.table_col_span,
            Self::Row => &mut node.table_row_span,
        }
    }

    /// The error for an element kind that cannot span along this axis.
    fn unsupported(self) -> EngineError {
        EngineError::InvalidInput(match self {
            Self::Column => "only td, th, col and colgroup elements have a column span",
            Self::Row => "only td and th elements have a row span",
        })
    }
}

/// The HTML Standard's "rules for parsing non-negative integers" (section
/// 2.3.4.2, over the "rules for parsing integers" in 2.3.4.1). Characters
/// after the digits are ignored, a leading `+` is accepted, and `-0` is zero.
/// `None` is the rules' error.
///
/// The rules put no bound on the number. A number too large for `u32` becomes
/// `u32::MAX`, which is above every span limit and so clamps the same way.
fn parse_non_negative_integer(input: &str) -> Option<u32> {
    let input = input.trim_start_matches(|c: char| c.is_ascii_whitespace());
    let (negative, unsigned) = match input.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, input.strip_prefix('+').unwrap_or(input)),
    };
    let mut digits = unsigned.bytes().take_while(u8::is_ascii_digit).peekable();
    digits.peek()?;
    let magnitude = digits.fold(0_u32, |number, digit| {
        number
            .saturating_mul(10)
            .saturating_add(u32::from(digit - b'0'))
    });
    (!negative || magnitude == 0).then_some(magnitude)
}

impl Engine {
    /// Store the span that attribute `name` now gives `node`. `name` is
    /// ASCII-lowercase, and `value` is `None` once the attribute is removed.
    ///
    /// Returns whether the stored span changed, and with it possibly the
    /// table's geometry. An attribute that is not a span attribute of this
    /// element kind changes nothing, nor does a new spelling of the same span.
    pub(crate) fn sync_table_span_attribute(
        &mut self,
        node: NodeId,
        name: &str,
        value: Option<&str>,
    ) -> bool {
        let data = self.document.node_mut(node);
        let Some(axis) = SpanAxis::of_attribute(data.tag, name) else {
            return false;
        };
        let span = axis.span_from_attribute(value);
        std::mem::replace(axis.stored_mut(data), span) != span
    }

    /// The number of columns an element spans: `colSpan` of a `td` or `th`,
    /// or `span` of a `col` or `colgroup`. Attribute values are clamped to
    /// 1..=1000, and a missing or invalid one gives 1 (HTML Standard, section
    /// 4.9.12.1, "Forming a table").
    ///
    /// Fails with [`EngineError::InvalidInput`] for any other element kind.
    pub fn column_span(&self, handle: NodeHandle) -> Result<u32, EngineError> {
        self.reflected_span(handle, SpanAxis::Column)
    }

    /// Set the `colspan` attribute of a `td` or `th`, or the `span` attribute
    /// of a `col` or `colgroup`, as [`Engine::set_attribute`] would.
    ///
    /// The attribute keeps the number given, while [`Engine::column_span`]
    /// reads it back within its limits. A number above `i32::MAX` is written
    /// as the default, 1.
    ///
    /// Fails with [`EngineError::InvalidInput`] for any other element kind.
    pub fn set_column_span(&mut self, handle: NodeHandle, value: u32) -> Result<(), EngineError> {
        self.set_reflected_span(handle, SpanAxis::Column, value)
    }

    /// The number of rows a `td` or `th` spans: its `rowSpan`. Attribute
    /// values are clamped to 0..=65534, and a missing or invalid one gives 1.
    /// Zero spans the remaining rows of the row group (HTML Standard, section
    /// 4.9.11, "Attributes common to td and th elements").
    ///
    /// Fails with [`EngineError::InvalidInput`] for any other element kind.
    pub fn row_span(&self, handle: NodeHandle) -> Result<u32, EngineError> {
        self.reflected_span(handle, SpanAxis::Row)
    }

    /// Set the `rowspan` attribute of a `td` or `th`, as
    /// [`Engine::set_attribute`] would.
    ///
    /// The attribute keeps the number given, while [`Engine::row_span`] reads
    /// it back within its limits. A number above `i32::MAX` is written as the
    /// default, 1.
    ///
    /// Fails with [`EngineError::InvalidInput`] for any other element kind.
    pub fn set_row_span(&mut self, handle: NodeHandle, value: u32) -> Result<(), EngineError> {
        self.set_reflected_span(handle, SpanAxis::Row, value)
    }

    fn reflected_span(&self, handle: NodeHandle, axis: SpanAxis) -> Result<u32, EngineError> {
        let node = self.document.node(self.resolve(handle)?);
        if axis.attribute_name(node.tag).is_none() {
            return Err(axis.unsupported());
        }
        Ok(axis.stored(node))
    }

    fn set_reflected_span(
        &mut self,
        handle: NodeHandle,
        axis: SpanAxis,
        value: u32,
    ) -> Result<(), EngineError> {
        let node = self.document.node(self.resolve(handle)?);
        let name = axis
            .attribute_name(node.tag)
            .ok_or_else(|| axis.unsupported())?;
        let value = if value > MAX_REFLECTED_SPAN {
            DEFAULT_SPAN
        } else {
            value
        };
        self.set_attribute(handle, name, value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FontCollection, RendererNodeState, ViewportMetrics};
    use div_style::{parse_literal, StyleProperty};

    const CELLS: [ElementTag; 2] = [ElementTag::TableCell, ElementTag::TableHeaderCell];
    const COLUMNS: [ElementTag; 2] = [ElementTag::TableColumn, ElementTag::TableColumnGroup];

    fn engine() -> Engine {
        Engine::new_with_font_collection(
            ViewportMetrics::from_logical_size(320.0, 240.0, 1.0).unwrap(),
            FontCollection::deterministic_test(),
        )
        .unwrap()
    }

    fn append(engine: &mut Engine, parent: NodeHandle, tag: ElementTag) -> NodeHandle {
        let child = engine.create_native_element(tag).unwrap();
        engine.append_child(parent, child).unwrap();
        child
    }

    fn style(engine: &mut Engine, node: NodeHandle, property: StyleProperty, value: &str) {
        engine
            .set_property(node, property, parse_literal(property, value).unwrap())
            .unwrap();
    }

    /// A table without spacing, with one `tbody` per entry of `groups`. Each
    /// number in an entry is a row of that many 10px square cells. Returns
    /// the cells in tree order.
    fn table(engine: &mut Engine, groups: &[&[usize]]) -> Vec<NodeHandle> {
        let root = engine.root();
        let table = append(engine, root, ElementTag::Table);
        style(engine, table, StyleProperty::BorderSpacing, "0px");
        let mut cells = Vec::new();
        for rows in groups {
            let group = append(engine, table, ElementTag::TableBody);
            for &count in *rows {
                let row = append(engine, group, ElementTag::TableRow);
                style(engine, row, StyleProperty::Height, "10px");
                for _ in 0..count {
                    let cell = append(engine, row, ElementTag::TableCell);
                    style(engine, cell, StyleProperty::Width, "10px");
                    style(engine, cell, StyleProperty::Height, "10px");
                    cells.push(cell);
                }
            }
        }
        cells
    }

    #[test]
    fn non_negative_integers_follow_the_html_parsing_rules() {
        for (input, expected) in [
            ("0", Some(0)),
            ("7", Some(7)),
            ("0012", Some(12)),
            ("+3", Some(3)),
            ("-0", Some(0)),
            ("-000tail", Some(0)),
            (" \t\n\u{c}\r5", Some(5)),
            ("5 6", Some(5)),
            ("5.9", Some(5)),
            ("4px", Some(4)),
            ("4294967295", Some(u32::MAX)),
            ("4294967296", Some(u32::MAX)),
            ("99999999999999999999999", Some(u32::MAX)),
            ("", None),
            ("  ", None),
            ("+", None),
            ("-", None),
            ("+-1", None),
            ("--1", None),
            ("+ 1", None),
            ("- 1", None),
            ("-1", None),
            ("-99999999999999999999999", None),
            ("x1", None),
            (".5", None),
            // Neither a no-break space nor a vertical tab is ASCII whitespace.
            ("\u{a0}1", None),
            ("\u{b}1", None),
            // Only ASCII digits count.
            ("\u{663}", None),
            ("1\u{663}", Some(1)),
        ] {
            assert_eq!(parse_non_negative_integer(input), expected, "{input:?}");
        }
    }

    #[test]
    fn spans_default_to_one_and_clamp_to_each_axis() {
        for (value, column, row) in [
            (None, 1, 1),
            (Some(""), 1, 1),
            (Some("-2"), 1, 1),
            (Some("0"), 1, 0),
            (Some("1000"), 1000, 1000),
            (Some("1001"), 1000, 1001),
            (Some("65534"), 1000, 65534),
            (Some("65535"), 1000, 65534),
            (Some("4294967296"), 1000, 65534),
        ] {
            assert_eq!(SpanAxis::Column.span_from_attribute(value), column);
            assert_eq!(SpanAxis::Row.span_from_attribute(value), row);
        }
    }

    #[test]
    fn each_element_kind_reads_only_its_own_span_attributes() {
        let mut engine = engine();
        for tag in CELLS.into_iter().chain(COLUMNS) {
            let node = engine.create_native_element(tag).unwrap();
            for name in ["colspan", "rowspan", "span"] {
                engine.set_attribute(node, name, "4").unwrap();
            }
            assert_eq!(engine.column_span(node), Ok(4));
            let data = engine.document.node(engine.resolve(node).unwrap());
            let cell = CELLS.contains(&tag);
            assert_eq!(data.table_row_span, if cell { 4 } else { 1 });

            let (own, foreign) = if cell {
                ("ColSpan", "span")
            } else {
                ("Span", "colspan")
            };
            assert_eq!(engine.remove_attribute(node, foreign), Ok(true));
            assert_eq!(engine.column_span(node), Ok(4));
            assert_eq!(engine.remove_attribute(node, own), Ok(true));
            assert_eq!(engine.column_span(node), Ok(1));
        }

        let row = engine.create_native_element(ElementTag::TableRow).unwrap();
        for name in ["colspan", "rowspan", "span"] {
            engine.set_attribute(row, name, "4").unwrap();
        }
        let data = engine.document.node(engine.resolve(row).unwrap());
        assert_eq!((data.table_col_span, data.table_row_span), (1, 1));
    }

    #[test]
    fn setters_write_the_attribute_and_getters_apply_the_limits() {
        let mut engine = engine();
        let largest = i32::MAX.unsigned_abs();
        for tag in CELLS.into_iter().chain(COLUMNS) {
            let node = engine.create_native_element(tag).unwrap();
            let name = if CELLS.contains(&tag) {
                "colspan"
            } else {
                "span"
            };
            for (value, written, reflected) in [
                (0, 0, 1),
                (2, 2, 2),
                (1001, 1001, 1000),
                (largest, largest, 1000),
                (largest + 1, 1, 1),
                (u32::MAX, 1, 1),
            ] {
                engine.set_column_span(node, value).unwrap();
                let written = written.to_string();
                assert_eq!(engine.attribute(node, name), Ok(Some(written.as_str())));
                assert_eq!(engine.column_span(node), Ok(reflected));
            }
        }
        for tag in CELLS {
            let node = engine.create_native_element(tag).unwrap();
            for (value, written, reflected) in [
                (0, 0, 0),
                (2, 2, 2),
                (65535, 65535, 65534),
                (largest, largest, 65534),
                (largest + 1, 1, 1),
                (u32::MAX, 1, 1),
            ] {
                engine.set_row_span(node, value).unwrap();
                let written = written.to_string();
                assert_eq!(
                    engine.attribute(node, "rowspan"),
                    Ok(Some(written.as_str()))
                );
                assert_eq!(engine.row_span(node), Ok(reflected));
            }
        }
    }

    #[test]
    fn unsupported_kinds_and_foreign_handles_fail_without_a_change() {
        let mut engine = engine();
        for tag in [ElementTag::Div, ElementTag::TableRow, ElementTag::Text] {
            let node = engine.create_native_element(tag).unwrap();
            let column = Err(SpanAxis::Column.unsupported());
            assert_eq!(engine.column_span(node), column);
            assert_eq!(engine.set_column_span(node, 2), column.map(|_: u32| ()));
            let row = Err(SpanAxis::Row.unsupported());
            assert_eq!(engine.row_span(node), row);
            assert_eq!(engine.set_row_span(node, 2), row.map(|_: u32| ()));
            assert_eq!(engine.attributes(node), Ok(Vec::new()));
        }
        for tag in COLUMNS {
            let node = engine.create_native_element(tag).unwrap();
            assert_eq!(engine.row_span(node), Err(SpanAxis::Row.unsupported()));
            assert_eq!(
                engine.set_row_span(node, 2),
                Err(SpanAxis::Row.unsupported())
            );
            assert_eq!(engine.attributes(node), Ok(Vec::new()));
        }

        let mut other = self::engine();
        let foreign = other.create_native_element(ElementTag::TableCell).unwrap();
        assert_eq!(engine.column_span(foreign), Err(EngineError::WrongDocument));
        assert_eq!(
            engine.set_row_span(foreign, 2),
            Err(EngineError::WrongDocument)
        );
    }

    #[test]
    fn only_a_changed_span_invalidates_intrinsic_sizes() {
        let mut engine = engine();
        let cell = engine.create_native_element(ElementTag::TableCell).unwrap();
        for (value, changes) in [
            ("1", false),
            ("2", true),
            ("+2 columns", false),
            ("1000", true),
            ("1001", false),
            ("none", true),
        ] {
            let before = engine.dirty_generations().intrinsic;
            engine.set_attribute(cell, "colspan", value).unwrap();
            assert_eq!(
                engine.dirty_generations().intrinsic - before,
                u64::from(changes),
                "{value:?}"
            );
        }
        engine.set_row_span(cell, 0).unwrap();
        let before = engine.dirty_generations().intrinsic;
        engine.remove_attribute(cell, "rowspan").unwrap();
        assert_eq!(engine.dirty_generations().intrinsic, before + 1);
        engine.remove_attribute(cell, "colspan").unwrap();
        assert_eq!(engine.dirty_generations().intrinsic, before + 1);
    }

    #[test]
    fn getters_report_the_state_layout_reads() {
        let mut engine = engine();
        let cell = engine.create_native_element(ElementTag::TableCell).unwrap();
        for state in [
            RendererNodeState::TableColumnSpan(3),
            RendererNodeState::TableRowSpan(0),
        ] {
            engine.set_renderer_node_state(cell, state).unwrap();
        }
        assert_eq!(engine.column_span(cell), Ok(3));
        assert_eq!(engine.row_span(cell), Ok(0));

        engine.set_attribute(cell, "colspan", "2").unwrap();
        let clone = engine.clone_subtree(cell).unwrap();
        engine.set_attribute(cell, "colspan", "5").unwrap();
        assert_eq!(engine.column_span(clone), Ok(2));
        assert_eq!(engine.row_span(clone), Ok(0));
    }

    #[test]
    fn column_spans_move_the_following_cell_until_removed() {
        let mut engine = engine();
        let cells = table(&mut engine, &[&[2, 3]]);
        let before = engine.bounds(cells[0]).unwrap().unwrap();
        let next_before = engine.bounds(cells[1]).unwrap().unwrap();
        engine.set_column_span(cells[0], 2).unwrap();
        let after = engine.bounds(cells[0]).unwrap().unwrap();
        let next_after = engine.bounds(cells[1]).unwrap().unwrap();
        assert_eq!(after.width, before.width * 2.0);
        assert_eq!(next_after.x, next_before.x + before.width);
        engine.remove_attribute(cells[0], "colspan").unwrap();
        assert_eq!(engine.bounds(cells[0]), Ok(Some(before)));
        assert_eq!(engine.bounds(cells[1]), Ok(Some(next_before)));
    }

    #[test]
    fn zero_and_long_row_spans_end_with_the_row_group() {
        for span in [0, 9] {
            let mut engine = engine();
            let cells = table(&mut engine, &[&[1, 2], &[1]]);
            let before = engine.bounds(cells[0]).unwrap().unwrap();
            engine.set_row_span(cells[0], span).unwrap();
            let after = engine.bounds(cells[0]).unwrap().unwrap();
            assert_eq!(after.height, before.height * 2.0);
            let next_group = engine.bounds(cells[3]).unwrap().unwrap();
            assert_eq!(next_group.y, after.y + after.height);
            engine.remove_attribute(cells[0], "rowspan").unwrap();
            assert_eq!(engine.bounds(cells[0]), Ok(Some(before)));
        }
    }
}
