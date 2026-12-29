//! Scroll bars through the C interface: the press, the frames that a host
//! draws while an arrow is held, and the drag of the thumb.
//!
//! The numbers are those of `tests/fidelity/fixtures/scroll-bar-v1`: the box
//! of its page `box`, where an arrow scrolls by 40 pixels and a thumb dragged
//! by 20 pixels scrolls by 98.
use super::*;
use std::cell::RefCell;

fn text(value: &str) -> DivUiUtf8 {
    DivUiUtf8 {
        data: value.as_ptr(),
        length: value.len(),
    }
}

struct Heard {
    events: RefCell<Vec<u32>>,
}

unsafe extern "C" fn hear(event: *mut DivUiEvent, user_data: *mut c_void) {
    // SAFETY: the test keeps both pointers through synchronous dispatch.
    let (event, heard) = unsafe { (&*event, &*user_data.cast::<Heard>()) };
    heard.events.borrow_mut().push(event.event_type);
}

fn element_with(
    document: *mut DivUiDocument,
    parent: *mut DivUiElement,
    style: &str,
) -> *mut DivUiElement {
    let mut node = ptr::null_mut();
    assert_eq!(
        divui_element_create(document, 0, &mut node),
        DivUiStatus::Ok
    );
    assert_eq!(divui_element_append_child(parent, node), DivUiStatus::Ok);
    assert_eq!(
        divui_element_set_attribute(node, text("style"), text(style)),
        DivUiStatus::Ok
    );
    node
}

fn top(node: *mut DivUiElement) -> f64 {
    let (mut x, mut y) = (-1.0, -1.0);
    assert_eq!(
        divui_element_get_scroll_offset(node, &mut x, &mut y),
        DivUiStatus::Ok
    );
    y
}

fn pointer(document: *mut DivUiDocument, event_type: u32, x: f32, y: f32) {
    let mut event = synthesized_event(event_type, text(""));
    (event.x, event.y, event.pointer_id) = (x, y, 1);
    assert_eq!(
        divui_document_dispatch_pointer_event(document, &mut event),
        DivUiStatus::Ok
    );
}

/// Frames for `ms`, as a host with a 60 Hz display draws them.
fn frames(document: *mut DivUiDocument, time: &mut f64, ms: f64) {
    let end = *time + ms;
    while *time < end {
        *time += 1000.0 / 60.0;
        assert_eq!(
            divui_document_set_animation_time(document, *time),
            DivUiStatus::Ok
        );
    }
}

fn wants_frames(document: *mut DivUiDocument) -> bool {
    let mut animating = 0;
    assert_eq!(
        divui_document_is_animating(document, &mut animating),
        DivUiStatus::Ok
    );
    animating != 0
}

#[test]
fn c_pointer_events_work_scroll_bars() {
    let config = DivUiDocumentConfig {
        struct_size: size_of::<DivUiDocumentConfig>() as u32,
        abi_version: DIVUI_ABI_VERSION,
        viewport: DivUiViewportMetrics {
            logical_width: 640.0,
            logical_height: 480.0,
            physical_width: 640,
            physical_height: 480,
            device_scale_factor: 1.0,
            authority: 1,
            reserved: 0,
        },
    };
    let (mut document, mut root) = (ptr::null_mut(), ptr::null_mut());
    assert_eq!(
        divui_document_create(&config, &mut document),
        DivUiStatus::Ok
    );
    assert_eq!(divui_document_root(document, &mut root), DivUiStatus::Ok);
    let scroller = element_with(
        document,
        root,
        "position:absolute;left:20px;top:20px;width:215px;height:215px;overflow:scroll",
    );
    let content = element_with(document, scroller, "width:800px;height:800px");
    assert_eq!(divui_document_update(document), DivUiStatus::Ok);
    let heard = Heard {
        events: RefCell::default(),
    };
    let mut listeners = Vec::new();
    // Down, up, move and click.
    for event_type in 1..=4 {
        let mut listener = ptr::null_mut();
        assert_eq!(
            divui_element_add_event_listener(
                scroller,
                event_type,
                0,
                Some(hear),
                (&heard as *const Heard).cast_mut().cast(),
                &mut listener
            ),
            DivUiStatus::Ok
        );
        listeners.push(listener);
    }
    let mut time = 0.0;
    frames(document, &mut time, 1.0);

    let arrow = (227.0, 212.0);
    pointer(document, 1, arrow.0, arrow.1);
    pointer(document, 2, arrow.0, arrow.1);
    frames(document, &mut time, 1000.0);
    assert_eq!(top(scroller), 40.0);
    assert!(!wants_frames(document));
    assert_eq!(heard.events.take(), [1, 2]);

    pointer(document, 1, arrow.0, arrow.1);
    frames(document, &mut time, 500.0);
    assert!(wants_frames(document));
    let held = top(scroller);
    assert!(held > 80.0, "{held}");
    pointer(document, 2, arrow.0, arrow.1);
    frames(document, &mut time, 500.0);
    assert_eq!(top(scroller), held);
    assert!(!wants_frames(document));
    heard.events.take();

    assert_eq!(divui_element_scroll_to(scroller, 0.0, 0.0), DivUiStatus::Ok);
    pointer(document, 1, 227.0, 60.0);
    pointer(document, 3, 227.0, 80.0);
    assert_eq!(top(scroller), 98.0);
    pointer(document, 2, 227.0, 80.0);
    assert_eq!(heard.events.take(), [1, 2]);

    for listener in listeners {
        assert_eq!(divui_listener_destroy(listener), DivUiStatus::Ok);
    }
    for node in [content, scroller, root] {
        assert_eq!(divui_element_destroy(node), DivUiStatus::Ok);
    }
    assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
}
