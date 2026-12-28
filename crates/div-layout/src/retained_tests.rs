//! Generated documents changed at random and laid out through a cache.
//! [`LayoutCache::layout`] compares each layout with a full one in tests.

use div_dom::{
    Document, ElementTag, FormControlRole, NodeId, ReplacedContent, ReplacedResourceKind,
    TopLayerBox,
};
use div_geometry::{LayoutUnit, Length};
use div_style::*;

use crate::inline::mixed_text_corpus::{self, inherit, Choices, TEXTS};
use crate::{ConstraintSpace, LayoutCache};

const DISPLAYS: [Display; 17] = [
    Display::Block,
    Display::Block,
    Display::Block,
    Display::Flex,
    Display::Flex,
    Display::Grid,
    Display::Table,
    Display::Inline,
    Display::InlineBlock,
    Display::InlineBlock,
    Display::InlineFlex,
    Display::InlineGrid,
    Display::InlineTable,
    Display::FlowRoot,
    Display::ListItem,
    Display::Contents,
    Display::None,
];

/// Parts of a table wherever they stand, beside the boxes that hold them.
const STRAY_PARTS: [Display; 16] = [
    Display::TableCell,
    Display::TableCell,
    Display::TableCell,
    Display::TableCell,
    Display::TableCaption,
    Display::TableRow,
    Display::TableRowGroup,
    Display::Table,
    Display::Block,
    Display::Block,
    Display::Block,
    Display::Block,
    Display::InlineBlock,
    Display::Flex,
    Display::Grid,
    Display::ListItem,
];

pub(crate) struct Page {
    /// Take displays from [`STRAY_PARTS`] and give many boxes columns.
    nested: bool,
    pub(crate) doc: Document,
    choices: Choices,
    width: i32,
}

impl Page {
    /// Columns in columns, two levels inside the first.
    pub(crate) fn of_columns(seed: u64) -> Self {
        let mut page = Page {
            nested: true,
            doc: Document::new_with_font_collection(div_text::FontCollection::deterministic_test()),
            choices: Choices(seed),
            width: 420,
        };
        let root = page.doc.root();
        // A box that no change removes: it is no plain `div`.
        page.add(root, ElementTag::Span, Display::Block);
        page.add_columns(root, 2);
        page
    }

    fn display(&mut self) -> Display {
        if self.nested {
            self.choices.of(&STRAY_PARTS)
        } else {
            self.choices.of(&DISPLAYS)
        }
    }

    fn length(&mut self) -> Length {
        match self.choices.below(9) {
            0 | 1 => Length::auto(),
            2 => Length::px(0.0),
            3 => Length::percent(50.0),
            4 => Length::percent(100.0),
            5 => Length::px(17.25),
            6 => Length::px(60.0),
            7 => Length::min_content(),
            _ => Length::px(140.0),
        }
    }

    fn edge(&mut self) -> Length {
        self.choices.of(&[
            Length::px(0.0),
            Length::px(3.0),
            Length::px(11.5),
            Length::percent(5.0),
        ])
    }

    fn add(&mut self, parent: NodeId, tag: ElementTag, display: Display) -> NodeId {
        let id = self.doc.create_node(tag);
        let inherited = self.doc.node(parent).style.clone();
        self.doc.update_resolved_style(id, |style| {
            inherit(style, &inherited);
            style.display = display;
        });
        self.doc.append_child(parent, id);
        id
    }

    fn add_text(&mut self, parent: NodeId) {
        let id = self.add(parent, ElementTag::Text, Display::Inline);
        self.doc.node_mut(id).text = Some(self.choices.of(&TEXTS).to_owned());
    }

    /// A one-line text field or a textarea, with a value.
    fn add_text_control(&mut self, parent: NodeId) {
        let (tag, role) = self.choices.of(&[
            (ElementTag::Input, FormControlRole::TextInput),
            (ElementTag::TextArea, FormControlRole::TextArea),
            (ElementTag::TextArea, FormControlRole::TextArea),
        ]);
        let control = self.add(parent, tag, Display::InlineBlock);
        self.doc.node_mut(control).form_control = Some(role);
        self.doc.update_resolved_style(control, |style| {
            (style.width, style.height) = (Length::px(90.0), Length::px(40.0));
            (style.overflow_x, style.overflow_y) = (Overflow::Auto, Overflow::Auto);
        });
        let value = self.choices.of(&TEXTS);
        self.doc.set_attribute(control, "value", value);
    }

    /// A box with some content, `depth` boxes deep at most.
    fn add_box(&mut self, parent: NodeId, depth: usize) {
        if depth == 0 || self.choices.one_in(4) {
            return self.add_text(parent);
        }
        if self.choices.one_in(12) {
            let image = self.add(parent, ElementTag::Image, Display::Inline);
            return self.doc.set_replaced_content(
                image,
                Some(ReplacedContent {
                    resource: ReplacedResourceKind::TransparentCanvas,
                    intrinsic_width: Some(40.0),
                    intrinsic_height: Some(20.0),
                    intrinsic_ratio: Some((2.0, 1.0)),
                }),
            );
        }
        if self.choices.one_in(16) {
            return self.add_text_control(parent);
        }
        if self.choices.one_in(12) {
            let table = self.add(parent, ElementTag::Table, Display::Table);
            for _ in 0..1 + self.choices.below(3) {
                let row = self.add(table, ElementTag::TableRow, Display::TableRow);
                for _ in 0..1 + self.choices.below(3) {
                    let cell = self.add(row, ElementTag::TableCell, Display::TableCell);
                    self.add_box(cell, depth - 1);
                }
            }
            return;
        }
        let display = self.display();
        let tag = if self.choices.one_in(12) {
            ElementTag::Fieldset
        } else {
            ElementTag::Div
        };
        let node = self.add(parent, tag, display);
        for _ in 0..self.choices.below(4) {
            self.change_style(node);
        }
        if self.nested && self.choices.one_in(3) {
            let count = 1 + self.choices.below(3) as u32;
            let fill = self.choices.of(&[ColumnFill::Balance, ColumnFill::Auto]);
            self.doc.update_resolved_style(node, |style| {
                style.column_count = Some(count);
                style.column_fill = fill;
            });
        }
        if self.nested && self.choices.one_in(3) {
            // Neighbours in a table share these borders.
            let width = self.choices.of(&[1, 4, 9]);
            self.doc.update_resolved_style(node, |style| {
                style.border_collapse = BorderCollapse::Collapse;
                (style.border_left_width, style.border_bottom_width) = (width, width);
                style.border_left_style = BorderStyle::Solid;
                style.border_bottom_style = BorderStyle::Solid;
            });
        }
        for _ in 0..1 + self.choices.below(4) {
            self.add_box(node, depth - 1);
        }
    }

    /// Columns around rows, text, plain boxes and `depth` more levels of
    /// columns, with the breaks and heights that a column layout looks at.
    fn add_columns(&mut self, parent: NodeId, depth: usize) {
        let columns = self.add(parent, ElementTag::Div, Display::Block);
        let count = 1 + self.choices.below(3) as u32;
        let fill = self.choices.of(&[ColumnFill::Balance, ColumnFill::Auto]);
        let height = self.choices.of(&[None, None, Some(60.0), Some(130.0)]);
        let is_limit = self.choices.one_in(2);
        self.doc.update_resolved_style(columns, |style| {
            style.column_count = Some(count);
            style.column_fill = fill;
            match height.map(Length::px) {
                Some(height) if is_limit => style.max_height = height,
                Some(height) => style.height = height,
                None => {}
            }
        });
        if self.choices.one_in(2) {
            self.change_break(columns);
        }
        for _ in 0..1 + self.choices.below(4) {
            match self.choices.below(8) {
                0..=2 if depth > 0 => self.add_columns(columns, depth - 1),
                3 if depth > 0 => {
                    let display = self.choices.of(&[
                        Display::Block,
                        Display::Flex,
                        Display::Grid,
                        Display::TableCell,
                    ]);
                    let holder = self.add(columns, ElementTag::Div, display);
                    self.add_columns(holder, depth - 1);
                    self.change_break(holder);
                }
                4 => {
                    let lines = self.add(columns, ElementTag::Div, Display::Block);
                    self.add_text(lines);
                    self.change_break(lines);
                }
                _ => {
                    let row = self.add(columns, ElementTag::Div, Display::Block);
                    let height = self.choices.of(&[7.0, 18.0, 45.0, 200.0]);
                    self.doc
                        .update_resolved_style(row, |style| style.height = Length::px(height));
                    if self.choices.one_in(3) {
                        self.change_break(row);
                    }
                }
            }
        }
    }

    /// Change one property that says where a box or its lines may break.
    fn change_break(&mut self, node: NodeId) {
        let pick = self.choices.below(13);
        let value = self.choices.of(&[
            BreakValue::Auto,
            BreakValue::Avoid,
            BreakValue::Column,
            BreakValue::AvoidColumn,
        ]);
        let flag = self.choices.one_in(2);
        let lines = 1 + self.choices.below(4) as u32;
        let height = self.choices.of(&[13.0, 40.0, 95.0, 260.0]);
        let edge = self.edge();
        self.doc.update_resolved_style(node, |style| match pick {
            0 => style.break_before = value,
            1 => style.break_after = value,
            2 => {
                style.break_inside = if flag {
                    BreakInside::Avoid
                } else {
                    BreakInside::Auto
                }
            }
            3 => {
                style.column_span = if flag {
                    ColumnSpan::All
                } else {
                    ColumnSpan::None
                }
            }
            4 => (style.orphans, style.widows) = (lines, 5 - lines),
            5 => {
                style.box_decoration_break = if flag {
                    BoxDecorationBreak::Clone
                } else {
                    BoxDecorationBreak::Slice
                };
                style.padding_top = edge;
                style.padding_bottom = edge;
            }
            6 => style.column_gap = Some(edge),
            7 => style.column_count = Some(lines),
            8 => style.column_width = flag.then_some(Length::px(height)),
            9 => {
                style.column_fill = if flag {
                    ColumnFill::Auto
                } else {
                    ColumnFill::Balance
                }
            }
            10 | 11 => style.height = Length::px(height),
            _ => style.max_height = Length::px(height),
        });
    }

    /// Change one property of a box.
    fn change_style(&mut self, node: NodeId) {
        if self.nested && self.choices.one_in(2) {
            return self.change_break(node);
        }
        let pick = self.choices.below(53);
        let (length, edge) = (self.length(), self.edge());
        let display = self.display();
        let position = self.choices.of(&[
            Position::Static,
            Position::Relative,
            Position::Absolute,
            Position::Fixed,
            Position::Sticky,
        ]);
        let float = self.choices.of(&[Float::None, Float::Left, Float::Right]);
        let overflow = self.choices.of(&[
            Overflow::Visible,
            Overflow::Hidden,
            Overflow::Auto,
            Overflow::Scroll,
        ]);
        let number = self.choices.of(&[0.0, 1.0, 2.5]);
        let flag = self.choices.one_in(2);
        let is_cell = self.doc.node(node).style.display.is_table_part();
        self.doc.update_resolved_style(node, |style| match pick {
            0..=2 => style.width = length,
            3..=5 => style.height = length,
            6 => style.min_width = length,
            7 => style.min_height = length,
            8 if !length.is_auto() => style.max_width = length,
            9 if !length.is_auto() => style.max_height = length,
            10 => style.margin_top = edge,
            11 => style.margin_bottom = edge,
            12 => style.margin_left = if flag { Length::auto() } else { edge },
            13 => style.padding_top = edge,
            14 => style.padding_left = edge,
            15 => {
                style.border_top_width = 2;
                style.border_top_style = BorderStyle::Solid;
            }
            16 | 17 if !is_cell => style.display = display,
            18 | 19 if !is_cell => style.position = position,
            20 => style.top = length,
            21 => style.left = length,
            22 | 23 if !is_cell => style.float = float,
            24 => (style.overflow_x, style.overflow_y) = (overflow, overflow),
            25 => style.flex_grow = number,
            26 => style.flex_basis = length,
            27 => {
                style.flex_direction = if flag {
                    FlexDirection::Column
                } else {
                    FlexDirection::Row
                }
            }
            28 => {
                style.flex_wrap = if flag {
                    FlexWrap::Wrap
                } else {
                    FlexWrap::Nowrap
                }
            }
            29 => style.font_size = if flag { 11.0 } else { 19.0 },
            30 => style.line_height = LineHeight::Length(if flag { 14.0 } else { 27.0 }),
            31 => style.direction = if flag { Direction::Rtl } else { Direction::Ltr },
            32 => {
                style.writing_mode = if flag {
                    WritingMode::VerticalRl
                } else {
                    WritingMode::HorizontalTb
                }
            }
            33 => style.column_count = flag.then_some(2),
            34 => style.background_color = if flag { Color::RED } else { Color::BLUE },
            35 => {
                style.box_sizing = if flag {
                    BoxSizing::BorderBox
                } else {
                    BoxSizing::ContentBox
                }
            }
            36 => style.clear = if flag { Clear::Both } else { Clear::None },
            37 => {
                style.text_align = if flag {
                    TextAlign::Center
                } else {
                    TextAlign::Start
                }
            }
            38 => style.row_gap = Some(edge),
            39 => style.opacity = if flag { 0.5 } else { 1.0 },
            40 | 41 => {
                style.native_transform =
                    flag.then(|| TransformList(vec![TransformOperation::Scale(1.0 + number, 2.0)]));
            }
            42 => {
                style.native_transform = flag.then(|| {
                    TransformList(vec![TransformOperation::Rotate3d {
                        x: 0.0,
                        y: 1.0,
                        z: 0.0,
                        degrees: 40.0,
                    }])
                });
            }
            45 => {
                style.box_shadow = vec![BoxShadow {
                    offset_x: 0.0,
                    offset_y: number,
                    blur_radius: 4.0,
                    spread_radius: if flag { 3.0 } else { 0.0 },
                    color: Color::RED,
                    inset: false,
                }]
            }
            46 => style.border_top_color = if flag { Color::RED } else { Color::BLUE }.into(),
            47 => {
                style.text_overflow = if flag {
                    TextOverflow::Ellipsis
                } else {
                    TextOverflow::Clip
                };
                style.white_space = WhiteSpace::Nowrap;
                style.overflow_x = Overflow::Hidden;
            }
            48 => {
                style.line_clamp = if flag {
                    LineClamp::Lines(2)
                } else {
                    LineClamp::None
                }
            }
            43 | 44 => {
                style.perspective = if flag {
                    Length::px(300.0 + number)
                } else {
                    Length::none()
                };
            }
            49..=51 => {
                style.display = Display::ListItem;
                style.list_style_type = if flag {
                    ListStyleType::LowerRoman
                } else {
                    ListStyleType::Decimal
                };
                style.list_style_position = ListStylePosition::Inside;
            }
            _ => style.vertical_align = VerticalAlign::Middle,
        });
    }

    /// Every node in the tree but the root.
    fn nodes(&self) -> Vec<NodeId> {
        let mut nodes = Vec::new();
        let mut pending = vec![self.doc.root()];
        while let Some(node) = pending.pop() {
            nodes.push(node);
            pending.extend(self.doc.children(node));
        }
        nodes.split_off(1)
    }

    fn is_inside(&self, mut node: NodeId, ancestor: NodeId) -> bool {
        while !node.is_none() {
            if node == ancestor {
                return true;
            }
            node = self.doc.node(node).parent;
        }
        false
    }

    /// One change an application could make.
    pub(crate) fn change(&mut self) -> String {
        let nodes = self.nodes();
        let node = self.choices.of(&nodes);
        let data = self.doc.node(node);
        if let Some(text) = &data.text {
            let mut text = text.clone();
            text.push_str("a word");
            if self.choices.one_in(3) {
                text = self.choices.of(&TEXTS).to_owned();
            }
            self.doc.node_mut(node).text = Some(text);
            return format!("text of {node:?}");
        }
        if data.form_control.is_some() && self.choices.one_in(2) {
            let mut value = self.doc.attribute(node, "value").unwrap_or("").to_owned();
            value.push_str(self.choices.of(&TEXTS));
            self.doc.set_attribute(node, "value", value);
            return format!("value of {node:?}");
        }
        let is_plain = data.tag == ElementTag::Div;
        match self.choices.below(18) {
            16 | 17 => {
                let next = self.doc.node(node).next_sibling;
                if !next.is_none() {
                    self.doc.detach(next);
                    self.doc.insert_before(node, next);
                }
                format!("swapped {node:?} with the box after it")
            }
            0 if is_plain => {
                self.add_box(node, 2);
                format!("new child of {node:?}")
            }
            1 if is_plain => {
                self.doc.detach(node);
                format!("removed {node:?}")
            }
            2 if is_plain => {
                let to = self.choices.of(&nodes);
                if self.doc.node(to).tag == ElementTag::Div && !self.is_inside(to, node) {
                    self.doc.detach(node);
                    self.doc.prepend_child(to, node);
                }
                format!("moved {node:?} into {to:?}")
            }
            3 => {
                let offset = self.choices.of(&[0.0, 7.0, 30.5]);
                self.doc.node_mut(node).scroll_top = offset;
                format!("scrolled {node:?}")
            }
            4 => {
                self.width = self.choices.of(&[320, 420, 500]);
                format!("viewport width {}", self.width)
            }
            5 | 6 if is_plain => {
                let mut boxes = self.doc.top_layer().to_vec();
                if self.doc.is_in_top_layer(node) {
                    boxes.retain(|entry| entry.node != node);
                } else {
                    boxes.push(TopLayerBox::new(node, ComputedStyle::default(), 1.0));
                    self.doc.update_resolved_style(node, |style| {
                        style.display = Display::Block;
                        style.position = Position::Absolute;
                    });
                }
                self.doc.set_top_layer(boxes);
                format!("top layer {node:?}")
            }
            _ => {
                self.change_style(node);
                format!("style of {node:?}")
            }
        }
    }

    pub(crate) fn space(&self) -> ConstraintSpace {
        ConstraintSpace::for_root(LayoutUnit::from_i32(self.width), LayoutUnit::from_i32(300))
    }
}

/// Shows a document whose layouts differ.
fn print_tree(doc: &Document, node: NodeId, depth: usize) {
    let data = doc.node(node);
    let style = &data.style;
    let initial = ComputedStyle::initial();
    let mut set = String::new();
    macro_rules! show {
        ($($field:ident),*) => {
            $(if style.$field != initial.$field {
                set += &format!(" {}: {:?};", stringify!($field), style.$field);
            })*
        };
    }
    show!(
        display,
        position,
        float,
        clear,
        width,
        height,
        min_width,
        min_height,
        max_width,
        max_height,
        margin_top,
        margin_bottom,
        margin_left,
        padding_top,
        padding_left,
        border_top_width,
        top,
        left,
        overflow_x,
        flex_grow,
        flex_basis,
        flex_direction,
        flex_wrap,
        font_size,
        line_height,
        direction,
        writing_mode,
        column_count,
        column_fill,
        column_span,
        column_gap,
        column_width,
        break_before,
        break_after,
        break_inside,
        box_sizing,
        text_align,
        row_gap,
        vertical_align
    );
    let text = data.text.as_deref().unwrap_or_default();
    eprintln!("{:depth$}{node:?} {:?} {text:?}{set}", "", data.tag);
    for child in doc.children(node) {
        print_tree(doc, child, depth + 2);
    }
}

/// Lays `page` out after each of `steps` changes, and returns how many boxes
/// were laid out and how many results were reused after the first layout.
fn change_and_lay_out(mut page: Page, steps: usize, name: &str) -> (u64, u64) {
    let mut cache = LayoutCache::default();
    let space = page.space();
    cache.layout(&mut page.doc, &space);
    let (mut laid_out, mut reused) = (0, 0);
    let mut history = Vec::new();
    for _ in 0..steps {
        history.push(page.change());
        let space = page.space();
        let layout = std::panic::AssertUnwindSafe(|| cache.layout(&mut page.doc, &space));
        if let Err(panic) = std::panic::catch_unwind(layout) {
            eprintln!("{name}, after {history:#?}");
            print_tree(&page.doc, page.doc.root(), 0);
            std::panic::resume_unwind(panic);
        }
        assert_eq!(cache.kept_in_columns(), 0, "{name}: only for one pass");
        laid_out += cache.stats().laid_out;
        reused += cache.stats().reused;
    }
    (laid_out, reused)
}

/// The seeds in `DIV_LAYOUT_PAGES`, such as `100..400`, to look at more pages.
fn given_seeds() -> Option<std::ops::Range<u64>> {
    let pages = std::env::var("DIV_LAYOUT_PAGES").ok()?;
    let (first, last) = pages.split_once("..").expect("first..last");
    Some(first.parse().unwrap()..last.parse().unwrap())
}

/// Lays out the pages of some seeds, or the given ones, each after twelve
/// changes.
fn check_pages(seeds: std::ops::Range<u64>, nested: bool) {
    let (mut laid_out, mut reused) = (0, 0);
    for seed in given_seeds().unwrap_or(seeds) {
        let mut page = Page {
            nested,
            doc: Document::new_with_font_collection(div_text::FontCollection::deterministic_test()),
            choices: Choices(seed),
            width: 420,
        };
        let root = page.doc.root();
        for _ in 0..4 {
            page.add_box(root, if nested { 4 } else { 3 });
        }
        let result = change_and_lay_out(page, 12, &format!("page {seed}"));
        laid_out += result.0;
        reused += result.1;
    }
    println!("{laid_out} boxes laid out again, {reused} results reused");
    // The comparison says something only if results were reused.
    assert!(reused > laid_out, "{reused} reused, {laid_out} laid out");
}

#[test]
fn changed_pages_lay_out_like_new_ones() {
    check_pages(0..22, false);
}

#[test]
fn more_changed_pages_lay_out_like_new_ones() {
    check_pages(22..44, false);
}

/// Columns in columns, and table parts in each other without a table.
#[test]
fn changed_nested_boxes_lay_out_like_new_ones() {
    check_pages(0..5, true);
}

/// Columns in columns. Each of these pages gave another layout when the key of
/// the kept results left out one of the column heights.
#[test]
fn changed_columns_lay_out_like_new_ones() {
    let seeds = given_seeds().map_or(vec![45, 65, 220, 259, 339, 434], Iterator::collect);
    for seed in seeds {
        change_and_lay_out(Page::of_columns(seed), 6, &format!("columns {seed}"));
    }
}

/// Direct text children of a table are laid out in a document made for them
/// and dropped again. The next one can be at the same address, with other
/// text in a node of the same number.
#[test]
fn anonymous_tables_do_not_share_their_text() {
    let mut page = Page {
        nested: false,
        doc: Document::new_with_font_collection(div_text::FontCollection::deterministic_test()),
        choices: Choices(0),
        width: 420,
    };
    let root = page.doc.root();
    for text in ["one", "another", "a third"] {
        let table = page.add(root, ElementTag::Div, Display::Table);
        let node = page.add(table, ElementTag::Text, Display::Inline);
        page.doc.node_mut(node).text = Some(text.to_owned());
    }
    fn texts(fragment: &crate::Fragment, found: &mut Vec<String>) {
        found.extend(fragment.text_content.clone());
        for child in &fragment.children {
            texts(child, found);
        }
    }
    let mut found = Vec::new();
    let fragment = crate::block_layout(&page.doc, root, &page.space());
    texts(&fragment, &mut found);
    assert_eq!(found, ["one", "another", "a third"]);
}

/// How a box is painted is no input of layout, except where a fragment keeps
/// it. The comparison with a full layout is part of every `layout` here.
#[test]
fn paint_counts_only_where_a_fragment_keeps_it() {
    fn plain(_: &mut ComputedStyleFields) {}
    fn ellipsis(style: &mut ComputedStyleFields) {
        style.width = Length::px(60.0);
        style.text_overflow = TextOverflow::Ellipsis;
        style.overflow_x = Overflow::Hidden;
    }
    fn clamp(style: &mut ComputedStyleFields) {
        style.line_clamp = LineClamp::Lines(1);
    }
    fn columns(style: &mut ComputedStyleFields) {
        style.column_count = Some(2);
        style.height = Length::px(30.0);
    }
    let cases: [(&str, ElementTag, fn(&mut ComputedStyleFields), bool); 5] = [
        ("plain", ElementTag::Div, plain, false),
        ("ellipsis", ElementTag::Div, ellipsis, true),
        ("line clamp", ElementTag::Div, clamp, true),
        ("fieldset", ElementTag::Fieldset, plain, true),
        ("columns", ElementTag::Div, columns, true),
    ];
    for (name, tag, setup, kept) in cases {
        let mut page = Page {
            nested: false,
            doc: Document::new_with_font_collection(div_text::FontCollection::deterministic_test()),
            choices: Choices(0),
            width: 420,
        };
        let root = page.doc.root();
        let node = page.add(root, tag, Display::Block);
        page.doc.update_resolved_style(node, setup);
        let text = page.add(node, ElementTag::Text, Display::Inline);
        page.doc.node_mut(text).text = Some("some words that take a few lines ".repeat(6));
        page.doc.update_resolved_style(text, |style| {
            style.white_space = if name == "ellipsis" {
                WhiteSpace::Nowrap
            } else {
                WhiteSpace::Normal
            };
        });
        let space = page.space();
        let mut cache = LayoutCache::default();
        cache.layout(&mut page.doc, &space);
        page.doc.update_resolved_style(node, |style| {
            style.border_top_color = Color::RED.into();
            style.box_shadow = vec![BoxShadow {
                offset_x: 0.0,
                offset_y: 2.0,
                blur_radius: 4.0,
                spread_radius: 3.0,
                color: Color::RED,
                inset: false,
            }];
        });
        cache.layout(&mut page.doc, &space);
        assert_eq!(cache.is_unchanged(), !kept, "{name}");
    }
}

#[test]
fn changed_text_documents_lay_out_like_new_ones() {
    for seed in 0..12 {
        let (doc, _) = mixed_text_corpus::document(seed);
        let page = Page {
            nested: false,
            doc,
            choices: Choices(seed),
            width: 420,
        };
        change_and_lay_out(page, 6, &format!("text document {seed}"));
    }
}

/// Two panels of twelve cards, each with a title and three rows of a label
/// and a fixed-size field: about three hundred boxes. Returns the texts of
/// the titles and of the fields.
fn cards() -> (Page, Vec<NodeId>, Vec<NodeId>) {
    let mut page = Page {
        nested: false,
        doc: Document::new_with_font_collection(div_text::FontCollection::deterministic_test()),
        choices: Choices(0),
        width: 900,
    };
    let (mut titles, mut fields) = (Vec::new(), Vec::new());
    let root = page.doc.root();
    let row = page.add(root, ElementTag::Div, Display::Flex);
    for _ in 0..2 {
        let panel = page.add(row, ElementTag::Div, Display::Flex);
        page.doc.update_resolved_style(panel, |style| {
            style.flex_direction = FlexDirection::Column;
            style.flex_grow = 1.0;
            // As wide as its share, whatever is in it.
            style.flex_basis = Length::px(0.0);
        });
        for _ in 0..12 {
            let card = page.add(panel, ElementTag::Div, Display::Block);
            let title = page.add(card, ElementTag::Div, Display::Block);
            let text = page.add(title, ElementTag::Text, Display::Inline);
            page.doc.node_mut(text).text = Some("A title".to_owned());
            titles.push(text);
            for _ in 0..3 {
                let line = page.add(card, ElementTag::Div, Display::Flex);
                let label = page.add(line, ElementTag::Div, Display::Block);
                page.add_text(label);
                let field = page.add(line, ElementTag::Div, Display::Block);
                page.doc.update_resolved_style(field, |style| {
                    (style.width, style.height) = (Length::px(120.0), Length::px(30.0));
                    (style.overflow_x, style.overflow_y) = (Overflow::Hidden, Overflow::Hidden);
                });
                let text = page.add(field, ElementTag::Text, Display::Inline);
                page.doc.node_mut(text).text = Some("typed".to_owned());
                fields.push(text);
            }
        }
    }
    (page, titles, fields)
}

/// How many boxes a change lays out again, after a first layout. A container
/// measures a box and lays it out in a few spaces, not in ever more.
fn laid_out_after(page: &mut Page, change: impl FnOnce(&mut Document)) -> u64 {
    let mut cache = LayoutCache::default();
    let space = page.space();
    cache.layout(&mut page.doc, &space);
    let first = cache.stats().boxes;
    assert!(first > 200, "{first} boxes in the first layout");
    cache.layout(&mut page.doc, &space);
    assert_eq!(cache.stats().boxes, 0, "nothing changed");
    change(&mut page.doc);
    cache.layout(&mut page.doc, &space);
    let stats = cache.stats();
    println!("{stats:?} after a first layout of {first} boxes");
    assert!(stats.laid_out <= 4 * stats.boxes, "{stats:?}");
    stats.boxes
}

#[test]
fn a_change_lays_out_only_the_boxes_around_it() {
    // Its own box, and the line, card, panel and row it is in.
    let (mut page, _, fields) = cards();
    let typed = laid_out_after(&mut page, |doc| {
        doc.node_mut(fields[40]).text = Some("typed a".to_owned());
    });
    assert_eq!(typed, 5, "for a letter in a field");

    // Both panels grow. Their height is what a percentage height in a card
    // would refer to, so all 24 cards are laid out again, but nothing in
    // the others is: these are the title, the lines of its card, the two
    // panels and the row.
    let (mut page, titles, _) = cards();
    let wrapped = laid_out_after(&mut page, |doc| {
        doc.node_mut(titles[2]).text = Some("A title that needs a second line ".repeat(4));
    });
    assert_eq!(wrapped, 24 + 1 + 3 + 2 + 1, "for a taller title");

    // The same with the field, and the label that is as high as it.
    let (mut page, _, fields) = cards();
    let sized = laid_out_after(&mut page, |doc| {
        let field = doc.node(fields[40]).parent;
        doc.update_resolved_style(field, |style| style.height = Length::px(50.0));
    });
    assert_eq!(sized, 24 + 1 + 3 + 2 + 2 + 1, "for a taller field");
}
