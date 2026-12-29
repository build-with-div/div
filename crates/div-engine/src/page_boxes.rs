//! The boxes a printed page has around the document's content: the page box
//! with its background, border and padding, and the page-margin boxes
//! (CSS Paged Media 3, sections 3 to 5).
//!
//! They are laid out and painted by an engine of their own, in which the
//! page box and each margin box is an element, and the declarations of the
//! `@page` rules that match the page are ordinary rules. So units, counters,
//! quotes and fonts work in them as they do in the document.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::sync::Arc;

use div_dom::ElementTag;
use div_geometry::{LayoutUnit, Length, RasterConfiguration, ViewportMetrics};
use div_paint::RecordedPicture;
use div_style::selector::Selector;
use div_style::selector_parser::parse_selector_list;
use div_style::stylesheet::page_rule::{MarginBox, PageKind, PagePseudoClass, PageRule, PageSize};
use div_style::stylesheet::{CascadeOrigin, StyleRule, StyleSheet};
use div_style::{
    BoxSizing, ComputedStyle, CounterOperation, RendererStyleValue, Style, StyleProperty,
    StyleValue, VerticalAlign,
};
use div_text::FontCollection;

use crate::css_images::Loader;
use crate::printed_text::{texts, Place};
use crate::{Engine, EngineError, EngineOptions, NodeHandle, PageMargins, StyleSheetId};

/// Where a page's boxes are, in CSS pixels from its top left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PageGeometry {
    /// The page box.
    pub(crate) size: (f64, f64),
    /// The margins: top, right, bottom, left.
    margins: [f64; 4],
    /// The page area, which holds the document: left, top, width, height.
    pub(crate) area: [f64; 4],
    /// Whether the `@page` rules leave no room for a page area. The page is
    /// as if there were none then.
    without_rules: bool,
}

/// What the elements are for, whatever the `@page` rules say. The page box
/// is `#page`; `#probe` has its margins, edges and size, and `#size` the
/// lengths of the `size` descriptor, for measuring them.
const FIXED_RULES: &str = "\
    #page, #border { position: absolute !important; margin: 0 !important; \
        width: auto !important; height: auto !important; min-width: 0 !important; \
        min-height: 0 !important; max-width: none !important; max-height: none !important; \
        display: block !important; float: none !important; transform: none !important }\n\
    div { min-width: 0 }\n\
    #page { inset: 0 !important; overflow: hidden !important; border: none !important; padding: 0 !important }\n\
    #page, #border { counter-reset: none !important; \
        counter-increment: none !important; counter-set: none !important }\n\
    #border { background: none !important }\n\
    #probe, #size { position: static !important; display: block !important; \
        float: none !important }\n\
    .slot { position: absolute; display: flex }\n\
    .box { display: flex !important; flex-direction: column !important; \
        position: static !important; float: none !important; flex: none !important }\n\
    .box.fill { flex: 1 1 0px !important }\n\
    .box.wide { flex: 1 1 0px !important; min-width: 0 !important; max-width: none !important }\n\
    .box.high { height: auto !important; min-height: 0 !important; max-height: none !important }\n";

#[derive(Clone, Copy)]
struct MarginBoxNode {
    name: MarginBox,
    /// A box of the size the margin box may fill.
    slot: NodeHandle,
    content: NodeHandle,
}

struct Sheet {
    engine: Engine,
    border: NodeHandle,
    probe: NodeHandle,
    size: NodeHandle,
    boxes: Vec<MarginBoxNode>,
    adopted: Option<StyleSheetId>,
    /// The page whose rules are adopted.
    kind: Option<PageKind>,
    /// The boxes that have content on that page.
    generated: Vec<MarginBox>,
}

pub(crate) struct PageBoxes {
    rules: Vec<PageRule>,
    paper: (f64, f64),
    default_margins: PageMargins,
    /// Lays out at one device pixel per CSS pixel, to measure.
    measure: Sheet,
    /// Paints at the resolution of the output.
    paint: Sheet,
    scale: f64,
    geometry: HashMap<PageKind, PageGeometry>,
    /// The counters that `@page` rules count from page to page.
    counters: BTreeMap<String, i32>,
}

impl PageBoxes {
    pub(crate) fn new(
        rules: Vec<PageRule>,
        fonts: &Arc<FontCollection>,
        raster_configuration: RasterConfiguration,
        images: Option<Loader>,
        options: &crate::PrintOptions,
        html: &ComputedStyle,
        palette: Option<div_style::ForcedColors>,
    ) -> Result<Self, EngineError> {
        let paper = options.paper_size();
        let scale = options.scale();
        let sheet = |scale: f64| -> Result<Sheet, EngineError> {
            let mut sheet = Sheet::new(paper, scale, fonts, raster_configuration, html)?;
            // The images of `@page` rules come from where the document's do.
            sheet.engine.css_images.loader.clone_from(&images);
            // Only system colours and the sheet itself have the user's
            // colours (`print-state-v1`).
            sheet.engine.printing = Some(paper);
            sheet.engine.paper_palette = palette;
            sheet.engine.document.paper_color = palette.map(|palette| palette.canvas_color());
            Ok(sheet)
        };
        Ok(Self {
            rules,
            paper,
            default_margins: options.margins,
            measure: sheet(1.0)?,
            paint: sheet(scale)?,
            scale,
            geometry: HashMap::new(),
            counters: BTreeMap::new(),
        })
    }

    /// What the `@page` rules can tell of `page`. Pages that are the same to
    /// them share a geometry and a style sheet.
    fn seen(&self, page: &PageKind) -> PageKind {
        let asks = |pseudos: &[PagePseudoClass]| {
            let mut asked = self.rules.iter().map(|rule| rule.selector.pseudo_class);
            asked.any(|one| one.is_some_and(|one| pseudos.contains(&one)))
        };
        let is_named = |name: &String| {
            let mut names = self.rules.iter().map(|rule| &rule.selector.name);
            names.any(|one| one.as_ref() == Some(name))
        };
        PageKind {
            name: page.name.clone().filter(is_named),
            first: page.first && asks(&[PagePseudoClass::First]),
            left: page.left && asks(&[PagePseudoClass::Left, PagePseudoClass::Right]),
        }
    }

    /// The rules for `page`, in the order they apply (section 4.4): by
    /// specificity, and otherwise in the order they came.
    fn rules_for(&self, page: &PageKind) -> Vec<&PageRule> {
        let mut rules: Vec<_> = self
            .rules
            .iter()
            .filter_map(|rule| Some((rule.specificity_for(page)?, rule)))
            .collect();
        rules.sort_by_key(|(specificity, _)| *specificity);
        rules.into_iter().map(|(_, rule)| rule).collect()
    }

    /// The `size` descriptor that applies to `page`.
    fn size_descriptor(&self, page: &PageKind) -> PageSize {
        let rules = self.rules_for(page);
        let sizes: Vec<_> = rules.iter().filter_map(|rule| rule.size.as_ref()).collect();
        let important = sizes.iter().rev().find(|(_, important)| *important);
        important
            .or(sizes.last())
            .map_or(PageSize::Auto, |(size, _)| size.clone())
    }

    /// Where the boxes of `page` are.
    pub(crate) fn geometry(&mut self, page: &PageKind) -> Result<PageGeometry, EngineError> {
        let page = &self.seen(page);
        if let Some(geometry) = self.geometry.get(page) {
            return Ok(*geometry);
        }
        let geometry = match self.geometry_by_rules(page)? {
            Some(geometry) => geometry,
            None => {
                let (width, height) = self.paper;
                let PageMargins {
                    top,
                    right,
                    bottom,
                    left,
                } = self.default_margins;
                PageGeometry {
                    size: self.paper,
                    margins: [top, right, bottom, left],
                    area: [left, top, width - left - right, height - top - bottom],
                    without_rules: true,
                }
            }
        };
        if !geometry.has_room() {
            return Err(EngineError::Render(
                "the margins leave no room on the page".into(),
            ));
        }
        self.geometry.insert(page.clone(), geometry);
        Ok(geometry)
    }

    /// The geometry that the `@page` rules give, or `None` if the page has no
    /// size or no room for a page area.
    fn geometry_by_rules(&mut self, page: &PageKind) -> Result<Option<PageGeometry>, EngineError> {
        let descriptor = self.size_descriptor(page);
        let rules = sheet_rules(&self.rules_for(page), &descriptor, self.default_margins)?;
        let sheet = &mut self.measure;
        // Viewport units in `size` are of the paper.
        sheet.show(page, &rules, self.paper, 1.0)?;
        // Of the page box, percentages of the upper and lower edges are of its
        // height (section 6).
        let used = |length: &Length, whole: f64| {
            let whole = LayoutUnit::from_f64(whole);
            let zero = LayoutUnit::zero();
            div_layout::resolve_length(length, whole, zero, zero).to_f64()
        };
        let (width, height) = match descriptor.used(self.paper) {
            Some(size) => size,
            None => {
                let style = sheet.engine.computed_style(sheet.size)?;
                (used(&style.width, 0.0), used(&style.height, 0.0))
            }
        };
        if !(width >= 1.0 && height >= 1.0) {
            return Ok(None);
        }
        sheet.show(page, &rules, (width, height), 1.0)?;
        let style = sheet.engine.computed_style(sheet.probe)?;
        let margins = [
            used(&style.margin_top, height),
            used(&style.margin_right, width),
            used(&style.margin_bottom, height),
            used(&style.margin_left, width),
        ];
        let edges = [
            f64::from(style.effective_border_top()) + used(&style.padding_top, height),
            f64::from(style.effective_border_right()) + used(&style.padding_right, width),
            f64::from(style.effective_border_bottom()) + used(&style.padding_bottom, height),
            f64::from(style.effective_border_left()) + used(&style.padding_left, width),
        ];
        // `width` and `height` replace the page's size: it is then as large
        // as the page area with what is around it.
        let around = |size: &Length, whole: f64, start: usize, end: usize| {
            if size.is_auto() {
                return whole;
            }
            let inside = match style.box_sizing {
                BoxSizing::BorderBox => 0.0,
                BoxSizing::ContentBox => edges[start] + edges[end],
            };
            used(size, whole) + inside + margins[start] + margins[end]
        };
        let size = (
            around(&style.width, width, 3, 1),
            around(&style.height, height, 0, 2),
        );
        let geometry = PageGeometry {
            size,
            margins,
            area: [
                margins[3] + edges[3],
                margins[0] + edges[0],
                size.0 - margins[1] - margins[3] - edges[1] - edges[3],
                size.1 - margins[0] - margins[2] - edges[0] - edges[2],
            ],
            without_rules: false,
        };
        Ok(geometry.has_room().then_some(geometry))
    }

    /// Count this page, as its element in the document would be counted: the
    /// `page` counter goes up by one unless the `@page` rules say something
    /// else about it. Returns what the page's boxes see.
    ///
    /// Chrome 147 keeps a counter that `counter-reset` starts to the page it
    /// is on (the `counters-` cases of `tests/fidelity/fixtures/print-v1`).
    fn count(&mut self) -> Result<BTreeMap<String, i32>, EngineError> {
        let probe = self.measure.engine.computed_style(self.measure.probe)?;
        let mut own: BTreeMap<String, i32> = BTreeMap::new();
        for one in &probe.counter_reset {
            own.insert(one.name.clone(), one.value);
        }
        let counts_page = own.contains_key("page")
            || probe.counter_increment.iter().any(|one| one.name == "page");
        let automatic = CounterOperation {
            name: "page".into(),
            value: 1,
        };
        let increments = probe
            .counter_increment
            .iter()
            .chain((!counts_page).then_some(&automatic));
        for one in increments {
            let counter = match own.get_mut(&one.name) {
                Some(counter) => counter,
                None => self.counters.entry(one.name.clone()).or_default(),
            };
            *counter = counter.saturating_add(one.value);
        }
        for one in &probe.counter_set {
            let counter = match own.get_mut(&one.name) {
                Some(counter) => counter,
                None => self.counters.entry(one.name.clone()).or_default(),
            };
            *counter = one.value;
        }
        let mut seen = self.counters.clone();
        seen.extend(own);
        Ok(seen)
    }

    /// Paint the boxes of page `number` of `total`, on white paper. Also
    /// returns their text, with its place in device pixels. The pages come in
    /// their order.
    pub(crate) fn paint(
        &mut self,
        page: &PageKind,
        total: usize,
    ) -> Result<(RecordedPicture, Vec<(String, Place)>), EngineError> {
        let page = &self.seen(page);
        let geometry = self.geometry(page)?;
        let matching = if geometry.without_rules {
            Vec::new()
        } else {
            self.rules_for(page)
        };
        let rules = sheet_rules(&matching, &PageSize::Auto, self.default_margins)?;
        for (sheet, scale) in [(&mut self.measure, 1.0), (&mut self.paint, self.scale)] {
            sheet.show(page, &rules, geometry.size, scale)?;
        }
        let mut counters = self.count()?;
        counters.insert("pages".into(), i32::try_from(total).unwrap_or(i32::MAX));
        self.measure.set_counters(&counters)?;
        self.paint.set_counters(&counters)?;
        let slots = self.measure.slots(&geometry)?;
        self.paint.place(&geometry, &slots)?;
        let engine = &mut self.paint.engine;
        engine.update()?;
        let fragment = engine
            .latest_fragment
            .clone()
            .ok_or_else(|| EngineError::Render("the page box has no layout".into()))?;
        let viewport = engine.device_viewport();
        let picture = div_paint::record_fragment(&engine.document, &fragment, viewport)
            .map_err(EngineError::Render)?;
        Ok((picture, texts(&engine.document, &fragment)))
    }
}

impl PageGeometry {
    /// A page area without anything around it.
    pub(crate) fn of_area((width, height): (f64, f64)) -> Self {
        Self {
            size: (width, height),
            margins: [0.0; 4],
            area: [0.0, 0.0, width.max(1.0), height.max(1.0)],
            without_rules: true,
        }
    }

    fn has_room(&self) -> bool {
        self.area[2] >= 1.0 && self.area[3] >= 1.0
    }
}

/// The rules for the elements of [`Sheet`], and the boxes with content.
struct SheetRules {
    sheet: StyleSheet,
    generated: Vec<MarginBox>,
}

fn sheet_rules(
    rules: &[&PageRule],
    size: &PageSize,
    margins: PageMargins,
) -> Result<SheetRules, EngineError> {
    let mut sheet = StyleSheet::new(CascadeOrigin::Author);
    let PageMargins {
        top,
        right,
        bottom,
        left,
    } = margins;
    let mut first = format!("#probe {{ margin: {top}px {right}px {bottom}px {left}px }}\n");
    for name in MarginBox::ALL {
        let (text, vertical) = name.default_alignment();
        first.push_str(&format!(
            "#{} {{ text-align: {text}; vertical-align: {vertical} }}\n",
            name.css_name()
        ));
    }
    push_text(&mut sheet, &first)?;
    for rule in rules {
        push(
            &mut sheet,
            "#page, #border, #probe, #size",
            &rule.style,
            &rule.important,
        )?;
    }
    if let PageSize::Lengths(size) = size {
        push(&mut sheet, "#size", &Style::default(), size)?;
    }
    // A box is generated if its `content` is neither `none` nor `normal`
    // (section 5.2). The declaration is for the text in the element.
    let mut generated = Vec::new();
    for name in MarginBox::ALL {
        let mut content = [None, None];
        for rule in rules {
            for one in rule.margin_boxes.iter().filter(|one| one.name == name) {
                let id = format!("#{}", name.css_name());
                push(
                    &mut sheet,
                    &id,
                    &without_content(&one.style),
                    &without_content(&one.important),
                )?;
                for (slot, style) in content.iter_mut().zip([&one.style, &one.important]) {
                    if let Some(value) = content_of(style) {
                        *slot = Some(value.clone());
                    }
                }
            }
        }
        let [normal, important] = content;
        let Some(value) = important.or(normal) else {
            continue;
        };
        // The initial value is `normal`, and nothing is there to inherit.
        let is_empty = match &value {
            StyleValue::Renderer(RendererStyleValue::Content(items)) => {
                items.as_ref().is_none_or(Vec::is_empty)
            }
            StyleValue::Wide(_) => true,
            _ => false,
        };
        if is_empty {
            continue;
        }
        generated.push(name);
        let style = Style::default().with_declaration(div_style::Declaration {
            property: StyleProperty::Content,
            value,
        });
        let id = format!("#{}::before", name.css_name());
        push(&mut sheet, &id, &style, &Style::default())?;
    }
    push_text(&mut sheet, FIXED_RULES)?;
    Ok(SheetRules { sheet, generated })
}

fn selectors(text: &str) -> Result<Vec<Selector>, EngineError> {
    parse_selector_list(text, None).map_err(|error| EngineError::Render(format!("{error:?}")))
}

fn push(
    sheet: &mut StyleSheet,
    selector: &str,
    style: &Style,
    important: &Style,
) -> Result<(), EngineError> {
    let rule = StyleRule::new(selectors(selector)?, style.clone());
    sheet.push(rule.with_important(important.clone()));
    Ok(())
}

fn push_text(sheet: &mut StyleSheet, text: &str) -> Result<(), EngineError> {
    let parsed =
        StyleSheet::parse(text).map_err(|report| EngineError::Render(report.to_string()))?;
    for rule in parsed.rules() {
        sheet.push(rule.clone());
    }
    Ok(())
}

fn content_of(style: &Style) -> Option<&StyleValue> {
    style
        .declarations()
        .iter()
        .rev()
        .find(|one| one.property == StyleProperty::Content)
        .map(|one| &one.value)
}

fn without_content(style: &Style) -> Style {
    let mut kept = Style::default();
    for one in style.declarations() {
        if one.property != StyleProperty::Content {
            kept = kept.with_declaration(one.clone());
        }
    }
    for one in style.custom_declarations() {
        kept = kept.with_custom_property(one.name().clone(), one.value().clone());
    }
    kept
}

impl Sheet {
    fn new(
        size: (f64, f64),
        scale: f64,
        fonts: &Arc<FontCollection>,
        raster_configuration: RasterConfiguration,
        html: &ComputedStyle,
    ) -> Result<Self, EngineError> {
        let options = EngineOptions {
            raster_configuration,
        };
        let viewport = ViewportMetrics::from_logical_size(size.0, size.1, scale)?;
        let mut engine =
            Engine::new_with_font_collection_and_options(viewport, fonts.clone(), options)?;
        engine.root_parent = Some(Box::new(html.clone()));
        engine.publish_native_cascade(engine.document.root())?;
        let root = engine.root();
        let mut element = |parent, id: &str, class: &str| -> Result<NodeHandle, EngineError> {
            let node = engine.create_element(ElementTag::Div)?;
            if !id.is_empty() {
                engine.set_attribute(node, "id", id)?;
            }
            if !class.is_empty() {
                engine.set_attribute(node, "class", class)?;
            }
            engine.append_child(parent, node)?;
            Ok(node)
        };
        let page = element(root, "page", "")?;
        let border = element(page, "border", "")?;
        // Not shown: only its style is read.
        let hidden = element(root, "", "slot")?;
        let probe = element(hidden, "probe", "")?;
        let measured_size = element(hidden, "size", "")?;
        let mut boxes = Vec::new();
        for name in MarginBox::ALL {
            let slot = element(page, "", "slot")?;
            let content = element(slot, name.css_name(), "box")?;
            boxes.push(MarginBoxNode {
                name,
                slot,
                content,
            });
        }
        engine.set_attribute(
            hidden,
            "style",
            "visibility: hidden; width: 0; height: 0; overflow: hidden",
        )?;
        Ok(Self {
            engine,
            border,
            probe,
            size: measured_size,
            boxes,
            adopted: None,
            kind: None,
            generated: Vec::new(),
        })
    }

    /// Use the rules for a page of this size.
    fn show(
        &mut self,
        page: &PageKind,
        rules: &SheetRules,
        (width, height): (f64, f64),
        scale: f64,
    ) -> Result<(), EngineError> {
        self.engine
            .set_viewport(ViewportMetrics::from_logical_size(width, height, scale)?)?;
        if self.kind.as_ref() == Some(page) {
            return Ok(());
        }
        let adopted = self
            .engine
            .adopt_style_sheet(&rules.sheet)
            .map_err(|error| EngineError::Render(error.to_string()))?;
        if let Some(previous) = self.adopted.replace(adopted) {
            self.engine
                .remove_style_sheet(previous)
                .map_err(|error| EngineError::Render(error.to_string()))?;
        }
        self.kind = Some(page.clone());
        self.generated = rules.generated.clone();
        self.engine.update()?;
        Ok(())
    }

    /// The slot of each generated margin box: left, top, width, height.
    fn slots(
        &mut self,
        geometry: &PageGeometry,
    ) -> Result<Vec<(MarginBox, [f64; 4])>, EngineError> {
        let (width, height) = geometry.size;
        let [top, right, bottom, left] = geometry.margins;
        let across = (width - left - right).max(0.0);
        let down = (height - top - bottom).max(0.0);
        let mut slots = Vec::new();
        use MarginBox as B;
        for (name, rect) in [
            (B::TopLeftCorner, [0.0, 0.0, left, top]),
            (B::TopRightCorner, [width - right, 0.0, right, top]),
            (
                B::BottomRightCorner,
                [width - right, height - bottom, right, bottom],
            ),
            (B::BottomLeftCorner, [0.0, height - bottom, left, bottom]),
        ] {
            if self.generated.contains(&name) {
                slots.push((name, rect));
            }
        }
        for (names, y, depth) in [
            ([B::TopLeft, B::TopCenter, B::TopRight], 0.0, top),
            (
                [B::BottomLeft, B::BottomCenter, B::BottomRight],
                height - bottom,
                bottom,
            ),
        ] {
            for (name, start, length) in self.side(names, true, depth, across)? {
                slots.push((name, [left + start, y, length, depth]));
            }
        }
        for (names, x, depth) in [
            ([B::LeftTop, B::LeftMiddle, B::LeftBottom], 0.0, left),
            (
                [B::RightTop, B::RightMiddle, B::RightBottom],
                width - right,
                right,
            ),
        ] {
            for (name, start, length) in self.side(names, false, depth, down)? {
                slots.push((name, [x, top + start, depth, length]));
            }
        }
        Ok(slots)
    }

    /// The start and length of the generated boxes along one side of the
    /// page, which has `available` room and is `depth` deep.
    fn side(
        &mut self,
        names: [MarginBox; 3],
        horizontal: bool,
        depth: f64,
        available: f64,
    ) -> Result<Vec<(MarginBox, f64, f64)>, EngineError> {
        let mut sizes = [None; 3];
        for (name, size) in names.into_iter().zip(&mut sizes) {
            if self.generated.contains(&name) {
                *size = Some(self.content_sizes(name, horizontal, depth, available)?);
            }
        }
        let lengths = side_lengths(sizes, available);
        let starts = [0.0, (available - lengths[1]) / 2.0, available - lengths[2]];
        Ok((0..3)
            .filter(|&index| sizes[index].is_some())
            .map(|index| (names[index], starts[index], lengths[index]))
            .collect())
    }

    /// The outer min-content and max-content size of a margin box along its
    /// side of the page, which has `available` room.
    fn content_sizes(
        &mut self,
        name: MarginBox,
        horizontal: bool,
        depth: f64,
        available: f64,
    ) -> Result<ContentSizes, EngineError> {
        let MarginBoxNode { slot, content, .. } = self.margin_box(name)?;
        // A percentage is of the whole side, not of the box's own part of it.
        let length = self.length_along(content, horizontal, available)?;
        let fills = !horizontal && self.engine.computed_style(content)?.width.is_auto();
        let class = if fills { "box fill" } else { "box" };
        self.engine.set_attribute(content, "class", class)?;
        self.engine.set_attribute(
            content,
            "style",
            match length {
                Some(length) if horizontal => format!("width: {length}px !important"),
                Some(length) => format!("height: {length}px !important"),
                None => String::new(),
            },
        )?;
        let mut measure = |style: String| -> Result<f64, EngineError> {
            self.engine.set_attribute(slot, "style", style)?;
            let bounds = self.engine.bounds(slot)?;
            Ok(bounds.map_or(0.0, |rect| {
                f64::from(if horizontal { rect.width } else { rect.height })
            }))
        };
        let (min, max) = if horizontal {
            (
                measure("width: min-content".into())?,
                measure("width: max-content".into())?,
            )
        } else {
            let height = measure(format!("width: {depth}px"))?;
            (height, height)
        };
        Ok(ContentSizes {
            min,
            max,
            auto: length.is_none(),
        })
    }

    fn margin_box(&self, name: MarginBox) -> Result<MarginBoxNode, EngineError> {
        let found = self.boxes.iter().find(|one| one.name == name);
        found.copied().ok_or(EngineError::StaleHandle)
    }

    /// The used `width` or `height` of a margin box, `None` for `auto`.
    fn length_along(
        &self,
        content: NodeHandle,
        horizontal: bool,
        available: f64,
    ) -> Result<Option<f64>, EngineError> {
        let style = self.engine.computed_style(content)?;
        let length = if horizontal {
            &style.width
        } else {
            &style.height
        };
        let zero = LayoutUnit::zero();
        let whole = LayoutUnit::from_f64(available);
        Ok((!length.is_auto())
            .then(|| div_layout::resolve_length(length, whole, zero, zero).to_f64()))
    }

    /// Put the boxes where they are painted.
    fn place(
        &mut self,
        geometry: &PageGeometry,
        slots: &[(MarginBox, [f64; 4])],
    ) -> Result<(), EngineError> {
        let [top, right, bottom, left] = geometry.margins;
        self.engine.set_attribute(
            self.border,
            "style",
            format!("top: {top}px; right: {right}px; bottom: {bottom}px; left: {left}px"),
        )?;
        let across = geometry.size.0 - left - right;
        let down = geometry.size.1 - top - bottom;
        for index in 0..self.boxes.len() {
            let MarginBoxNode {
                name,
                slot,
                content,
            } = self.boxes[index];
            let Some((_, [x, y, width, height])) = slots.iter().find(|(one, _)| *one == name)
            else {
                self.engine.set_attribute(slot, "style", "display: none")?;
                continue;
            };
            let sides = name.sides();
            let style = self.engine.computed_style(content)?;
            // `vertical-align` places the content as in a table cell.
            let text = match style.vertical_align {
                VerticalAlign::Middle => "center",
                VerticalAlign::Bottom | VerticalAlign::TextBottom => "flex-end",
                _ => "flex-start",
            };
            let auto = (style.width.is_auto(), style.height.is_auto());
            let is_auto_margin = style.margin_left.is_auto() || style.margin_right.is_auto();
            // Across the margin, and in a corner both ways, a box with a size
            // of its own lies at the page area.
            let vertical = match sides {
                _ if auto.1 => "stretch",
                (_, Some(true)) => "flex-end",
                _ => "flex-start",
            };
            let horizontal = match sides {
                (Some(true), _) => "flex-end",
                _ => "flex-start",
            };
            self.engine.set_attribute(
                slot,
                "style",
                format!(
                    "left: {x}px; top: {y}px; width: {width}px; height: {height}px; \
                     align-items: {vertical}; justify-content: {horizontal}"
                ),
            )?;
            // Along its side a box is as long as its slot, or has the length
            // that the slot is made for.
            let mut class = String::from("box");
            let mut style = format!("justify-content: {text}");
            // Margins that are `auto` are 0 for a box wider than the margin it
            // is in, which then sticks out on the other side.
            if !auto.0 && sides.0 == Some(true) && sides.1.is_none() {
                let length = self.length_along(content, true, *width)?;
                if is_auto_margin && length.is_some_and(|length| length > *width) {
                    style.push_str("; margin-left: 0 !important; margin-right: 0 !important");
                }
            }
            if auto.0 {
                // The limits of its width count across the margin alone.
                let across = sides.0.is_some();
                class.push_str(if across { " fill" } else { " wide" });
            } else if sides.0.is_none() {
                if let Some(length) = self.length_along(content, true, across)? {
                    write!(style, "; width: {length}px !important").expect("a string");
                }
            }
            if sides.1.is_none() {
                match self.length_along(content, false, down)? {
                    None => class.push_str(" high"),
                    Some(length) => {
                        write!(style, "; height: {length}px !important").expect("a string");
                    }
                }
            }
            self.engine.set_attribute(content, "class", &class)?;
            self.engine.set_attribute(content, "style", &style)?;
        }
        Ok(())
    }

    /// What the margin boxes count from. Each has the counters to itself, so
    /// that one which counts on changes nothing for the next.
    fn set_counters(&mut self, counters: &BTreeMap<String, i32>) -> Result<(), EngineError> {
        let counters = counters
            .iter()
            .map(|(name, value)| CounterOperation {
                name: name.clone(),
                value: *value,
            })
            .collect();
        let style = Style::default().with_declaration(div_style::Declaration {
            property: StyleProperty::CounterReset,
            value: StyleValue::Renderer(RendererStyleValue::CounterReset(counters)),
        });
        for index in 0..self.boxes.len() {
            self.engine.apply_style(self.boxes[index].slot, &style)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct ContentSizes {
    min: f64,
    max: f64,
    /// Whether the size is `auto`; otherwise both sizes are the used one.
    auto: bool,
}

/// The lengths of three boxes along a side of the page: the first, the one in
/// the middle and the last (section 5.3.2). A box without content is `None`.
fn side_lengths(boxes: [Option<ContentSizes>; 3], available: f64) -> [f64; 3] {
    let absent = ContentSizes {
        min: 0.0,
        max: 0.0,
        auto: false,
    };
    let [first, middle, last] = boxes.map(|one| one.unwrap_or(absent));
    if boxes[1].is_none() {
        return match (first.auto, last.auto) {
            (true, true) => {
                let (first, last) = flex_fit(first, last, 0.5, available);
                [first, 0.0, last]
            }
            (true, false) => [(available - last.max).max(0.0), 0.0, last.max],
            (false, true) => [first.max, 0.0, (available - first.max).max(0.0)],
            (false, false) => [first.max, 0.0, last.max],
        };
    }
    // The outer two are one box, twice as large as the larger of them, so
    // that the middle one is in the middle.
    let outer = ContentSizes {
        min: 2.0 * first.min.max(last.min),
        max: 2.0 * first.max.max(last.max),
        auto: first.auto || last.auto,
    };
    let middle = match (middle.auto, outer.auto) {
        (true, true) => flex_fit(middle, outer, 1.0 / 3.0, available).0,
        (true, false) => (available - outer.max).max(0.0),
        (false, _) => middle.max,
    };
    let rest = ((available - middle) / 2.0).max(0.0);
    let outer = |one: ContentSizes| if one.auto { rest } else { one.max };
    [outer(first), middle, outer(last)]
}

/// Share `available` between two boxes (section 5.3.2.2): room beyond their
/// max-content sizes in proportion to those, room beyond their min-content
/// sizes in proportion to what is missing, and too little room in proportion
/// to the min-content sizes. `a` gets the part `empty` when neither has
/// anything to go by.
fn flex_fit(a: ContentSizes, b: ContentSizes, empty: f64, available: f64) -> (f64, f64) {
    let share = |base: (f64, f64), factors: (f64, f64)| {
        let room = available - base.0 - base.1;
        let sum = factors.0 + factors.1;
        let part = if sum > 0.0 { factors.0 / sum } else { empty };
        (
            (base.0 + room * part).max(0.0),
            (base.1 + room * (1.0 - part)).max(0.0),
        )
    };
    if a.max + b.max <= available {
        share((a.max, b.max), (a.max, b.max))
    } else if a.min + b.min <= available {
        share((a.min, b.min), (a.max - a.min, b.max - b.min))
    } else {
        share((a.min, b.min), (a.min, b.min))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sizes(min: f64, max: f64) -> Option<ContentSizes> {
        Some(ContentSizes {
            min,
            max,
            auto: true,
        })
    }

    fn fixed(size: f64) -> Option<ContentSizes> {
        Some(ContentSizes {
            min: size,
            max: size,
            auto: false,
        })
    }

    /// The rules of CSS Paged Media 3, section 5.3.2, worked out by hand.
    #[test]
    fn boxes_share_a_side_of_the_page() {
        let cases = [
            // One box takes the side.
            ([sizes(20.0, 50.0), None, None], [600.0, 0.0, 0.0]),
            // Room beyond the max-content sizes, 100 and 200, is shared 1:2.
            (
                [sizes(20.0, 100.0), None, sizes(20.0, 200.0)],
                [200.0, 0.0, 400.0],
            ),
            // 800 don't fit, 200 do: 400 more, shared 300:300.
            (
                [sizes(100.0, 400.0), None, sizes(100.0, 400.0)],
                [300.0, 0.0, 300.0],
            ),
            // Not even the min-content sizes fit: 300 too many, shared 1:2.
            (
                [sizes(300.0, 300.0), None, sizes(600.0, 600.0)],
                [200.0, 0.0, 400.0],
            ),
            // The middle box is centred: 100 and twice 100 share 1:2.
            (
                [sizes(10.0, 100.0), sizes(10.0, 100.0), sizes(10.0, 40.0)],
                [200.0, 200.0, 200.0],
            ),
            ([None, sizes(10.0, 100.0), None], [0.0, 600.0, 0.0]),
            (
                [fixed(50.0), fixed(100.0), sizes(5.0, 5.0)],
                [50.0, 100.0, 250.0],
            ),
            ([fixed(50.0), None, sizes(5.0, 5.0)], [50.0, 0.0, 550.0]),
        ];
        for (boxes, expected) in cases {
            let lengths = side_lengths(boxes, 600.0);
            for (length, expected) in lengths.iter().zip(expected) {
                assert!((length - expected).abs() < 1e-9, "{boxes:?}: {lengths:?}");
            }
        }
    }
}
