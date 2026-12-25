//! A C document's `html` and `body` (RFC 0022, "The C API"): the handles the
//! document functions return, the refusals that keep one of each in place,
//! and scroll calls on `html` acting on the viewport.
use super::*;

fn config(width: f64, height: f64) -> DivUiDocumentConfig {
    DivUiDocumentConfig {
        struct_size: size_of::<DivUiDocumentConfig>() as u32,
        abi_version: DIVUI_ABI_VERSION,
        viewport: DivUiViewportMetrics {
            logical_width: width,
            logical_height: height,
            physical_width: width as u32,
            physical_height: height as u32,
            device_scale_factor: 1.0,
            authority: 1,
            reserved: 0,
        },
    }
}

fn text(value: &str) -> DivUiUtf8 {
    DivUiUtf8 {
        data: value.as_ptr(),
        length: value.len(),
    }
}

struct Page {
    document: *mut DivUiDocument,
    html: *mut DivUiElement,
    body: *mut DivUiElement,
}

impl Page {
    fn new() -> Self {
        let mut document = ptr::null_mut();
        let mut html = ptr::null_mut();
        let mut body = ptr::null_mut();
        assert_eq!(
            divui_document_create(&config(200.0, 100.0), &mut document),
            DivUiStatus::Ok
        );
        assert_eq!(divui_document_element(document, &mut html), DivUiStatus::Ok);
        assert_eq!(divui_document_root(document, &mut body), DivUiStatus::Ok);
        Self {
            document,
            html,
            body,
        }
    }

    fn div(&self, parent: *mut DivUiElement) -> *mut DivUiElement {
        let mut element = ptr::null_mut();
        assert_eq!(
            divui_element_create(self.document, 0, &mut element),
            DivUiStatus::Ok
        );
        assert_eq!(divui_element_append_child(parent, element), DivUiStatus::Ok);
        element
    }

    fn parent(&self, element: *mut DivUiElement) -> *mut DivUiElement {
        let mut parent = ptr::null_mut();
        assert_eq!(
            divui_element_parent_v1(element, &mut parent),
            DivUiStatus::Ok
        );
        parent
    }

    fn same(&self, first: *mut DivUiElement, second: *mut DivUiElement) -> bool {
        let mut same = 0;
        assert_eq!(
            divui_element_is_same_node_v1(first, second, &mut same),
            DivUiStatus::Ok
        );
        same == 1
    }

    fn destroy(self, elements: &[*mut DivUiElement]) {
        for &element in elements {
            assert_eq!(divui_element_destroy(element), DivUiStatus::Ok);
        }
        assert_eq!(divui_element_destroy(self.body), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(self.html), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(self.document), DivUiStatus::Ok);
    }
}

#[test]
fn a_c_document_has_html_holding_body() {
    let page = Page::new();
    let body_parent = page.parent(page.body);
    assert!(page.same(body_parent, page.html));
    assert!(
        page.parent(page.html).is_null(),
        "html has no parent element"
    );
    let mut again = ptr::null_mut();
    assert_eq!(
        divui_document_root(page.document, &mut again),
        DivUiStatus::Ok
    );
    assert!(page.same(again, page.body));
    let child = page.div(page.body);
    let child_parent = page.parent(child);
    assert!(page.same(child_parent, page.body));
    page.destroy(&[body_parent, again, child, child_parent]);
}

#[test]
fn a_c_document_cannot_make_another_html_or_body() {
    let page = Page::new();
    for tag in [37, 38] {
        let mut element = ptr::null_mut();
        assert_eq!(
            divui_element_create(page.document, tag, &mut element),
            DivUiStatus::InvalidArgument
        );
        assert!(element.is_null());
    }
    for source in [page.html, page.body] {
        let mut clone = ptr::null_mut();
        assert_eq!(
            divui_element_clone_subtree_v1(source, &mut clone),
            DivUiStatus::InvalidState
        );
        assert!(clone.is_null());
    }
    let child = page.div(page.body);
    let mut clone = ptr::null_mut();
    assert_eq!(
        divui_element_clone_subtree_v1(child, &mut clone),
        DivUiStatus::Ok
    );
    page.destroy(&[child, clone]);
}

#[test]
fn c_calls_that_would_remove_html_or_body_are_refused() {
    let page = Page::new();
    let side = page.div(page.html);
    assert_eq!(
        divui_element_set_text(page.html, text("text")),
        DivUiStatus::InvalidState
    );
    assert_eq!(
        divui_element_remove_all_children(page.html),
        DivUiStatus::InvalidState
    );
    let side_parent = page.parent(side);
    assert!(page.same(side_parent, page.html), "nothing was removed");
    assert_eq!(divui_element_detach(page.body), DivUiStatus::InvalidState);
    assert_eq!(divui_element_remove(page.html), DivUiStatus::InvalidState);
    let content = page.div(page.body);
    assert_eq!(
        divui_element_remove_all_children(page.body),
        DivUiStatus::Ok
    );
    assert_eq!(
        divui_element_set_text(page.body, text("text")),
        DivUiStatus::Ok
    );
    let body_parent = page.parent(page.body);
    assert!(page.same(body_parent, page.html));
    page.destroy(&[side, side_parent, content, body_parent]);
}

#[test]
fn c_scroll_calls_on_html_scroll_the_viewport() {
    let page = Page::new();
    let content = page.div(page.body);
    for (element, property, literal) in [
        (page.html, StyleProperty::Overflow, "auto"),
        (content, StyleProperty::Width, "500px"),
        (content, StyleProperty::Height, "400px"),
    ] {
        let mut value = std::mem::MaybeUninit::<DivUiStyleValue>::uninit();
        assert_eq!(
            divui_style_value_parse(property as i32, text(literal), value.as_mut_ptr()),
            DivUiStatus::Ok
        );
        // SAFETY: the successful parser initialized the value.
        let value = unsafe { value.assume_init() };
        assert_eq!(
            divui_element_set_property(element, property as i32, &value),
            DivUiStatus::Ok
        );
    }
    assert_eq!(
        divui_element_scroll_to(page.html, 40.0, 30.0),
        DivUiStatus::Ok
    );
    let (mut x, mut y) = (-1.0, -1.0);
    assert_eq!(
        divui_element_get_scroll_offset(page.html, &mut x, &mut y),
        DivUiStatus::Ok
    );
    assert_eq!((x, y), (40.0, 30.0));
    page.destroy(&[content]);
}
