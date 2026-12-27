use div::prelude::*;
use std::{cell::RefCell, rc::Rc};

stylesheet!(
    broken_font,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/broken_only.css"
);
stylesheet!(fallback_font {
    @font-face {
        font-family: F;
        src: url("../div-text/fonts/DejaVuSansMono.ttf");
    }
});

#[test]
fn unavailable_assets_leave_a_working_document() {
    // HTML §4.8.4.3.5: a broken image dispatches error, with no natural size.
    // CSS Fonts §4.3 and §5.2: a face with no usable source does not prevent
    // matching the next family. `broken_only` is also a pinned Chrome fixture.
    let doc = Document::new(300, 100).unwrap();
    doc.set_panic_policy(PanicPolicy::Report);
    let errors = Rc::new(RefCell::new(Vec::new()));
    let reports = Rc::clone(&errors);
    doc.on_error(move |error| reports.borrow_mut().push(error.clone()));
    doc.set_resource_provider(|name| match name {
        "panic.png" => panic!("provider failed"),
        "corrupt.png" => Some(b"not image data".to_vec()),
        _ => None,
    })
    .unwrap();
    let events = Rc::new(RefCell::new(Vec::new()));
    let mut images = Vec::new();
    for source in ["panic.png", "corrupt.png"] {
        let image = Element::create(&doc, "img").unwrap();
        for name in ["error", "load"] {
            let events = Rc::clone(&events);
            image
                .on(name, move |_| events.borrow_mut().push((source, name)))
                .unwrap();
        }
        image.set_attribute("src", source).unwrap();
        doc.body().append_child(&image).unwrap();
        images.push(image);
    }
    doc.adopt_stylesheet(&broken_font::SHEET).unwrap();
    doc.adopt_stylesheet(&fallback_font::SHEET).unwrap();
    let measure = |families| {
        let span = Element::create(&doc, "div").unwrap();
        span.set_attribute(
            "style",
            &format!("width: max-content; font-family: {families}; font-size: 20px"),
        )
        .unwrap();
        span.set_text("iiii").unwrap();
        doc.body().append_child(&span).unwrap();
        span.width().unwrap()
    };
    let fallback = measure("F");
    assert!(fallback > 0.0);
    assert_eq!(measure("T, F"), fallback);
    doc.update_all().unwrap();
    doc.dispatch_pending_events().unwrap();
    assert_eq!(
        *events.borrow(),
        [("panic.png", "error"), ("corrupt.png", "error")]
    );
    for image in images {
        assert!(image.complete().unwrap());
        assert_eq!(image.natural_width().unwrap(), 0);
    }
    let errors = errors.borrow();
    assert_eq!(errors.len(), 2);
    assert!(errors
        .iter()
        .any(|error| error.message == "provider failed"));
    assert!(errors.iter().any(|error| error
        .message
        .contains("no source of the `@font-face` rule for \"T\"")));
}

#[test]
fn deeply_nested_fragments_mount_in_order() {
    let mut view = "centre".into_view();
    for _ in 0..20_000 {
        view = ViewNode::Fragment(vec![ViewNode::Empty, view]);
    }
    let doc = Document::new(200, 100).unwrap();
    mount_view(
        &doc.body(),
        ViewNode::Fragment(vec!["before ".into_view(), view, " after".into_view()]),
    );
    // DOM Standard §4.4: descendant text is concatenated in tree order.
    assert_eq!(doc.body().text_content().unwrap(), "before centre after");
}

#[test]
fn removing_a_deep_dom_subtree_invalidates_its_descendants() {
    let doc = Document::new(200, 100).unwrap();
    let root = Element::create(&doc, "div").unwrap();
    // Build a detached tree so the test is about DOM traversal, not layout.
    let mut last = root.clone();
    for _ in 0..4_096 {
        let next = Element::create(&doc, "div").unwrap();
        last.append_child(&next).unwrap();
        last = next;
    }
    last.set_text("end").unwrap();
    // DOM Standard §4.4/§4.2.3, and Div's `Element::remove` invalidation contract.
    assert_eq!(root.text_content().unwrap(), "end");
    root.remove().unwrap();
    assert!(last.text_content().is_err());
}
