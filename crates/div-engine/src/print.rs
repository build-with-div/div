//! Printing: the document laid out in pages, with `@page` rules, page breaks
//! and margin boxes, as one picture for each page.
//!
//! [`Engine::print`] lays the live document out a second time, for paper:
//! `@media print` applies, and the page area stands for the window. Then the
//! document is as it was: the window's layout, scroll offsets and
//! `matchMedia()` lists don't change, and no transition starts.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use div_compositor::SceneRect;
use div_dom::NodeId;
use div_geometry::{LayoutUnit, PhysicalSize, ViewportMetrics};
use div_layout::pages::{can_inset_first_page, layout_pages, FlowPage, PagedStyles};
use div_layout::Fragment;
use div_paint::{PageBitmap, RecordedPicture};
use div_style::page_rule::PageKind;
use div_style::{Direction, InvalidationClass};

use crate::page_boxes::{texts, PageBoxes, PageGeometry};
use crate::{Engine, EngineError};

/// CSS pixels in an inch.
const INCH: f64 = 96.0;

/// How much smaller a document is printed at most, so that what is wider than
/// the page area fits on it. Chrome 147 stops there too (the `wide-` cases of
/// `tests/fidelity/fixtures/print-v1`).
const MOST_SHRINKING: f64 = 1.5;

/// The margins of a page in CSS pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageMargins {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

impl PageMargins {
    /// The same margin on every side.
    pub const fn all(margin: f64) -> Self {
        Self {
            top: margin,
            right: margin,
            bottom: margin,
            left: margin,
        }
    }
}

/// The paper, and how a document is put on it. `@page` rules of the document
/// win: their `size` replaces the paper's size and their margins the margins.
#[derive(Debug, Clone, PartialEq)]
pub struct PrintOptions {
    /// The paper's width and height in CSS pixels, of which an inch has 96.
    /// Letter paper unless you set it, as in the DevTools protocol's
    /// `Page.printToPDF`.
    pub paper: (f64, f64),
    /// Turn the paper on its side.
    pub landscape: bool,
    /// The margins where no `@page` rule sets one: 28 points unless you set
    /// them, which is what Chrome makes of the 0.4 inches that are the default
    /// of `Page.printToPDF`.
    pub margins: PageMargins,
    /// Pixels for an inch of paper: 96 makes a CSS pixel one pixel.
    pub resolution: f64,
}

impl Default for PrintOptions {
    fn default() -> Self {
        Self {
            paper: (8.5 * INCH, 11.0 * INCH),
            landscape: false,
            margins: PageMargins::all(28.0 / 72.0 * INCH),
            resolution: INCH,
        }
    }
}

impl PrintOptions {
    /// Paper of a size in millimetres.
    pub fn with_paper_millimetres(mut self, width: f64, height: f64) -> Self {
        self.paper = (width * INCH / 25.4, height * INCH / 25.4);
        self
    }

    pub(crate) fn paper_size(&self) -> (f64, f64) {
        let (width, height) = self.paper;
        if self.landscape {
            (height, width)
        } else {
            (width, height)
        }
    }

    /// The page area without `@page` rules, whose size media queries see.
    fn default_area(&self) -> (f64, f64) {
        let (width, height) = self.paper_size();
        let PageMargins {
            top,
            right,
            bottom,
            left,
        } = self.margins;
        (
            (width - left - right).max(0.0),
            (height - top - bottom).max(0.0),
        )
    }

    pub(crate) fn scale(&self) -> f64 {
        self.resolution / INCH
    }

    fn check(&self) -> Result<(), EngineError> {
        let PageMargins {
            top,
            right,
            bottom,
            left,
        } = self.margins;
        let sizes = [self.paper.0, self.paper.1, self.resolution];
        let is_valid = sizes.iter().all(|size| size.is_finite() && *size > 0.0)
            && [top, right, bottom, left]
                .iter()
                .all(|margin| margin.is_finite());
        if is_valid {
            Ok(())
        } else {
            Err(EngineError::Render(
                "the paper, the margins or the resolution is not a size".into(),
            ))
        }
    }
}

/// A piece of text on a page.
#[derive(Debug, Clone, PartialEq)]
pub struct PrintedText {
    pub text: String,
    /// Its place on the page, in CSS pixels, before transforms.
    pub rect: SceneRect,
}

/// One page.
#[derive(Clone)]
pub struct PrintedPage {
    /// Counted from 1.
    pub number: usize,
    /// The name its content has from the `page` property.
    pub name: Option<String>,
    /// Whether it is a left page, which `@page :left` rules are for.
    pub is_left: bool,
    /// The page's width and height in CSS pixels.
    pub size: (f64, f64),
    /// The page area: where the document's content is.
    pub area: SceneRect,
    /// The document's text on the page, in the order of the layout.
    pub content: Vec<PrintedText>,
    /// The text of the margin boxes: headers and footers.
    pub margin_content: Vec<PrintedText>,
    sheet: RecordedPicture,
    /// The document's part, and its place in pixels.
    document: (RecordedPicture, (f32, f32)),
}

impl PrintedPage {
    /// The page's pixels, at the resolution the document was printed for.
    pub fn rasterize(&self) -> Result<PageBitmap, EngineError> {
        let (content, place) = &self.document;
        div_paint::raster_page(&self.sheet, (content, *place)).map_err(EngineError::Render)
    }

    /// The page as a PNG file, at the resolution the document was printed for.
    pub fn to_png(&self) -> Result<Vec<u8>, EngineError> {
        self.rasterize()?.to_png().map_err(EngineError::Render)
    }

    /// The document's text on the page, one piece on each line.
    pub fn text(&self) -> String {
        joined(&self.content)
    }

    /// The text of the margin boxes, one piece on each line.
    pub fn margin_text(&self) -> String {
        joined(&self.margin_content)
    }
}

impl std::fmt::Debug for PrintedPage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PrintedPage")
            .field("number", &self.number)
            .field("name", &self.name)
            .field("size", &self.size)
            .field("area", &self.area)
            .finish_non_exhaustive()
    }
}

fn joined(texts: &[PrintedText]) -> String {
    let texts: Vec<_> = texts.iter().map(|one| one.text.trim()).collect();
    texts.join("\n")
}

/// A document in pages. It keeps what it shows, so the live document can
/// change or go away before a page is rastered.
#[derive(Debug, Clone)]
pub struct PrintedDocument {
    pub pages: Vec<PrintedPage>,
}

/// A page before it is painted.
struct PlannedPage {
    kind: PageKind,
    geometry: PageGeometry,
    /// The layout its content is from, and the page of it.
    content: (usize, usize),
}

/// How large the document is on the paper: a page area of `width` CSS pixels
/// is one of `width * shrink` for the document.
#[derive(Clone, Copy)]
struct PageScale {
    /// Device pixels for a CSS pixel of the paper.
    paper: f64,
    shrink: f64,
}

/// The layouts made so far, one for each size of page area.
#[derive(Default)]
struct Flows {
    keys: Vec<(PhysicalSize, LayoutUnit)>,
    pages: Vec<Vec<FlowPage>>,
}

impl Flows {
    /// The pages of the `group`th run: from one forced break to the next, or
    /// with `whole` all pages.
    fn run(&self, flow: usize, group: usize, whole: bool) -> Option<Range<usize>> {
        let pages = &self.pages[flow];
        if whole {
            return (group == 0).then_some(0..pages.len());
        }
        let mut starts = (0..pages.len()).filter(|&page| page == 0 || pages[page].starts_run);
        let start = starts.nth(group)?;
        Some(start..starts.next().unwrap_or(pages.len()))
    }

    fn run_count(&self, flow: usize) -> usize {
        let later = self.pages[flow].iter().skip(1);
        1 + later.filter(|page| page.starts_run).count()
    }
}

/// What printing changes for a while.
struct LiveState {
    viewport: ViewportMetrics,
    scroll: Vec<(NodeId, f32, f32)>,
    match_media_lists: crate::match_media::MatchMediaLists,
    scroll_notifications: crate::scroll_notifications::ScrollNotifications,
    scroll_animations:
        BTreeMap<crate::ScrollAnimationId, crate::animation::ScrollAnimationInstance>,
}

impl Engine {
    /// Lay the document out in pages and record each one. Nothing is sent to
    /// a printer, and the live document stays as it is.
    ///
    /// ```
    /// use div_engine::{Engine, PrintOptions, ViewportMetrics};
    ///
    /// let viewport = ViewportMetrics::from_logical_size(800.0, 600.0, 1.0).unwrap();
    /// let mut engine = Engine::new(viewport).unwrap();
    /// let printed = engine.print(&PrintOptions::default()).unwrap();
    /// assert_eq!(printed.pages.len(), 1);
    /// let bitmap = printed.pages[0].rasterize().unwrap();
    /// assert_eq!((bitmap.width, bitmap.height), (816, 1056));
    /// ```
    pub fn print(&mut self, options: &PrintOptions) -> Result<PrintedDocument, EngineError> {
        options.check()?;
        self.update()?;
        let live = self.leave_the_window();
        let printed = self.print_for_paper(options);
        let restored = self.return_to_the_window(live);
        let printed = printed?;
        restored?;
        Ok(printed)
    }

    fn leave_the_window(&mut self) -> LiveState {
        let nodes: Vec<_> = self.slots.iter().filter_map(|slot| slot.node).collect();
        let scroll = nodes
            .into_iter()
            .filter_map(|node| {
                let data = self.document.node(node);
                (data.scroll_left != 0.0 || data.scroll_top != 0.0).then_some((
                    node,
                    data.scroll_left,
                    data.scroll_top,
                ))
            })
            .collect();
        LiveState {
            viewport: self.viewport,
            scroll,
            match_media_lists: std::mem::take(&mut self.match_media_lists),
            scroll_notifications: std::mem::take(&mut self.scroll_notifications),
            scroll_animations: std::mem::take(&mut self.scroll_animations),
        }
    }

    fn return_to_the_window(&mut self, live: LiveState) -> Result<(), EngineError> {
        self.printing = None;
        let resized = self.set_viewport(live.viewport);
        self.note_media_change();
        for (node, left, top) in live.scroll {
            let data = self.document.node_mut(node);
            data.scroll_left = left;
            data.scroll_top = top;
        }
        // The kept results are of the window's layout, but the changes since
        // then were not noted one by one.
        self.layout_cache = div_layout::LayoutCache::default();
        self.recording_reuse.forget();
        self.mark_dirty(InvalidationClass::Subtree);
        let updated = self.update().map(|_| ());
        self.match_media_lists = live.match_media_lists;
        self.scroll_notifications = live.scroll_notifications;
        self.scroll_animations = live.scroll_animations;
        resized?;
        updated
    }

    /// Make the page area the viewport and settle every style for it.
    fn style_for_paper(
        &mut self,
        page: &PageGeometry,
        scale: PageScale,
    ) -> Result<(), EngineError> {
        let [_, _, width, height] = page.area;
        self.set_viewport(ViewportMetrics::from_logical_size(
            width * scale.shrink,
            height * scale.shrink,
            scale.paper / scale.shrink,
        )?)?;
        self.note_media_change();
        self.synchronize_font_collection()?;
        self.apply_pending_selector_restyle()?;
        self.sync_generated_boxes()?;
        self.settle_container_queries()?;
        self.update_image_fallbacks()?;
        self.load_css_images();
        self.sync_browser_controls()?;
        self.sync_canvas_scheme();
        self.sync_top_layer_to_document()?;
        let scrollers = [
            Some(self.document.root()),
            self.document.document_element(),
            self.document.body_element(),
        ];
        for node in scrollers.into_iter().flatten() {
            let data = self.document.node_mut(node);
            data.scroll_left = 0.0;
            data.scroll_top = 0.0;
        }
        Ok(())
    }

    fn print_for_paper(&mut self, options: &PrintOptions) -> Result<PrintedDocument, EngineError> {
        let mut scale = PageScale {
            paper: options.scale(),
            shrink: 1.0,
        };
        // Neither the size nor the margins of `@page` rules change what media
        // queries see, so they can't decide on themselves.
        self.printing = Some(options.default_area());
        self.note_media_change();
        let rules = self.rule_set.page_rules(&self.media_values());
        // The page box inherits from the root element, as it is on paper.
        self.style_for_paper(&PageGeometry::of_area(options.default_area()), scale)?;
        let fonts = self.document.font_collection().clone();
        let root = self.document.document_element();
        let root = root.unwrap_or(self.document.root());
        let html = self.document.node(root).computed_style().clone();
        let mut boxes = PageBoxes::new(rules, &fonts, self.raster_configuration, options, &html)?;

        // The first page's area is the initial containing block. Its name is
        // known only when the document is styled.
        let mut first = PageKind {
            name: None,
            first: true,
            left: self.pages_go_left(),
        };
        let mut geometry = boxes.geometry(&first)?;
        self.style_for_paper(&geometry, scale)?;
        first.name = {
            let paged = PagedStyles::apply(&mut self.document);
            let name = paged.first_name(&self.document);
            paged.restore(&mut self.document);
            name
        };
        let named = boxes.geometry(&first)?;
        if named != geometry {
            geometry = named;
            self.style_for_paper(&geometry, scale)?;
        }
        let (mut flows, mut planned) = self.lay_out_pages(&mut boxes, &first, scale)?;
        // What is wider than its page makes the whole document smaller.
        let widest = planned
            .iter()
            .map(|page| {
                let (flow, index) = page.content;
                let width = page.geometry.area[2] * scale.paper;
                flows.pages[flow][index].right_edge.to_f64() / width
            })
            .fold(1.0, f64::max);
        // Less than a layout unit of the narrowest page is no overflow.
        if widest > 1.0 + 1e-4 && !first.left {
            scale.shrink = widest.min(MOST_SHRINKING);
            self.style_for_paper(&geometry, scale)?;
            (flows, planned) = self.lay_out_pages(&mut boxes, &first, scale)?;
        }
        let pages = self.record_pages(&mut boxes, &flows, planned, scale)?;
        Ok(PrintedDocument { pages })
    }

    fn lay_out_pages(
        &mut self,
        boxes: &mut PageBoxes,
        first: &PageKind,
        scale: PageScale,
    ) -> Result<(Flows, Vec<PlannedPage>), EngineError> {
        let hidden_details_content = self.hide_closed_details_content();
        let unboxed_svg_content = self.hide_unboxed_svg_content();
        let svg_html_styles = self.use_svg_html_styles();
        let image_styles = self.use_image_fallback_styles();
        self.refresh_native_control_geometry();
        let paged = PagedStyles::apply(&mut self.document);
        let mut flows = Flows::default();
        let planned = match self.plan_pages(&paged, boxes, first, scale, &mut flows, false) {
            // The runs differ from one size of page to the other.
            Ok(None) => self.plan_pages(&paged, boxes, first, scale, &mut flows, true),
            planned => planned,
        };
        paged.restore(&mut self.document);
        self.restore_image_styles(image_styles);
        self.restore_svg_html_styles(svg_html_styles);
        self.restore_unboxed_svg_content(unboxed_svg_content);
        self.restore_closed_details_content(hidden_details_content);
        let planned = planned?.ok_or_else(|| {
            EngineError::Render("the document's pages have no common layout".into())
        })?;
        Ok((flows, planned))
    }

    /// Whether pages follow each other from right to left, so that the first
    /// one is a left page (CSS Paged Media 3, section 4.2).
    fn pages_go_left(&self) -> bool {
        let html = self.document.document_element();
        let root = html.unwrap_or(self.document.root());
        self.document.node(root).style.direction == Direction::Rtl
    }

    fn record_pages(
        &mut self,
        boxes: &mut PageBoxes,
        flows: &Flows,
        planned: Vec<PlannedPage>,
        scale: PageScale,
    ) -> Result<Vec<PrintedPage>, EngineError> {
        let total = planned.len();
        let mut pages = Vec::with_capacity(total);
        let scale = scale.paper;
        for (index, page) in planned.into_iter().enumerate() {
            let PlannedPage {
                kind,
                geometry,
                content: (flow, flow_page),
            } = page;
            let (sheet, sheet_layout) = boxes.paint(&kind, total)?;
            let [left, top, width, height] = geometry.area;
            // Whole pixels, so that the content looks the same on each page.
            let place = ((left * scale).round(), (top * scale).round());
            let far = (
                ((left + width) * scale).round(),
                ((top + height) * scale).round(),
            );
            let text = |fragment: &Fragment, (x, y): (f64, f64)| -> Vec<PrintedText> {
                texts(fragment)
                    .into_iter()
                    .map(|(text, [left, top, width, height])| PrintedText {
                        text,
                        rect: SceneRect {
                            x: ((left + x) / scale) as f32,
                            y: ((top + y) / scale) as f32,
                            width: (width / scale) as f32,
                            height: (height / scale) as f32,
                        },
                    })
                    .collect()
            };
            let tree = Arc::new(flows.pages[flow][flow_page].tree(device_area(&geometry, scale)));
            let viewport = ViewportMetrics::from_physical_size(
                (far.0 - place.0).max(1.0) as u32,
                (far.1 - place.1).max(1.0) as u32,
                1.0,
            )?;
            self.lay_out_svg_html(&tree);
            div_paint::set_svg_html(self.svg_html_boxes());
            let recording = div_paint::record_page_area(&self.document, &tree, viewport);
            div_paint::set_svg_html(Default::default());
            let recording = recording.map_err(EngineError::Render)?;
            pages.push(PrintedPage {
                number: index + 1,
                name: kind.name.clone(),
                is_left: kind.left,
                size: geometry.size,
                area: SceneRect {
                    x: left as f32,
                    y: top as f32,
                    width: width as f32,
                    height: height as f32,
                },
                content: text(&tree, place),
                margin_content: text(&sheet_layout, (0.0, 0.0)),
                sheet,
                document: (recording, (place.0 as f32, place.1 as f32)),
            });
        }
        Ok(pages)
    }

    /// Decide what is on each page.
    ///
    /// A forced break, and so each name of a page, starts a run of pages that
    /// can come from a layout of its own page size. In a run, all pages are
    /// laid out with one size of page area: the smallest of what the rules
    /// give them. Only the first page of the document may be shorter or
    /// taller than the others, which `@page :first` is mostly used for.
    ///
    /// With `whole`, the document is one run. Returns `None` if the runs
    /// differ between two page sizes.
    fn plan_pages(
        &mut self,
        paged: &PagedStyles,
        boxes: &mut PageBoxes,
        first: &PageKind,
        scale: PageScale,
        flows: &mut Flows,
        whole: bool,
    ) -> Result<Option<Vec<PlannedPage>>, EngineError> {
        let mut planned: Vec<PlannedPage> = Vec::new();
        let kind = |name: &Option<String>, number: usize| PageKind {
            name: name.clone(),
            first: number == 1,
            left: (number % 2 == 1) == first.left,
        };
        let paper = scale.paper;
        let area = device_area(&boxes.geometry(first)?, paper);
        let start = self.flow(paged, area, LayoutUnit::zero(), flows)?;
        let count = if whole { 1 } else { flows.run_count(start) };
        for group in 0..count {
            let number = planned.len() + 1;
            let Some(run) = flows.run(start, group, whole) else {
                return Ok(None);
            };
            let names: Vec<_> = flows.pages[start][run]
                .iter()
                .map(|page| page.name.clone())
                .collect();
            let area = device_area(&boxes.geometry(&kind(&names[0], number))?, paper);
            let mut flow = self.flow(paged, area, LayoutUnit::zero(), flows)?;
            let Some(mut run) = flows.run(flow, group, whole) else {
                return Ok(None);
            };
            if run.len() > 1 {
                // A page after the second is like the second or the third.
                let mut width = area.width;
                let mut height = None;
                for name in &names {
                    for later in 1..run.len().min(3) {
                        let page = boxes.geometry(&kind(name, number + later))?;
                        let page = device_area(&page, paper);
                        width = width.min_of(page.width);
                        height = Some(height.map_or(page.height, |one| page.height.min_of(one)));
                    }
                }
                let mut height = height.unwrap_or(area.height);
                let mut inset = LayoutUnit::zero();
                if number == 1 && can_inset_first_page(&self.document) {
                    inset = height - area.height;
                } else {
                    height = height.min_of(area.height);
                }
                flow = self.flow(paged, PhysicalSize::new(width, height), inset, flows)?;
                run = match flows.run(flow, group, whole) {
                    Some(run) => run,
                    None => return Ok(None),
                };
            }
            if !whole && flows.run_count(flow) != count {
                return Ok(None);
            }
            for page in run {
                let name = &flows.pages[flow][page].name;
                let kind = kind(name, planned.len() + 1);
                planned.push(PlannedPage {
                    geometry: boxes.geometry(&kind)?,
                    kind,
                    content: (flow, page),
                });
            }
        }
        Ok(Some(planned))
    }

    /// The document in pages of this size, laid out once.
    fn flow(
        &mut self,
        paged: &PagedStyles,
        area: PhysicalSize,
        first_inset: LayoutUnit,
        flows: &mut Flows,
    ) -> Result<usize, EngineError> {
        let key = (area, first_inset);
        if let Some(index) = flows.keys.iter().position(|one| *one == key) {
            return Ok(index);
        }
        let pages = layout_pages(&mut self.document, paged, area, first_inset)
            .map_err(EngineError::Render)?;
        flows.keys.push(key);
        flows.pages.push(pages);
        Ok(flows.pages.len() - 1)
    }
}

fn device_area(geometry: &PageGeometry, scale: f64) -> PhysicalSize {
    let [_, _, width, height] = geometry.area;
    PhysicalSize::new(
        LayoutUnit::from_f64(width * scale),
        LayoutUnit::from_f64(height * scale),
    )
}
