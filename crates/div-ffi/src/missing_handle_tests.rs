//! Pointer input, focus and animation events at elements that have no live C
//! handle: the host never asked for one, or destroyed it and kept the node.

use super::*;

const DIV: i32 = 0;
const INPUT: i32 = 23;
const BUTTON: i32 = 24;

const DOWN: u32 = 1;
const UP: u32 = 2;
const MOVE: u32 = 3;
const CLICK: u32 = 4;
const POINTER_ENTER: u32 = 14;
const POINTER_LEAVE: u32 = 15;

fn text(value: &str) -> DivUiUtf8 {
    DivUiUtf8 {
        data: value.as_ptr(),
        length: value.len(),
    }
}

/// A document of 200 by 100 and its body, which is as high as its content.
fn fixture() -> (*mut DivUiDocument, *mut DivUiElement) {
    let config = DivUiDocumentConfig {
        struct_size: size_of::<DivUiDocumentConfig>() as u32,
        abi_version: DIVUI_ABI_VERSION,
        viewport: DivUiViewportMetrics {
            logical_width: 200.0,
            logical_height: 100.0,
            physical_width: 200,
            physical_height: 100,
            device_scale_factor: 1.0,
            authority: 1,
            reserved: 0,
        },
    };
    let mut document = ptr::null_mut();
    assert_eq!(
        divui_document_create(&config, &mut document),
        DivUiStatus::Ok
    );
    let mut body = ptr::null_mut();
    assert_eq!(divui_document_root(document, &mut body), DivUiStatus::Ok);
    style(body, "margin: 0");
    (document, body)
}

fn style(element: *mut DivUiElement, value: &str) {
    assert_eq!(
        divui_element_set_attribute(element, text("style"), text(value)),
        DivUiStatus::Ok
    );
}

/// A box of 100 by 40 at the left, below the ones before it.
fn add(document: *mut DivUiDocument, parent: *mut DivUiElement, tag: i32) -> *mut DivUiElement {
    let mut element = ptr::null_mut();
    assert_eq!(
        divui_element_create(document, tag, &mut element),
        DivUiStatus::Ok
    );
    style(
        element,
        "display: block; width: 100px; height: 40px; margin: 0; padding: 0; border: none",
    );
    assert_eq!(divui_element_append_child(parent, element), DivUiStatus::Ok);
    element
}

fn pointer(document: *mut DivUiDocument, kind: u32, x: f32, y: f32) -> (DivUiStatus, usize) {
    let mut event = synthesized_event(kind, text(""));
    event.pointer_id = 1;
    (event.x, event.y) = (x, y);
    // What the call must replace when nothing or an unnamed element is hit.
    event.target = ptr::NonNull::dangling().as_ptr();
    let status = divui_document_dispatch_pointer_event(document, &mut event);
    (status, event.target as usize)
}

fn hit(document: *mut DivUiDocument, x: f32, y: f32) -> (DivUiStatus, usize) {
    let mut element = ptr::NonNull::dangling().as_ptr();
    let status = divui_document_hit_test(document, x, y, &mut element);
    (status, element as usize)
}

type Seen = RefCell<Vec<(u32, usize)>>;

unsafe extern "C" fn record(event: *mut DivUiEvent, data: *mut c_void) {
    // SAFETY: the event and the log outlive the synchronous dispatch.
    let (event, seen) = unsafe { (&*event, &*data.cast::<Seen>()) };
    assert!(!event.current_target.is_null());
    seen.borrow_mut()
        .push((event.event_type, event.target as usize));
}

/// Removes, and so destroys, the element whose handle `data` points to.
unsafe extern "C" fn remove(_: *mut DivUiEvent, data: *mut c_void) {
    // SAFETY: the test keeps the cell alive through the synchronous dispatch.
    let element = unsafe { &*data.cast::<Cell<*mut DivUiElement>>() };
    let element = element.replace(ptr::null_mut());
    if !element.is_null() {
        divui_element_remove(element);
    }
}

fn listen<T>(
    element: *mut DivUiElement,
    kind: u32,
    callback: unsafe extern "C" fn(*mut DivUiEvent, *mut c_void),
    data: &T,
) {
    let mut listener = ptr::null_mut();
    assert_eq!(
        divui_element_add_event_listener(
            element,
            kind as i32,
            0,
            Some(callback),
            ptr::from_ref(data).cast_mut().cast(),
            &mut listener,
        ),
        DivUiStatus::Ok
    );
}

const OK_NULL: (DivUiStatus, usize) = (DivUiStatus::Ok, 0);

#[test]
fn the_canvas_below_the_content_is_no_error() {
    let (document, body) = fixture();
    let content = add(document, body, DIV);
    assert_eq!(hit(document, 50.0, 20.0).1, content as usize);
    // The html element is hit there, and nobody asked for its handle.
    assert_eq!(pointer(document, MOVE, 150.0, 90.0), OK_NULL);
    assert_eq!(hit(document, 150.0, 90.0), OK_NULL);
    let mut html = ptr::null_mut();
    assert_eq!(divui_document_element(document, &mut html), DivUiStatus::Ok);
    let named = (DivUiStatus::Ok, html as usize);
    assert_eq!(pointer(document, MOVE, 150.0, 90.0), named);
    assert_eq!(hit(document, 150.0, 90.0), named);
    assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
}

#[test]
fn a_press_on_a_child_without_a_handle_reaches_its_parent() {
    let (document, body) = fixture();
    let button = add(document, body, BUTTON);
    let label = add(document, button, DIV);
    let seen = Seen::default();
    listen(button, DOWN, record, &seen);
    listen(button, CLICK, record, &seen);
    assert_eq!(divui_element_destroy(label), DivUiStatus::Ok);
    assert_eq!(pointer(document, DOWN, 50.0, 20.0), OK_NULL);
    assert_eq!(pointer(document, UP, 50.0, 20.0), OK_NULL);
    // Both events are the label's (UI Events, `click`: the topmost element
    // under the pointer), which has no handle to name it with.
    assert_eq!(seen.take(), [(DOWN, 0), (CLICK, 0)]);
    assert_eq!(
        hit(document, 50.0, 20.0),
        (DivUiStatus::Ok, button as usize)
    );
    assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
}

#[test]
fn a_captor_without_a_handle_still_loses_the_capture_on_release() {
    let (document, body) = fixture();
    let captor = add(document, body, DIV);
    let other = add(document, body, DIV);
    assert_eq!(pointer(document, DOWN, 50.0, 20.0).0, DivUiStatus::Ok);
    assert_eq!(
        divui_element_set_pointer_capture(captor, 1),
        DivUiStatus::Ok
    );
    assert_eq!(divui_element_destroy(captor), DivUiStatus::Ok);
    assert_eq!(pointer(document, MOVE, 50.0, 60.0), OK_NULL);
    assert_eq!(pointer(document, UP, 50.0, 60.0), OK_NULL);
    assert_eq!(
        pointer(document, MOVE, 50.0, 60.0),
        (DivUiStatus::Ok, other as usize)
    );
    assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
}

#[test]
fn a_range_follows_the_pointer_over_the_blank_canvas() {
    let (document, body) = fixture();
    let range = add(document, body, INPUT);
    assert_eq!(
        divui_element_set_attribute(range, text("type"), text("range")),
        DivUiStatus::Ok
    );
    let value = || {
        let mut bytes = [0; 8];
        let mut length = 0;
        assert_eq!(
            divui_element_copy_control_value(range, bytes.as_mut_ptr(), bytes.len(), &mut length),
            DivUiStatus::Ok
        );
        String::from_utf8(bytes[..length].to_vec()).unwrap()
    };
    let seen = Seen::default();
    listen(range, 16, record, &seen);
    assert_eq!(pointer(document, DOWN, 50.0, 20.0).0, DivUiStatus::Ok);
    seen.take();
    assert_eq!(pointer(document, MOVE, 150.0, 90.0), OK_NULL);
    // HTML, "Range state": the default maximum is 100.
    assert_eq!(value(), "100");
    assert_eq!(seen.take(), [(16, range as usize)]);
    assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
}

#[test]
fn callbacks_may_destroy_what_the_input_still_has_to_reach() {
    for kind in [POINTER_LEAVE, POINTER_ENTER, MOVE] {
        let (document, body) = fixture();
        let first = add(document, body, DIV);
        let second = add(document, body, DIV);
        // Inside `second`, so it is entered after it.
        let inner = add(document, second, DIV);
        let gone = Cell::new(inner);
        let listening = if kind == POINTER_LEAVE { first } else { second };
        listen(listening, kind, remove, &gone);
        assert_eq!(
            pointer(document, MOVE, 50.0, 20.0),
            (DivUiStatus::Ok, first as usize)
        );
        assert_eq!(pointer(document, MOVE, 50.0, 60.0).0, DivUiStatus::Ok);
        assert!(gone.get().is_null(), "{kind}");
        assert_eq!(
            pointer(document, MOVE, 50.0, 60.0),
            (DivUiStatus::Ok, second as usize)
        );
        assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
    }
    // A press or release that destroys its button focuses and clicks nothing.
    for kind in [DOWN, UP] {
        let (document, body) = fixture();
        let button = add(document, body, BUTTON);
        let gone = Cell::new(button);
        listen(button, kind, remove, &gone);
        assert_eq!(pointer(document, DOWN, 50.0, 20.0).0, DivUiStatus::Ok);
        assert_eq!(pointer(document, UP, 50.0, 20.0).0, DivUiStatus::Ok);
        assert!(gone.get().is_null());
        assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
    }
}

#[test]
fn focus_moves_to_an_element_without_a_handle() {
    let (document, body) = fixture();
    let first = add(document, body, BUTTON);
    let second = add(document, body, BUTTON);
    assert_eq!(divui_element_destroy(first), DivUiStatus::Ok);
    let mut focused = second;
    assert_eq!(
        divui_document_advance_focus(document, 1, &mut focused),
        DivUiStatus::Ok
    );
    assert!(focused.is_null());
    assert_eq!(
        divui_document_advance_focus(document, 1, &mut focused),
        DivUiStatus::Ok
    );
    assert_eq!(focused, second);
    assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
}

/// Start an endless animation of 1 ms at `element`.
fn animate(state: &Rc<DocumentState>, element: *mut DivUiElement) {
    let node = super::element(element as usize).unwrap().node;
    let keyframes = Keyframes::from_values(0.0_f32, 1.0_f32);
    let options = AnimationOptions {
        duration_ms: 1.0,
        iterations: IterationCount::Infinite,
        ..AnimationOptions::default()
    };
    borrow_engine_mut(state)
        .unwrap()
        .animate(
            node,
            PropertyKeyframes::typed(StyleProperty::Opacity, keyframes).unwrap(),
            options,
            AnimationTimeline::Document,
        )
        .unwrap();
}

#[test]
fn an_animation_event_bubbles_from_an_element_without_a_handle() {
    let (document, body) = fixture();
    let state = super::document(document as usize).unwrap();
    let child = add(document, body, DIV);
    let seen = Seen::default();
    listen(body, 21, record, &seen);
    animate(&state, child);
    assert_eq!(divui_element_destroy(child), DivUiStatus::Ok);
    for time in [1.0, 2.0] {
        assert_eq!(
            divui_document_set_animation_time(document, time),
            DivUiStatus::Ok
        );
        assert_eq!(seen.take(), [(21, 0)]);
    }
    drop(state);
    assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
}

#[test]
fn animation_events_that_nobody_takes_are_bounded() {
    let (document, body) = fixture();
    let state = super::document(document as usize).unwrap();
    let child = add(document, body, DIV);
    animate(&state, child);
    assert_eq!(
        divui_document_set_animation_time(document, 1.0),
        DivUiStatus::Ok
    );
    // As if the program had run for hours: one event for each frame.
    let event = state.animation_events.borrow_mut().pop().unwrap();
    let earlier = std::iter::repeat_n(event, 200_000);
    state.animation_events.borrow_mut().extend(earlier);
    assert_eq!(
        divui_document_set_animation_time(document, 2.0),
        DivUiStatus::Ok
    );
    // SAFETY: every field is an integer, a float or a pointer.
    let mut event: DivUiAnimationEvent = unsafe { std::mem::zeroed() };
    event.struct_size = size_of::<DivUiAnimationEvent>() as u32;
    event.abi_version = DIVUI_ABI_VERSION;
    let mut taken = 0;
    loop {
        let mut has_event = 0;
        assert_eq!(
            divui_document_take_animation_event(document, &mut event, &mut has_event),
            DivUiStatus::Ok
        );
        if has_event == 0 {
            break;
        }
        taken += 1;
    }
    assert_eq!(taken, div_engine::ANIMATION_EVENT_QUEUE_LIMIT);
    assert_eq!((event.iteration, event.target), (2, child));
    drop(state);
    assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
}
