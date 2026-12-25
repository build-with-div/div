//! Generated documents that mix the features inline layout depends on.
//!
//! The documents are the same on every run: a small generator picks boxes,
//! styles and texts from a seed. They are made to be laid out in two ways
//! and compared, so nothing here says what the right layout is.

use div_dom::{Document, ElementTag, NodeId};
use div_geometry::Length;
use div_style::*;

/// A deterministic sequence of choices.
pub(crate) struct Choices(pub(crate) u64);

impl Choices {
    pub(crate) fn below(&mut self, limit: usize) -> usize {
        // SplitMix64.
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % limit as u64) as usize
    }

    pub(crate) fn one_in(&mut self, odds: usize) -> bool {
        self.below(odds) == 0
    }

    pub(crate) fn of<T: Copy>(&mut self, options: &[T]) -> T {
        options[self.below(options.len())]
    }
}

pub(crate) const TEXTS: [&str; 20] = [
    "plain words that wrap over a line or two",
    " ",
    "  leading and   doubled spaces  ",
    "tab\tseparated\t\tvalues",
    "first line\nsecond line\n",
    "office affluent waffle",
    "co\u{ad}op\u{ad}er\u{ad}ation",
    "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd}",
    "mixed \u{5d0}\u{5d1}\u{5d2} and 123 \u{5d3}",
    "\u{645}\u{631}\u{62d}\u{628}\u{627} \u{628}\u{643}",
    "\u{65e5}\u{672c}\u{8a9e}\u{306e}\u{6587}\u{7ae0}\u{3001}\u{3068}abc",
    "\u{928}\u{92e}\u{938}\u{94d}\u{924}\u{947}",
    "x\u{301}e\u{308} \u{1f600}\u{1f469}\u{200d}\u{1f4bb}",
    "averyveryverylongwordthatcannotbreakanywhere",
    "a-b/c.d,e;f",
    "\u{201c}Quoted\u{201d} start",
    "x",
    "",
    "1234567890",
    "trailing ",
];

/// Take the parent's inherited text properties.
pub(crate) fn inherit(style: &mut ComputedStyleFields, parent: &ComputedStyle) {
    style.font_family = parent.font_family.clone();
    style.font_size = parent.font_size;
    style.font_weight = parent.font_weight;
    style.font_style = parent.font_style;
    style.font_feature_settings = parent.font_feature_settings.clone();
    style.line_height = parent.line_height;
    style.letter_spacing = parent.letter_spacing;
    style.word_spacing = parent.word_spacing;
    style.white_space = parent.white_space;
    style.word_break = parent.word_break;
    style.overflow_wrap = parent.overflow_wrap;
    style.hyphens = parent.hyphens;
    style.tab_size = parent.tab_size;
    style.text_align = parent.text_align;
    style.text_transform = parent.text_transform;
    style.text_wrap = parent.text_wrap;
    style.direction = parent.direction;
    style.writing_mode = parent.writing_mode;
    style.locale = parent.locale.clone();
    style.color = parent.color;
    style.raster_configuration = parent.raster_configuration;
    style.device_scale_factor = parent.device_scale_factor;
}

struct Corpus {
    doc: Document,
    choices: Choices,
    texts: Vec<NodeId>,
}

impl Corpus {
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

    fn style(&mut self, id: NodeId, update: impl FnOnce(&mut ComputedStyleFields)) {
        self.doc.update_resolved_style(id, update);
    }

    fn text(&mut self, parent: NodeId) {
        let id = self.add(parent, ElementTag::Text, Display::Inline);
        self.doc.node_mut(id).text = Some(self.choices.of(&TEXTS).to_owned());
        self.texts.push(id);
    }

    /// Change some of a box's inherited text properties.
    fn vary_text(&mut self, id: NodeId) {
        let pick = self.choices.below(17);
        let size = self.choices.of(&[9.0, 13.0, 16.0, 16.009, 24.5]);
        let family = self.choices.below(5);
        self.style(id, |style| match pick {
            0 => style.font_size = size,
            1 => {
                style.font_family = match family {
                    0 => FontFamilyList::generic(GenericFontFamily::Serif),
                    1 => FontFamilyList::generic(GenericFontFamily::Monospace),
                    2 => FontFamilyList::generic(GenericFontFamily::SansSerif),
                    // Text in this chain is split by script and fallback.
                    _ => FontFamilyList {
                        families: vec![
                            FontFamily::Named("DejaVu Sans".into()),
                            FontFamily::Named("Droid Sans Fallback".into()),
                            FontFamily::Named("Noto Color Emoji".into()),
                        ],
                    },
                }
            }
            2 => style.font_weight = FontWeight::BOLD,
            3 => style.font_style = FontStyleEnum::Italic,
            4 => style.letter_spacing = 1.25,
            5 => style.word_spacing = 4.0,
            6 => style.white_space = WhiteSpace::Pre,
            7 => style.white_space = WhiteSpace::PreWrap,
            8 => style.white_space = WhiteSpace::Nowrap,
            9 => style.white_space = WhiteSpace::PreLine,
            10 => style.direction = Direction::Rtl,
            11 => style.word_break = WordBreak::BreakAll,
            12 => style.overflow_wrap = OverflowWrap::Anywhere,
            13 => style.text_transform = TextTransform::Uppercase,
            14 => style.line_height = LineHeight::Length(size + 7.0),
            15 => style.font_feature_settings.push(FontFeature {
                tag: *b"liga",
                value: 0,
            }),
            _ => style.color = Color::RED,
        });
    }

    /// Change some of an inline box's own properties.
    fn vary_box(&mut self, id: NodeId) {
        let pick = self.choices.below(9);
        let align = self.choices.of(&[
            VerticalAlign::Sub,
            VerticalAlign::Super,
            VerticalAlign::Middle,
            VerticalAlign::Top,
            VerticalAlign::Bottom,
            VerticalAlign::Length(3.5),
        ]);
        let bidi = self.choices.of(&[
            UnicodeBidi::Embed,
            UnicodeBidi::Override,
            UnicodeBidi::Isolate,
            UnicodeBidi::Plaintext,
        ]);
        self.style(id, |style| match pick {
            0 => style.vertical_align = align,
            1 => style.unicode_bidi = bidi,
            2 => {
                style.padding_left = Length::px(3.0);
                style.padding_right = Length::px(4.0);
            }
            3 => {
                style.border_left_width = 2;
                style.border_left_style = BorderStyle::Solid;
            }
            4 => style.margin_left = Length::px(5.5),
            5 => style.position = Position::Relative,
            _ => {}
        });
    }

    fn inline_content(&mut self, parent: NodeId, depth: usize) {
        for _ in 0..1 + self.choices.below(5) {
            match self.choices.below(14) {
                0..=5 => self.text(parent),
                6..=8 if depth > 0 => {
                    let span = self.add(parent, ElementTag::Span, Display::Inline);
                    self.vary_text(span);
                    self.vary_box(span);
                    self.inline_content(span, depth - 1);
                }
                9 => {
                    self.add(parent, ElementTag::Break, Display::Inline);
                }
                10 => {
                    self.add(parent, ElementTag::WordBreak, Display::Inline);
                }
                11 if depth > 0 => {
                    let display = self.choices.of(&[
                        Display::InlineBlock,
                        Display::InlineBlock,
                        Display::InlineFlex,
                    ]);
                    let atomic = self.add(parent, ElementTag::Span, display);
                    let width = self.choices.of(&[None, None, Some(48.0)]);
                    self.style(atomic, |style| {
                        if let Some(width) = width {
                            style.width = Length::px(width);
                        }
                    });
                    self.vary_text(atomic);
                    self.inline_content(atomic, depth - 1);
                }
                12 if depth > 0 => {
                    let float = self.add(parent, ElementTag::Span, Display::Block);
                    let side = self.choices.of(&[Float::Left, Float::Right]);
                    self.style(float, |style| style.float = side);
                    self.inline_content(float, 0);
                }
                13 if depth > 0 => {
                    let positioned = self.choices.one_in(2);
                    let block = self.add(parent, ElementTag::Div, Display::Block);
                    self.style(block, |style| {
                        if positioned {
                            style.position = Position::Absolute;
                        }
                    });
                    self.inline_content(block, 0);
                }
                _ => self.text(parent),
            }
        }
    }

    /// A block of inline content with some block-level text features.
    fn paragraph(&mut self, parent: NodeId) {
        let block = self.add(parent, ElementTag::Div, Display::Block);
        self.vary_text(block);
        let pick = self.choices.below(12);
        let pseudo = self.doc.node(block).style.derive(|style| {
            style.font_size += 7.0;
            style.color = Color::RED;
        });
        self.style(block, |style| match pick {
            0 => style.first_letter_style = Some(Box::new(pseudo)),
            1 => style.first_line_style = Some(Box::new(pseudo)),
            2 => style.text_align = TextAlign::Justify,
            3 => style.text_align = TextAlign::Center,
            4 => style.text_wrap = TextWrap::Balance,
            5 => style.text_indent = Length::px(12.0),
            6 => {
                style.overflow_x = Overflow::Hidden;
                style.overflow_y = Overflow::Hidden;
                style.text_overflow = TextOverflow::Ellipsis;
                style.white_space = WhiteSpace::Nowrap;
            }
            7 => style.writing_mode = WritingMode::VerticalRl,
            8 => style.column_count = Some(2),
            _ => {}
        });
        self.inline_content(block, 2);
    }

    /// A container that measures its paragraphs before it lays them out.
    fn container(&mut self, parent: NodeId, depth: usize) {
        match self.choices.below(7) {
            0 | 1 => {
                let row = self.choices.one_in(2);
                let flex = self.add(parent, ElementTag::Div, Display::Flex);
                self.style(flex, |style| {
                    style.flex_direction = if row {
                        FlexDirection::Row
                    } else {
                        FlexDirection::Column
                    };
                });
                for _ in 0..1 + self.choices.below(3) {
                    let item = self.add(flex, ElementTag::Div, Display::Block);
                    // An authored size with an intrinsic minimum measures the
                    // item through a style-overriding context.
                    let size = self.choices.of(&[None, Some(90.0), Some(20.0)]);
                    self.style(item, |style| {
                        style.flex_grow = 1.0;
                        if let Some(size) = size {
                            style.width = Length::px(size);
                            style.height = Length::px(size);
                        }
                    });
                    self.blocks(item, depth);
                }
            }
            2 => {
                let table = self.add(parent, ElementTag::Table, Display::Table);
                for _ in 0..4 {
                    let row = self.add(table, ElementTag::TableRow, Display::TableRow);
                    // Text directly in a row gets an anonymous cell.
                    if self.choices.one_in(2) {
                        self.text(row);
                        continue;
                    }
                    for _ in 0..3 {
                        let cell = self.add(row, ElementTag::TableCell, Display::TableCell);
                        self.inline_content(cell, 1);
                    }
                }
            }
            3 => {
                let fieldset = self.add(parent, ElementTag::Fieldset, Display::Block);
                self.inline_content(fieldset, 1);
            }
            4 => {
                let grid = self.add(parent, ElementTag::Div, Display::Grid);
                for _ in 0..2 {
                    self.paragraph(grid);
                }
            }
            5 => {
                let float = self.add(parent, ElementTag::Div, Display::Block);
                self.style(float, |style| style.float = Float::Left);
                self.blocks(float, depth);
            }
            // Block and inline children together.
            _ => {
                let block = self.add(parent, ElementTag::Div, Display::Block);
                self.inline_content(block, 1);
                self.paragraph(block);
                self.inline_content(block, 1);
            }
        }
    }

    fn blocks(&mut self, parent: NodeId, depth: usize) {
        for _ in 0..1 + self.choices.below(2) {
            if depth > 0 && self.choices.one_in(3) {
                self.container(parent, depth - 1);
            } else {
                self.paragraph(parent);
            }
        }
    }
}

/// The document of `seed`, and its text nodes. Each call makes a document
/// with a font collection of its own.
pub(crate) fn document(seed: u64) -> (Document, Vec<NodeId>) {
    let doc = Document::new();
    let root = doc.root();
    let mut corpus = Corpus {
        doc,
        choices: Choices(seed),
        texts: Vec::new(),
    };
    // Two thirds of the documents use the bundled fonts, whose text is
    // split into runs before it is shaped.
    if seed % 3 != 0 {
        corpus
            .doc
            .set_font_collection(div_text::FontCollection::deterministic_test());
    }
    let scale = [1.0, 1.25, 2.0][seed as usize % 3];
    corpus.style(root, |style| style.device_scale_factor = scale);
    // Without the caches, each level of containers multiplies the work.
    let depth = if seed % 10 == 0 { 2 } else { 1 };
    for _ in 0..3 {
        corpus.container(root, depth);
        corpus.paragraph(root);
    }
    (corpus.doc, corpus.texts)
}

/// Change one text of the document, as an edit does.
pub(crate) fn edit(doc: &mut Document, texts: &[NodeId], step: usize) {
    if let Some(&id) = texts.get(step * 7 % texts.len().max(1)) {
        doc.node_mut(id).text = Some(TEXTS[(step + 5) % TEXTS.len()].to_owned());
    }
}
