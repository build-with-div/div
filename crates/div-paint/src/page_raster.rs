//! Recording and rastering of printed pages.
//!
//! A page is two recordings: the sheet with its background, border and margin
//! boxes, and the document's content for the page area, which lies on it.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::ffi::CString;

use div_dom::Document;
use div_geometry::ViewportMetrics;
use div_layout::Fragment;
use skia_safe::{
    annotate, pdf, AlphaType, ClipOp, ColorSpace, ColorType, Data, EncodedImageFormat, ImageInfo,
    Rect,
};

use crate::{rasterize_picture, record_fragment, RecordedPicture};

thread_local! {
    static PAGE_AREA: Cell<bool> = const { Cell::new(false) };
}

/// Whether the recording under way leaves out the base colour of a document,
/// because the page's own background shows through it.
pub(crate) fn records_page_area() -> bool {
    PAGE_AREA.with(Cell::get)
}

struct PageAreaScope;

impl PageAreaScope {
    fn start() -> Self {
        PAGE_AREA.with(|flag| flag.set(true));
        Self
    }
}

impl Drop for PageAreaScope {
    fn drop(&mut self) {
        PAGE_AREA.with(|flag| flag.set(false));
    }
}

/// Record a page's content. `viewport` is the page area.
pub fn record_page_area(
    doc: &Document,
    fragment: &Fragment,
    viewport: ViewportMetrics,
) -> Result<RecordedPicture, String> {
    let _scope = PageAreaScope::start();
    record_fragment(doc, fragment, viewport)
}

/// The pixels of a printed page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageBitmap {
    pub width: u32,
    pub height: u32,
    /// Top to bottom rows of RGBA, 8 bits each. Every pixel is opaque.
    pub pixels: Vec<u8>,
}

impl PageBitmap {
    /// The color of a pixel. Panics outside of the page.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        assert!(x < self.width && y < self.height, "outside of the page");
        let at = (y as usize * self.width as usize + x as usize) * 4;
        [
            self.pixels[at],
            self.pixels[at + 1],
            self.pixels[at + 2],
            self.pixels[at + 3],
        ]
    }

    /// The page as a PNG file.
    pub fn to_png(&self) -> Result<Vec<u8>, String> {
        let info = self.info();
        let data = Data::new_copy(&self.pixels);
        let image = skia_safe::images::raster_from_data(&info, data, self.width as usize * 4)
            .ok_or("the page is too large for an image")?;
        let png = image
            .encode(None, EncodedImageFormat::PNG, None)
            .ok_or("the page could not be written as PNG")?;
        Ok(png.as_bytes().to_vec())
    }

    fn info(&self) -> ImageInfo {
        ImageInfo::new(
            (self.width as i32, self.height as i32),
            ColorType::RGBA8888,
            AlphaType::Premul,
            Some(ColorSpace::new_srgb()),
        )
    }
}

/// The document's part of a page.
#[derive(Clone)]
pub struct PageContent {
    pub picture: RecordedPicture,
    /// Where it is on the page, in device pixels: left, top, width, height.
    /// What is outside is cut off.
    pub area: [f32; 4],
    /// How large it is there. A document that is wider than its page is made
    /// smaller as a whole, like a picture, so that nothing in it moves.
    pub scale: f32,
}

/// Raster a page: `sheet`, and then `content`.
pub fn raster_page(sheet: &RecordedPicture, content: &PageContent) -> Result<PageBitmap, String> {
    let mut surface = rasterize_picture(sheet)?;
    draw_content(surface.canvas(), content);
    let mut page = PageBitmap {
        width: surface.width() as u32,
        height: surface.height() as u32,
        pixels: Vec::new(),
    };
    let stride = page.width as usize * 4;
    page.pixels = vec![0; stride * page.height as usize];
    let info = page.info();
    if !surface.read_pixels(&info, &mut page.pixels, stride, (0, 0)) {
        return Err("the page's pixels could not be read".into());
    }
    Ok(page)
}

/// Draw a page's content on the page, which is in device pixels.
fn draw_content(canvas: &skia_safe::Canvas, content: &PageContent) {
    let scale = content.scale * content.picture.viewport.device_scale_factor() as f32;
    let [left, top, width, height] = content.area;
    canvas.save();
    canvas.translate((left, top));
    canvas.clip_rect(Rect::from_wh(width, height), ClipOp::Intersect, false);
    canvas.scale((scale, scale));
    canvas.draw_picture(content.picture.canonical_picture(), None, None);
    canvas.restore();
}

/// A page for [`write_pdf`].
pub struct PdfPage<'a> {
    /// Its width and height in points, of which an inch has 72.
    pub size: (f32, f32),
    pub sheet: &'a RecordedPicture,
    pub content: &'a PageContent,
    /// The areas that are links: left, top, width and height in points.
    pub links: Vec<([f32; 4], PdfLinkTarget<'a>)>,
}

/// What a link in a PDF file goes to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PdfLinkTarget<'a> {
    /// An address in ASCII.
    Address(&'a str),
    /// A page, counted from 0, and how many points down on it.
    Page(usize, f32),
}

impl PdfLinkTarget<'_> {
    /// The address, or the name that the place has in the file.
    fn data(self) -> Result<Data, String> {
        let text = match self {
            Self::Address(address) => address.to_owned(),
            Self::Page(page, top) => format!("page-{}-{top}", page + 1),
        };
        let text = CString::new(text).map_err(|_| "a link's address has a zero in it")?;
        Ok(Data::new_cstr(&text))
    }
}

/// Write pages as a PDF file. Text stays text and shapes stay shapes. What
/// PDF has no words for, such as a blur, becomes an image with `resolution`
/// pixels for an inch.
pub fn write_pdf(pages: &[PdfPage<'_>], title: &str, resolution: f32) -> Result<Vec<u8>, String> {
    let metadata = pdf::Metadata {
        title: title.into(),
        producer: "Div".into(),
        raster_dpi: Some(resolution),
        ..Default::default()
    };
    // The places that links go to: a page, and the bits of how far down.
    let places: BTreeSet<(usize, u32)> = pages
        .iter()
        .flat_map(|page| &page.links)
        .filter_map(|(_, target)| match target {
            PdfLinkTarget::Page(page, top) => Some((*page, top.to_bits())),
            PdfLinkTarget::Address(_) => None,
        })
        .collect();
    let mut file = Vec::new();
    let mut document = pdf::new_document(&mut file, Some(&metadata));
    for (index, page) in pages.iter().enumerate() {
        let mut open = document.begin_page(page.size, None);
        let canvas = open.canvas();
        for ([left, top, width, height], target) in &page.links {
            let rect = Rect::from_xywh(*left, *top, *width, *height);
            let data = target.data()?;
            match target {
                PdfLinkTarget::Address(_) => annotate::rect_with_url(canvas, rect, &data),
                PdfLinkTarget::Page(..) => annotate::link_to_destination(canvas, rect, &data),
            }
        }
        for &(page, top) in places.range((index, 0)..=(index, u32::MAX)) {
            let top = f32::from_bits(top);
            let name = PdfLinkTarget::Page(page, top).data()?;
            annotate::named_destination(canvas, (0.0, top), &name);
        }
        let device = page.sheet.viewport;
        canvas.scale((
            page.size.0 / device.physical_width() as f32,
            page.size.1 / device.physical_height() as f32,
        ));
        canvas.save();
        let scale = device.device_scale_factor() as f32;
        canvas.scale((scale, scale));
        canvas.draw_picture(page.sheet.canonical_picture(), None, None);
        canvas.restore();
        draw_content(canvas, page.content);
        document = open.end_page();
    }
    document.close();
    if file.is_empty() {
        return Err("the PDF file could not be written".into());
    }
    Ok(file)
}
