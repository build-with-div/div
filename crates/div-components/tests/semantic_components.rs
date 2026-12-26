//! Headless public API coverage of native semantics and preferred sizing.

use div::prelude::*;
use div_components::*;

#[path = "../../../examples/rust/components-gallery/src/aspect_ratio.rs"]
mod aspect_ratio_gallery;
#[path = "../../../examples/rust/components-gallery/src/breadcrumb.rs"]
mod breadcrumb_gallery;
#[path = "../../../examples/rust/components-gallery/src/form.rs"]
mod form_gallery;
#[path = "../../../examples/rust/components-gallery/src/kbd.rs"]
mod kbd_gallery;
#[path = "../../../examples/rust/components-gallery/src/pagination.rs"]
mod pagination_gallery;
#[path = "../../../examples/rust/components-gallery/src/spinner.rs"]
mod spinner_gallery;

fn page(build: impl FnOnce() -> ViewNode) -> Document {
    let doc = Document::new(320, 240).unwrap();
    doc.set_style_preset(PRESET).unwrap();
    with_document(&doc, || mount_view(&doc.body(), build()));
    doc.update_all().unwrap();
    doc
}

fn child(parent: &Element, index: usize) -> Element {
    let mut current = parent.first_child().unwrap().unwrap();
    for _ in 0..index {
        current = current.next_sibling().unwrap().unwrap();
    }
    current
}

fn attr(element: &Element, name: &str) -> Option<String> {
    element.get_attribute(name).unwrap()
}

#[test]
fn breadcrumb_indicates_only_the_current_page() {
    // WAI-ARIA APG Breadcrumb Pattern, WAI-ARIA aria-current (page).
    let doc = page(breadcrumb_gallery::section);
    let nav = child(&doc.body(), 0);
    let list = child(&nav, 0);
    assert_eq!(attr(&nav, "aria-label").as_deref(), Some("breadcrumb"));
    assert_eq!(
        attr(&child(&child(&list, 0), 0), "href").as_deref(),
        Some("#home")
    );
    assert_eq!(
        attr(&child(&list, 1), "aria-hidden").as_deref(),
        Some("true")
    );
    assert_eq!(
        attr(&child(&child(&list, 2), 0), "aria-current").as_deref(),
        Some("page")
    );
}

#[test]
fn pagination_labels_the_current_link_and_next_link() {
    // WAI-ARIA aria-current (page), and HTML's link type 'next'.
    let doc = page(pagination_gallery::section);
    let nav = child(&doc.body(), 0);
    let list = child(&nav, 0);
    assert_eq!(attr(&nav, "aria-label").as_deref(), Some("pagination"));
    assert_eq!(
        attr(&child(&child(&list, 0), 0), "aria-current").as_deref(),
        Some("page")
    );
    assert_eq!(attr(&child(&child(&list, 1), 0), "aria-current"), None);
    let next = child(&child(&list, 3), 0);
    assert_eq!(attr(&next, "rel").as_deref(), Some("next"));
    assert_eq!(attr(&next, "href").as_deref(), Some("#two"));
    assert_eq!(
        attr(&next, "aria-label").as_deref(),
        Some("Go to next page")
    );
}

#[test]
fn keycaps_stay_in_order_and_do_not_add_tab_stops() {
    // HTML 'The kbd element': nested kbd represents individual keys.
    let doc = page(kbd_gallery::section);
    let group = child(&doc.body(), 0);
    for (index, expected) in ["Ctrl", "K"].iter().enumerate() {
        let key = child(&group, index);
        assert_eq!(key.text_content().unwrap(), *expected);
        assert_eq!(attr(&key, "tabindex"), None);
        assert!(key.focus().is_err());
        assert!(doc.focused_element().unwrap().is_none());
    }
}

/// shadcn's `kbd.tsx`: `font-sans`, over preflight's monospace `kbd`. Without
/// the preset's `--font-sans` a keycap takes the text's own face.
#[test]
fn keycaps_use_the_sans_serif_face() {
    use div_components::*;
    let build = || view! { <div style:font-family="Inter"><Kbd>"K"</Kbd></div> };
    let family = |document: &Document| {
        let key = child(&child(&document.body(), 0), 0);
        format!("{:?}", key.computed_style().unwrap().font_family)
    };
    let with_preset = family(&page(build));
    assert!(with_preset.contains("Geist"), "{with_preset}");
    assert!(!with_preset.contains("Mono"), "{with_preset}");
    let bare = Document::new(320, 240).unwrap();
    with_document(&bare, || mount_view(&bare.body(), build()));
    bare.update_all().unwrap();
    let without = family(&bare);
    assert!(without.contains("Inter"), "{without}");
}

/// shadcn's `pagination.tsx` and `breadcrumb.tsx`: the 16px dots icon in the
/// middle of a 36px box.
#[test]
fn an_ellipsis_is_the_centred_dots_icon() {
    use div_components::*;
    let doc = page(|| view! { <div><PaginationEllipsis /><BreadcrumbEllipsis /></div> });
    for index in 0..2 {
        let ellipsis = child(&child(&doc.body(), 0), index);
        let icon = child(&ellipsis, 0);
        assert_eq!(
            attr(&icon, "class").as_deref(),
            Some("lucide lucide-more-horizontal")
        );
        let outer = ellipsis.bounding_rect().unwrap().unwrap();
        let inner = icon.bounding_rect().unwrap().unwrap();
        assert_eq!((outer.width, outer.height), (36.0, 36.0));
        assert_eq!((inner.width, inner.height), (16.0, 16.0));
        assert_eq!((inner.x - outer.x, inner.y - outer.y), (10.0, 10.0));
        assert_eq!(ellipsis.text_content().unwrap(), "");
    }
}

#[test]
fn spinner_exposes_a_non_focusable_status() {
    // WAI-ARIA status role: advisory live region, not focusable.
    let doc = page(spinner_gallery::section);
    let status = child(&child(&child(&doc.body(), 0), 0), 0);
    assert_eq!(attr(&status, "role").as_deref(), Some("status"));
    assert_eq!(attr(&status, "aria-label").as_deref(), Some("Loading"));
    assert_eq!(attr(&status, "aria-hidden"), None);
    assert_eq!(attr(&status, "tabindex"), None);
    let tree = doc.accessibility_update().unwrap();
    let status = tree
        .nodes
        .iter()
        .map(|(_, node)| node)
        .find(|node| node.role() == div::AccessibilityRole::Status)
        .unwrap();
    assert_eq!(status.label(), Some("Loading"));
    assert_eq!(status.live(), Some(div::AccessibilityLive::Polite));
}

#[test]
fn aspect_ratio_keeps_the_preferred_height() {
    // CSS Box Sizing Level 4 §4.2: transfer from definite width to automatic height.
    let doc = page(aspect_ratio_gallery::section);
    let ratio = child(&child(&doc.body(), 0), 0);
    let rect = ratio.bounding_rect().unwrap().unwrap();
    assert_eq!((rect.width, rect.height), (240.0, 135.0));
}

#[test]
fn spinner_animates_only_without_a_reduced_motion_preference() {
    // Media Queries Level 5: prefers-reduced-motion distinguishes `reduce` from `no-preference`.
    let doc = page(spinner_gallery::section);
    let svg = child(&child(&child(&doc.body(), 0), 0), 0);
    doc.begin_frame(0.0).unwrap();
    let initial = svg.computed_style().unwrap().transform;
    doc.begin_frame(125.0).unwrap();
    assert_ne!(svg.computed_style().unwrap().transform, initial);
    doc.set_prefers_reduced_motion(true).unwrap();
    doc.begin_frame(250.0).unwrap();
    let reduced = svg.computed_style().unwrap().transform;
    doc.begin_frame(375.0).unwrap();
    assert_eq!(svg.computed_style().unwrap().transform, reduced);
}

#[test]
fn form_gallery_section_mounts() {
    // The gallery's form section is not in its main.rs yet; this builds it.
    let doc = page(form_gallery::section);
    assert!(doc.body().first_child().unwrap().is_some());
}
