//! Recording and rastering of printed pages.
//!
//! A page is two recordings: the sheet with its background, border and margin
//! boxes, and the document's content for the page area, which lies on it.

use std::cell::Cell;

use div_dom::Document;
use div_geometry::ViewportMetrics;
use div_layout::Fragment;
use skia_safe::{AlphaType, ClipOp, ColorSpace, ColorType, EncodedImageFormat, ImageInfo, Rect};

use crate::{rasterize_picture, record_fragment, RecordedPicture};

thread_local! {
    static PAGE_AREA: Cell<bool> = const { Cell::new(false) };
}

/// Whether the recording under way leaves out the white base of a document,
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
    /// The color of a pixel.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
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
        let data = skia_safe::Data::new_copy(&self.pixels);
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

/// Raster a page: `sheet`, then `content` with its top left corner at
/// `offset`, in device pixels, cut off at its viewport's edges.
pub fn raster_page(
    sheet: &RecordedPicture,
    content: Option<(&RecordedPicture, (f32, f32))>,
) -> Result<PageBitmap, String> {
    let mut surface = rasterize_picture(sheet)?;
    if let Some((content, (x, y))) = content {
        let canvas = surface.canvas();
        let scale = content.viewport.device_scale_factor() as f32;
        canvas.save();
        canvas.translate((x, y));
        canvas.clip_rect(
            Rect::from_wh(
                content.viewport.physical_width() as f32,
                content.viewport.physical_height() as f32,
            ),
            ClipOp::Intersect,
            false,
        );
        canvas.scale((scale, scale));
        canvas.draw_picture(content.canonical_picture(), None, None);
        canvas.restore();
    }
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
