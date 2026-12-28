//! Printing a document into pages: `window.print()` as far as the pages, as
//! pictures and as a PDF file. What to do with them is the app's part: save
//! them, show a preview or send them to a printer.

pub use div_engine::{
    LinkTarget, PageBitmap, PageMargins, PrintOptions, PrintedDocument, PrintedLink, PrintedPage,
    PrintedText,
};

use crate::{Document, Error};

impl Document {
    /// Lay the document out in pages and record each one. Nothing is sent to
    /// a printer, no dialog opens, and the document on the screen stays as it
    /// is.
    ///
    /// The pages are what CSS makes them, as in a browser: `@media print` and
    /// `@page` rules apply, with their size, margins and margin boxes, and
    /// `break-before`, `break-inside`, `orphans` and the other break
    /// properties say where a page ends.
    ///
    /// ```
    /// use div::prelude::*;
    /// use div::PrintOptions;
    ///
    /// stylesheet!(paper {
    ///     @page { size: a5; margin: 1in; @bottom-center { content: counter(page) } }
    ///     div { break-after: page }
    /// });
    ///
    /// let document = Document::with_viewport_metrics(
    ///     ViewportMetrics::from_logical_size(800.0, 600.0, 1.0)?,
    /// )?;
    /// document.adopt_stylesheet(&paper::SHEET)?;
    /// for text in ["One", "Two"] {
    ///     let part = Element::create(&document, "div")?;
    ///     part.set_text(text)?;
    ///     document.body().append_child(&part)?;
    /// }
    /// let printed = document.print(&PrintOptions::default())?;
    /// assert_eq!(printed.pages.len(), 2);
    /// assert_eq!(printed.pages[1].text(), "Two");
    /// assert_eq!(printed.pages[1].margin_text(), "2");
    /// let pdf: Vec<u8> = printed.to_pdf("Two pages")?;
    /// # assert!(pdf.starts_with(b"%PDF-"));
    /// let png: Vec<u8> = printed.pages[1].to_png()?;
    /// # assert!(png.starts_with(b"\x89PNG"));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn print(&self, options: &PrintOptions) -> Result<PrintedDocument, Error> {
        self.with_engine_mut(|engine| engine.print(options))
    }
}
