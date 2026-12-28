//! Print the page to a PDF file, with a header and page numbers.

use div::prelude::*;
use div::PrintOptions;

/// How the page looks on paper. On the screen none of this counts.
pub fn paper() -> StyleSheet {
    stylesheet! {
        @page {
            size: a4;
            margin: 2cm;
            @top-left { content: "Invoice 2026-118" }
            @bottom-right { content: "Page " counter(page) " of " counter(pages) }
        }
        @media print {
            button { display: none }
        }
        .item { break-inside: avoid }
    }
}

/// The document as a PDF file.
pub fn invoice(document: &Document) -> Result<Vec<u8>, div::Error> {
    document
        .print(&PrintOptions::default())?
        .to_pdf("Invoice 2026-118")
        .map_err(Into::into)
}

#[test]
fn the_invoice_has_two_pages() -> Result<(), Box<dyn std::error::Error>> {
    let viewport = ViewportMetrics::from_logical_size(640.0, 480.0, 1.0)?;
    let document = Document::with_viewport_metrics(viewport)?;
    document.adopt_stylesheet(&paper())?;
    for (tag, text) in [("button", "Print"), ("div", "Hammer"), ("div", "Nails")] {
        let part = Element::create(&document, tag)?;
        part.set_text_content(text)?;
        part.set_attribute("class", "item")?;
        part.set_attribute("style", "height: 600px")?;
        document.body().append_child(&part)?;
    }

    let printed = document.print(&PrintOptions::default())?;
    let texts: Vec<_> = printed.pages.iter().map(|page| page.text()).collect();
    assert_eq!(texts, ["Hammer", "Nails"]);
    assert_eq!(printed.pages[1].margin_text(), "Invoice 2026-118\nPage 2 of 2");
    assert!(invoice(&document)?.starts_with(b"%PDF-"));
    Ok(())
}
