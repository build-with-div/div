//! Printing: the document laid out in pages, with `@page` rules, page breaks
//! and margin boxes, as one picture for each page.
//!
//! [`Engine::print`] lays the live document out a second time, for paper:
//! `@media print` applies, and the page area stands for the window. Then the
//! document is as it was: the window's layout, scroll offsets and
//! `matchMedia()` lists don't change, and no transition starts.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::sync::Arc;

use div_compositor::SceneRect;
use div_dom::NodeId;
use div_geometry::{LayoutUnit, PhysicalSize, ViewportMetrics};
use div_layout::pages::{lay_out, paginate, right_edge, PageBreaks, PagedFlow, PaperStyles};
use div_layout::Fragment;
use div_paint::{PageBitmap, PageContent, PdfLinkTarget, PdfPage, RecordedPicture};
use div_style::stylesheet::page_rule::PageKind;
use div_style::{Direction, InvalidationClass};

use crate::page_boxes::{PageBoxes, PageGeometry};
use crate::print_links::{page_links, LinkGoal, LinkTarget, PrintedLink};
use crate::printed_text::{texts, Place};
use crate::{Engine, EngineError, NodeHandle};

/// CSS pixels in an inch.
const INCH: f64 = 96.0;

/// How much smaller a document is printed at most, so that what is wider than
/// the page area fits on it. Chrome 147 stops there too (the `wide-` cases of
/// `tests/fidelity/fixtures/print-v1`).
const MOST_SHRINKING: f64 = 1.5;

/// How often the pages are laid out again because a box follows its anchor
/// over a page break. Boxes that have not come to rest then stay where they
/// are.
const ANCHOR_PASSES: usize = 8;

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
    /// The links of the document's content that go to an address with a
    /// scheme, or to a place in the document.
    pub links: Vec<PrintedLink>,
    sheet: RecordedPicture,
    document: PageContent,
}

impl PrintedPage {
    /// The page's pixels, at the resolution the document was printed for.
    pub fn rasterize(&self) -> Result<PageBitmap, EngineError> {
        div_paint::raster_page(&self.sheet, &self.document).map_err(EngineError::Render)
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
    /// The pages in their order. Take some out for a file of the others: a
    /// link to a page that is not there is left out.
    pub pages: Vec<PrintedPage>,
    /// Pixels for an inch of paper.
    resolution: f64,
}

impl PrintedDocument {
    /// All pages as a PDF file. Text stays text, which a reader can search
    /// and copy, links can be followed, and shapes stay shapes at any size;
    /// what PDF can't say, such as a blur, is an image at the resolution of
    /// [`PrintOptions::resolution`]. Headings are not marked.
    pub fn to_pdf(&self, title: &str) -> Result<Vec<u8>, EngineError> {
        let points = |length: f64| (length * 72.0 / INCH) as f32;
        // Where each page is in the file, by its number.
        let numbers = self.pages.iter().map(|page| page.number);
        let places: HashMap<usize, usize> = numbers.zip(0..).collect();
        let pages: Vec<_> = self
            .pages
            .iter()
            .map(|page| PdfPage {
                size: (points(page.size.0), points(page.size.1)),
                sheet: &page.sheet,
                content: &page.document,
                links: page
                    .links
                    .iter()
                    .filter_map(|PrintedLink { rect, target }| {
                        let rect = [rect.x, rect.y, rect.width, rect.height];
                        let target = match target {
                            LinkTarget::Address(address) => PdfLinkTarget::Address(address),
                            LinkTarget::Page { number, top } => {
                                PdfLinkTarget::Page(*places.get(number)?, points(*top))
                            }
                        };
                        Some((rect.map(|side| points(side.into())), target))
                    })
                    .collect(),
            })
            .collect();
        div_paint::write_pdf(&pages, title, self.resolution as f32).map_err(EngineError::Render)
    }
}

/// A page before it is painted.
struct PlannedPage {
    kind: PageKind,
    geometry: PageGeometry,
    /// The flow its content is from, and the page of it.
    content: (usize, usize),
}

/// How large the document is on the paper: a page area of `width` CSS pixels
/// is one of `width * shrink` for the document.
#[derive(Clone, Copy)]
struct PageScale {
    /// Device pixels for a CSS pixel of the paper, and of the document before
    /// it is made smaller.
    paper: f64,
    shrink: f64,
}

impl PageScale {
    /// The document's device pixels for a CSS pixel of the paper.
    fn content(self) -> f64 {
        self.paper * self.shrink
    }
}

/// The flows, their pages, and how many times as wide as its page area the
/// document is.
type PlannedFlows = (Vec<Flow>, Vec<PlannedPage>, f64);

/// The document laid out for one width of the page area, with its pages.
struct Flow {
    width: LayoutUnit,
    /// The number of its first page that is used, and which page that is.
    numbered: (usize, usize),
    /// The first page of each run: from one forced break to the next.
    starts: Vec<usize>,
    paged: PagedFlow,
}

impl Flow {
    fn new(width: LayoutUnit, numbered: (usize, usize), paged: PagedFlow) -> Self {
        let pages = &paged.pages;
        let starts = (0..pages.len()).filter(|&page| page == 0 || pages[page].starts_run);
        Self {
            width,
            numbered,
            starts: starts.collect(),
            paged,
        }
    }

    /// The pages of the `run`th run, or with `whole` all pages.
    fn run(&self, run: usize, whole: bool) -> Option<Range<usize>> {
        let end = self.paged.pages.len();
        if whole {
            return (run == 0).then_some(0..end);
        }
        let start = *self.starts.get(run)?;
        Some(start..self.starts.get(run + 1).copied().unwrap_or(end))
    }

    fn run_count(&self) -> usize {
        self.starts.len()
    }

    /// Whether the flow was broken as if `page` had this number: `@page`
    /// rules can only ask for the first page and for left and right ones.
    fn has_number(&self, page: usize, number: usize) -> bool {
        let (first, at) = self.numbered;
        page + first == number + at
            || (number > 1 && page + first > 1 + at && (page + first + number + at) % 2 == 0)
    }
}

/// What printing changes for a while.
struct LiveState {
    viewport: ViewportMetrics,
    anchored: crate::anchored_boxes::WindowPlacements,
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
        let hidden = self.effects_without_a_box();
        let restored = self.return_to_the_window(live, &hidden);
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
            anchored: self.put_anchored_boxes_aside(),
            scroll,
            match_media_lists: std::mem::take(&mut self.match_media_lists),
            scroll_notifications: std::mem::take(&mut self.scroll_notifications),
            scroll_animations: std::mem::take(&mut self.scroll_animations),
        }
    }

    /// `hidden` are the elements whose animations and transitions end because
    /// they had no box on paper.
    fn return_to_the_window(
        &mut self,
        live: LiveState,
        hidden: &[NodeHandle],
    ) -> Result<(), EngineError> {
        self.printing = None;
        self.change_colors_for(false);
        self.restyle_elements_later(self.nodes_in_transition());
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
        self.return_anchored_boxes(live.anchored);
        self.recording_reuse.forget();
        self.cancel_effects_later(hidden);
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
            scale.paper,
        )?)?;
        self.note_media_change();
        self.synchronize_font_collection()?;
        self.apply_pending_selector_restyle()?;
        self.sync_generated_boxes()?;
        // The place of a box with an anchor depends on how far the page is
        // scrolled, and paper is not.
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
        self.settle_layout_reads()?;
        self.update_image_fallbacks()?;
        self.load_css_images();
        self.sync_browser_controls()?;
        self.sync_canvas_scheme();
        self.sync_top_layer_to_document()?;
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
        self.change_colors_for(true);
        self.restyle_elements_later(self.nodes_in_transition());
        self.note_media_change();
        let rules = self.rule_set.page_rules(&self.media_values());
        // The page box inherits from the root element, as it is on paper.
        self.style_for_paper(&PageGeometry::of_area(options.default_area()), scale)?;
        let fonts = self.document.font_collection().clone();
        let root = self.document.document_element();
        let root = root.unwrap_or(self.document.root());
        let html = self.document.node(root).computed_style().clone();
        let mut boxes = PageBoxes::new(
            rules,
            &fonts,
            self.raster_configuration,
            self.css_images.loader.clone(),
            options,
            &html,
            self.user_palette().copied(),
        )?;

        // The first page's area is the initial containing block. Its name is
        // known only when the document is styled.
        let mut first = PageKind {
            name: None,
            first: true,
            left: self.pages_go_left(),
        };
        let mut geometry = boxes.geometry(&first)?;
        self.style_for_paper(&geometry, scale)?;
        first.name = PageBreaks::of(&self.document).first_name;
        let named = boxes.geometry(&first)?;
        if named != geometry {
            geometry = named;
            self.style_for_paper(&geometry, scale)?;
        }
        let (mut flows, mut planned, widest) =
            self.lay_out_with_anchors(&mut boxes, &first, scale)?;
        // What is wider than its page makes the whole document smaller. To
        // the left of a right-to-left document there is no such thing.
        if widest > 1.0 && !first.left {
            scale.shrink = widest.min(MOST_SHRINKING);
            self.style_for_paper(&geometry, scale)?;
            (flows, planned, _) = self.lay_out_with_anchors(&mut boxes, &first, scale)?;
        }
        let pages = self.record_pages(&mut boxes, &flows, planned, scale)?;
        Ok(PrintedDocument {
            pages,
            resolution: options.resolution,
        })
    }

    /// Break the document into pages, with the boxes that have an anchor at
    /// the place the page breaks give it.
    fn lay_out_with_anchors(
        &mut self,
        boxes: &mut PageBoxes,
        first: &PageKind,
        scale: PageScale,
    ) -> Result<PlannedFlows, EngineError> {
        let mut planned = self.lay_out_pages(boxes, first, scale)?;
        for _ in 0..ANCHOR_PASSES {
            let (flows, _, _) = &planned;
            if flows.is_empty() || !self.follow_anchors_in(|| flows[0].paged.flow())? {
                break;
            }
            planned = self.lay_out_pages(boxes, first, scale)?;
        }
        Ok(planned)
    }

    /// Break the document into pages. Also returns how many times as wide as
    /// its page area the document is, at least 1.
    fn lay_out_pages(
        &mut self,
        boxes: &mut PageBoxes,
        first: &PageKind,
        scale: PageScale,
    ) -> Result<PlannedFlows, EngineError> {
        let hidden_details_content = self.hide_closed_details_content();
        let unboxed_svg_content = self.hide_unboxed_svg_content();
        let svg_html_styles = self.use_svg_html_styles();
        let image_styles = self.use_image_fallback_styles();
        self.refresh_native_control_geometry();
        let paper = PaperStyles::apply(&mut self.document);
        let planned = match self.plan_pages(boxes, first, scale, false) {
            // The runs differ from one width of the page to the other.
            Ok(None) => self.plan_pages(boxes, first, scale, true),
            planned => planned,
        };
        paper.restore(&mut self.document);
        self.restore_image_styles(image_styles);
        self.restore_svg_html_styles(svg_html_styles);
        self.restore_unboxed_svg_content(unboxed_svg_content);
        self.restore_closed_details_content(hidden_details_content);
        planned?
            .ok_or_else(|| EngineError::Render("the document's pages have no common layout".into()))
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
        flows: &[Flow],
        planned: Vec<PlannedPage>,
        scale: PageScale,
    ) -> Result<Vec<PrintedPage>, EngineError> {
        let total = planned.len();
        let mut pages = Vec::with_capacity(total);
        let links = self.document_links();
        let mut links_on_pages = Vec::with_capacity(total);
        // The page of each element that a link goes to, and how far down it is
        // there.
        let mut places: HashMap<NodeId, (usize, f64)> = HashMap::new();
        let content_scale = scale.content();
        let shrink = scale.shrink;
        let scale = scale.paper;
        for (index, page) in planned.into_iter().enumerate() {
            let PlannedPage {
                kind,
                geometry,
                content: (flow, flow_page),
            } = page;
            let (sheet, sheet_texts) = boxes.paint(&kind, total)?;
            let [left, top, width, height] = geometry.area;
            // Whole pixels, so that the content looks the same on each page.
            let place = ((left * scale).round(), (top * scale).round());
            let far = (
                ((left + width) * scale).round(),
                ((top + height) * scale).round(),
            );
            let size = device_area(&geometry, content_scale);
            let room = size.height.to_f64();
            // The text around the page is in the tree as well.
            let is_here = |[_, top, _, height]: [f64; 4]| {
                let middle = top + height / 2.0;
                (0.0..room).contains(&middle) || (height > room && top < room && top + height > 0.0)
            };
            let sheet_size = (geometry.size.0 * scale, geometry.size.1 * scale);
            let is_on_sheet = |[left, top, width, height]: [f64; 4]| {
                left < sheet_size.0
                    && top < sheet_size.1
                    && left + width > 0.0
                    && top + height > 0.0
            };
            type Shown<'a> = &'a dyn Fn(Place) -> bool;
            type Texts = Vec<(String, Place)>;
            let text = |texts: Texts, (x, y): (f64, f64), smaller: f64, shown: Shown<'_>| {
                texts
                    .into_iter()
                    .filter(|(_, rect)| shown(*rect))
                    .map(|(text, [left, top, width, height])| PrintedText {
                        text,
                        rect: SceneRect {
                            x: ((left / smaller + x) / scale) as f32,
                            y: ((top / smaller + y) / scale) as f32,
                            width: (width / smaller / scale) as f32,
                            height: (height / smaller / scale) as f32,
                        },
                    })
                    .collect::<Vec<_>>()
            };
            let tree = flows[flow].paged.tree(&self.document, flow_page, size);
            let tree = Arc::new(tree);
            let area = (far.0 - place.0, far.1 - place.1);
            let viewport = ViewportMetrics::from_physical_size(
                (area.0 * shrink).ceil().max(1.0) as u32,
                (area.1 * shrink).ceil().max(1.0) as u32,
                1.0,
            )?;
            self.lay_out_svg_html(&tree);
            div_paint::set_svg_html(self.svg_html_boxes());
            let recording = div_paint::record_page_area(&self.document, &tree, viewport);
            div_paint::set_svg_html(Default::default());
            let recording = recording.map_err(EngineError::Render)?;
            let page_area = (size.width.to_f64(), size.height.to_f64());
            let found = page_links(&self.document, &links, &tree, page_area);
            for (element, top) in found.places {
                let top = top / scale;
                places.entry(element).or_insert((index + 1, top));
            }
            links_on_pages.push(found.areas.into_iter().map(move |(link, area)| {
                let [left, top, right, bottom] = area;
                let rect = SceneRect {
                    x: ((left / shrink + place.0) / scale) as f32,
                    y: ((top / shrink + place.1) / scale) as f32,
                    width: ((right - left) / content_scale) as f32,
                    height: ((bottom - top) / content_scale) as f32,
                };
                (link, rect)
            }));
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
                content: text(texts(&self.document, &tree), place, shrink, &is_here),
                margin_content: text(sheet_texts, (0.0, 0.0), 1.0, &is_on_sheet),
                links: Vec::new(),
                sheet,
                document: PageContent {
                    picture: recording,
                    area: [place.0, place.1, area.0, area.1].map(|side| side as f32),
                    scale: (1.0 / shrink) as f32,
                },
            });
        }
        for (page, found) in pages.iter_mut().zip(links_on_pages) {
            let targeted = found.filter_map(|(link, rect)| {
                let target = match links.goal(link)? {
                    LinkGoal::Address(address) => LinkTarget::Address(address.clone()),
                    LinkGoal::Top => LinkTarget::Page {
                        number: 1,
                        top: 0.0,
                    },
                    LinkGoal::Element(element) => {
                        let (number, top) = *places.get(element)?;
                        LinkTarget::Page { number, top }
                    }
                };
                Some(PrintedLink { rect, target })
            });
            page.links = targeted.collect();
        }
        Ok(pages)
    }

    /// Decide what is on each page.
    ///
    /// A page is as high as the `@page` rules make it. Its width is that of
    /// the layout, so pages of different widths need more than one: a forced
    /// break, and so each name of a page, starts a run of pages that can come
    /// from a layout of its own. In a run, the narrowest page decides.
    ///
    /// With `whole`, the document is one run. Returns `None` if the runs
    /// differ between two widths.
    fn plan_pages(
        &mut self,
        boxes: &mut PageBoxes,
        first: &PageKind,
        scale: PageScale,
        whole: bool,
    ) -> Result<Option<PlannedFlows>, EngineError> {
        let flow_height = |geometry: &PageGeometry| flow_height(geometry, scale);
        let scale = scale.content();
        let kind = |name: &Option<String>, number: usize| PageKind {
            name: name.clone(),
            first: number == 1,
            left: (number % 2 == 1) == first.left,
        };
        let breaks = PageBreaks::of(&self.document);
        let area = device_area(&boxes.geometry(first)?, scale);
        let mut layouts: Vec<(LayoutUnit, Fragment)> = Vec::new();
        let mut flows: Vec<Flow> = Vec::new();
        let mut planned: Vec<PlannedPage> = Vec::new();
        let mut widest: f64 = 1.0;
        let mut width = area.width;
        let mut run_index = 0;
        loop {
            let number = planned.len() + 1;
            // The run in the layout of the last width, then in that of its own.
            let mut found = None;
            for _ in 0..3 {
                let flow = match flows.iter().position(|flow| {
                    flow.width == width
                        && flow
                            .run(run_index, whole)
                            .is_some_and(|run| flow.has_number(run.start, number))
                }) {
                    Some(flow) => flow,
                    None => {
                        let layout = match layouts.iter().position(|(one, _)| *one == width) {
                            Some(layout) => layout,
                            None => {
                                let size = PhysicalSize::new(width, area.height);
                                layouts.push((width, lay_out(&self.document, size)));
                                layouts.len() - 1
                            }
                        };
                        // Where the run starts in this layout is known when it
                        // has been broken once.
                        let known = flows.iter().find(|flow| flow.width == width);
                        let start = known
                            .and_then(|flow| flow.run(run_index, whole))
                            .map_or(0, |run| run.start);
                        let numbered = if known.is_some() {
                            (number, start)
                        } else {
                            (1, 0)
                        };
                        let mut height = |index: usize, name: Option<&String>| {
                            let number = (index + numbered.0).saturating_sub(numbered.1).max(1);
                            let geometry = boxes.geometry(&kind(&name.cloned(), number));
                            let geometry = geometry.map_err(|error| error.to_string())?;
                            Ok(flow_height(&geometry))
                        };
                        let root = layouts[layout].1.clone();
                        let paged = paginate(&self.document, &breaks, root, &mut height)
                            .map_err(EngineError::Render)?;
                        flows.push(Flow::new(width, numbered, paged));
                        flows.len() - 1
                    }
                };
                let Some(run) = flows[flow].run(run_index, whole) else {
                    return Ok(None);
                };
                let mut narrowest: Option<LayoutUnit> = None;
                for (index, page) in run.clone().enumerate() {
                    let name = &flows[flow].paged.pages[page].name;
                    let geometry = boxes.geometry(&kind(name, number + index))?;
                    let page_width = device_area(&geometry, scale).width;
                    narrowest = Some(narrowest.map_or(page_width, |one| one.min_of(page_width)));
                }
                let narrowest = narrowest.unwrap_or(width);
                let starts_there = flows[flow].has_number(run.start, number);
                found = Some((flow, run));
                if narrowest == width && starts_there {
                    break;
                }
                width = narrowest;
            }
            let Some((flow, run)) = found else {
                return Ok(None);
            };
            if !whole && flows[flow].run_count() != flows[0].run_count() {
                return Ok(None);
            }
            if let Some((_, root)) = layouts.iter().find(|(one, _)| *one == flows[flow].width) {
                let edge = right_edge(root);
                if edge > width {
                    widest = widest.max(edge.to_f64() / width.to_f64());
                }
            }
            for page in run {
                let name = &flows[flow].paged.pages[page].name;
                let kind = kind(name, planned.len() + 1);
                planned.push(PlannedPage {
                    geometry: boxes.geometry(&kind)?,
                    kind,
                    content: (flow, page),
                });
            }
            run_index += 1;
            if whole || run_index >= flows[0].run_count() {
                return Ok(Some((flows, planned, widest)));
            }
        }
    }
}

/// How much of the flow a page takes: whole CSS pixels of the document, so
/// the last one can be cut (the `page-of-` cases of `print-state-v1`).
fn flow_height(geometry: &PageGeometry, scale: PageScale) -> LayoutUnit {
    let [_, _, _, height] = geometry.area;
    // A height that is whole can miss that by a rounding error.
    let height = (height * scale.shrink * 64.0).round() / 64.0;
    LayoutUnit::from_f64(height.ceil() * scale.paper)
}

fn device_area(geometry: &PageGeometry, scale: f64) -> PhysicalSize {
    let [_, _, width, height] = geometry.area;
    PhysicalSize::new(
        LayoutUnit::from_f64(width * scale),
        LayoutUnit::from_f64(height * scale),
    )
}
