//! A box or shape that refers to an element elsewhere (`mask`, `clip-path`,
//! a gradient, a pattern, a marker, `use`) is drawn anew when only that
//! element changes. Each page is painted, changed and painted again; the
//! second frame has to equal the first frame of a page built with the change.

#![cfg(feature = "testing")]

use div::{
    stylesheet, Bitmap, Document, Element, EngineOptions, Namespace, RasterConfiguration,
    ViewportMetrics,
};

stylesheet!(definitions {
    .blue rect { fill: #0000ff }
    .blue stop { stop-color: #0000ff }
});

const SIZE: f64 = 160.0;

fn element(
    document: &Document,
    parent: &Element,
    namespace: Namespace,
    name: &str,
    attributes: &[(&str, &str)],
) -> Element {
    let element = Element::create_ns(document, namespace, name).unwrap();
    for (name, value) in attributes {
        element.set_attribute(name, value).unwrap();
    }
    parent.append_child(&element).unwrap();
    element
}

struct Page {
    document: Document,
    /// The rects and the gradient stop that get changed.
    parts: Vec<Element>,
    /// An HTML element around the definitions.
    wrapper: Element,
    /// Refers to nothing and overlaps nothing.
    bystander: Element,
}

fn page(user: impl Fn(&Document, &Element)) -> Page {
    let document = Document::with_options(
        ViewportMetrics::from_logical_size(SIZE, SIZE, 1.0).unwrap(),
        EngineOptions {
            raster_configuration: RasterConfiguration::default(),
        },
    )
    .unwrap();
    document.set_recording_reuse(true).unwrap();
    let body = document.body();
    body.set_attribute("style", "margin:0").unwrap();
    document.adopt_stylesheet(&definitions::SHEET).unwrap();
    let wrapper = element(&document, &body, Namespace::Html, "div", &[]);
    let svg = |attributes| element(&document, &wrapper, Namespace::Svg, "svg", attributes);
    let shape = [("width", "20"), ("height", "40"), ("fill", "#ffffff")];
    let definitions = svg(&[
        ("width", "0"),
        ("height", "0"),
        ("style", "position:absolute"),
    ]);
    let mut parts = Vec::new();
    for (name, id) in [
        ("mask", "m"),
        ("clipPath", "c"),
        ("pattern", "p"),
        ("marker", "k"),
        ("g", "u"),
    ] {
        let units = match name {
            "mask" => vec![
                ("id", id),
                ("maskUnits", "userSpaceOnUse"),
                ("x", "0"),
                ("y", "0"),
                ("width", "200"),
                ("height", "200"),
            ],
            "pattern" => vec![
                ("id", id),
                ("patternUnits", "userSpaceOnUse"),
                ("width", "50"),
                ("height", "50"),
            ],
            "marker" => vec![
                ("id", id),
                ("markerUnits", "userSpaceOnUse"),
                ("markerWidth", "60"),
                ("markerHeight", "60"),
            ],
            _ => vec![("id", id)],
        };
        let holder = element(&document, &definitions, Namespace::Svg, name, &units);
        parts.push(element(&document, &holder, Namespace::Svg, "rect", &shape));
    }
    let gradient = element(
        &document,
        &definitions,
        Namespace::Svg,
        "linearGradient",
        &[("id", "g")],
    );
    parts.push(element(
        &document,
        &gradient,
        Namespace::Svg,
        "stop",
        &[("stop-color", "#ff0000")],
    ));
    user(&document, &body);
    let bystander = element(
        &document,
        &body,
        Namespace::Html,
        "div",
        &[("style", "position:absolute;left:120px;top:120px;width:20px;height:20px;background-color:#00ff00")],
    );
    Page {
        document,
        parts,
        bystander,
        wrapper,
    }
}

/// What changes: the size of every rect, or how it and the stop are painted.
fn change(page: &Page, kind: &str) {
    for part in &page.parts {
        match kind {
            "size" => part.set_attribute("width", "40"),
            "attribute" => part
                .set_attribute("fill", "#0000ff")
                .and_then(|()| part.set_attribute("stop-color", "#0000ff")),
            "style" => part.set_attribute("style", "fill:#0000ff;stop-color:#0000ff"),
            "setter" => part
                .set_style("fill", "#0000ff")
                .and_then(|()| part.set_style("stop-color", "#0000ff")),
            _ => page.wrapper.set_attribute("class", "blue"),
        }
        .unwrap();
    }
}

fn frame(page: &Page) -> Bitmap {
    page.document.render_to_bitmap().unwrap()
}

#[test]
fn a_change_of_a_referenced_element_is_drawn() {
    let html = |style: &'static str| {
        move |document: &Document, body: &Element| {
            let style = format!("width:80px;height:60px;background-color:#d02020;{style}");
            element(document, body, Namespace::Html, "div", &[("style", &style)]);
        }
    };
    let svg = |name: &'static str, attributes: &'static [(&'static str, &'static str)]| {
        move |document: &Document, body: &Element| {
            let outer = element(
                document,
                body,
                Namespace::Svg,
                "svg",
                &[("width", "100"), ("height", "80")],
            );
            element(document, &outer, Namespace::Svg, name, attributes);
        }
    };
    const RECT: [(&str, &str); 2] = [("width", "80"), ("height", "60")];
    type User = Box<dyn Fn(&Document, &Element)>;
    let users: [(&str, User); 8] = [
        ("box mask", Box::new(html("mask:url(#m)"))),
        ("box clip", Box::new(html("clip-path:url(#c)"))),
        (
            "shape mask",
            Box::new(svg("rect", &[RECT[0], RECT[1], ("mask", "url(#m)")])),
        ),
        (
            "shape clip",
            Box::new(svg("rect", &[RECT[0], RECT[1], ("clip-path", "url(#c)")])),
        ),
        (
            "gradient",
            Box::new(svg("rect", &[RECT[0], RECT[1], ("fill", "url(#g)")])),
        ),
        (
            "pattern",
            Box::new(svg("rect", &[RECT[0], RECT[1], ("fill", "url(#p)")])),
        ),
        (
            "marker",
            Box::new(svg(
                "path",
                &[("d", "M10 10 L60 10"), ("marker-start", "url(#k)")],
            )),
        ),
        ("use", Box::new(svg("use", &[("href", "#u")]))),
    ];
    let mut stale = Vec::new();
    let mut visible = 0;
    for (name, user) in &users {
        for kind in ["size", "attribute", "style", "setter", "class"] {
            let fresh = page(user);
            change(&fresh, kind);
            let expected = frame(&fresh);
            let kept = page(user);
            let before = frame(&kept);
            // A frame in which something else changed, so that the next one has a frame to reuse.
            kept.bystander.set_attribute("title", "seen").unwrap();
            frame(&kept);
            change(&kept, kind);
            visible += usize::from(before != expected);
            if frame(&kept) != expected {
                stale.push(format!("{name}, {kind}"));
            }
        }
    }
    assert!(visible >= 24, "only {visible} of 40 changes show at all");
    assert!(stale.is_empty(), "drawn from an old recording: {stale:?}");
}
