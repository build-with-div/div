//! The C interface under calls that keep its contract: every pointer is
//! live and every handle is destroyed once. The order is random, and so are
//! handles whose node is gone and arguments the interface must refuse.

use crate::input::Input;
use div_ffi::*;
use std::ffi::c_void;
use std::mem::{size_of, MaybeUninit};
use std::ptr;

const ELEMENTS: usize = 32;
const LISTENERS: usize = 16;
const OPERATIONS: usize = 200;
const PAINTS: usize = 3;

const TEXTS: &[&str] = &[
    "",
    "a",
    "some words",
    "\u{5d0}\u{1f600}",
    "display: flex; width: 50%",
    "position: absolute; top: 2px; overflow: auto",
    "checkbox",
    "text",
    "range",
    "12",
    "1px solid red",
    "linear-gradient(red, blue)",
    "translate(3px) rotate(10deg)",
    "auto",
];
const NAMES: &[&str] = &[
    "style", "class", "id", "type", "value", "disabled", "hidden", "dir", "colspan", "bad name", "",
];

fn view(text: &str) -> DivUiUtf8 {
    DivUiUtf8 {
        data: text.as_ptr(),
        length: text.len(),
    }
}

/// A panic is contained at the boundary and becomes `Internal`: no input may
/// cause one.
#[track_caller]
fn called(status: DivUiStatus) -> bool {
    assert!(status != DivUiStatus::Internal, "an internal error");
    status == DivUiStatus::Ok
}

/// Call `call` with storage for its result, which it writes when it returns
/// `Ok`.
#[track_caller]
fn output<T>(call: impl FnOnce(*mut T) -> DivUiStatus) -> Option<T> {
    let mut value = MaybeUninit::<T>::zeroed();
    let ok = called(call(value.as_mut_ptr()));
    // SAFETY: the call returned `Ok`, so it wrote the result.
    ok.then(|| unsafe { value.assume_init() })
}

fn event(kind: u32, input: &mut Input<'_>) -> DivUiEvent {
    DivUiEvent {
        struct_size: size_of::<DivUiEvent>() as u32,
        abi_version: DIVUI_ABI_VERSION,
        event_type: kind,
        phase: 0,
        flags: 0,
        modifiers: u32::from(input.byte() & 0xf),
        timestamp_ns: 0,
        x: input.coordinate(),
        y: input.coordinate(),
        delta_x: 0.0,
        delta_y: 20.0,
        key_code: 0,
        pointer_id: u32::from(input.byte() % 3),
        text: view(""),
        target: ptr::null_mut(),
        current_target: ptr::null_mut(),
    }
}

/// A listener that changes the element it is told about, as an app's does.
unsafe extern "C" fn listener(event: *mut DivUiEvent, user_data: *mut c_void) {
    // SAFETY: the interface passes a live event for the length of the call.
    let event = unsafe { &mut *event };
    // The number the listener was added with, not a pointer.
    match user_data as usize {
        0 => {
            called(divui_element_set_attribute(
                event.current_target,
                view("class"),
                view("seen"),
            ));
        }
        1 => {
            called(divui_element_set_text(
                event.current_target,
                view("changed"),
            ));
        }
        2 => {
            called(divui_element_detach(event.current_target));
        }
        3 => event.flags |= DIVUI_EVENT_FLAG_DEFAULT_PREVENTED,
        _ => event.flags |= DIVUI_EVENT_FLAG_PROPAGATION_STOPPED,
    }
}

struct Session {
    document: *mut DivUiDocument,
    elements: Vec<*mut DivUiElement>,
    listeners: Vec<*mut DivUiListener>,
    time: f64,
    paints: usize,
}

impl Session {
    fn element(&self, input: &mut Input<'_>) -> *mut DivUiElement {
        input.pick(&self.elements)
    }

    /// Keep a new handle, or give it back when there are enough.
    fn keep(&mut self, element: Option<*mut DivUiElement>) {
        let Some(element) = element.filter(|element| !element.is_null()) else {
            return;
        };
        if self.elements.len() < ELEMENTS {
            self.elements.push(element);
        } else {
            assert!(called(divui_element_destroy(element)));
        }
    }

    /// A handle that stays the session's: it must be one of those it holds.
    #[track_caller]
    fn borrowed(&self, element: Option<*mut DivUiElement>) {
        if let Some(element) = element.filter(|element| !element.is_null()) {
            assert!(self.elements.contains(&element), "a handle of nobody's");
        }
    }

    fn step(&mut self, input: &mut Input<'_>) {
        let document = self.document;
        match input.byte() % 26 {
            0 | 1 => {
                // One past the last tag, which the interface must refuse.
                let tag = input.index(40) as i32;
                let parent = self.element(input);
                let element = output(|out| divui_element_create(document, tag, out));
                if let Some(element) = element {
                    called(divui_element_append_child(parent, element));
                }
                self.keep(element);
            }
            2 => {
                let text = output(|out| divui_text_create(document, view(input.pick(TEXTS)), out));
                if let Some(text) = text {
                    called(divui_element_append_child(self.element(input), text));
                }
                self.keep(text);
            }
            3 => {
                called(divui_element_append_child(
                    self.element(input),
                    self.element(input),
                ));
            }
            4 => {
                called(divui_element_insert_before(
                    self.element(input),
                    self.element(input),
                    self.element(input),
                ));
            }
            5 => {
                called(divui_element_detach(self.element(input)));
            }
            6 => {
                // The handle stays, and is stale from now on.
                called(divui_element_remove(self.element(input)));
            }
            7 if self.elements.len() > 1 => {
                let index = 1 + input.index(self.elements.len() - 1);
                let element = self.elements.swap_remove(index);
                assert!(called(divui_element_destroy(element)));
            }
            8 | 9 => {
                called(divui_element_set_attribute(
                    self.element(input),
                    view(input.pick(NAMES)),
                    view(input.pick(TEXTS)),
                ));
            }
            10 => {
                let name = input.pick(NAMES);
                let element = self.element(input);
                let value = output(|out| divui_element_get_attribute_v1(element, view(name), out));
                if let Some(buffer) = value.filter(|buffer| !buffer.is_null()) {
                    let length = divui_buffer_length(buffer);
                    assert!(length == 0 || !divui_buffer_data(buffer).is_null());
                    assert!(called(divui_buffer_destroy(buffer)));
                }
                called(divui_element_remove_attribute(element, view(name)));
            }
            11 | 12 => {
                let property = 1 + (i32::from(input.byte()) | i32::from(input.byte() & 1) << 8);
                let literal = view(input.pick(TEXTS));
                let element = self.element(input);
                let value = output(|out| divui_style_value_parse(property, literal, out));
                if let Some(value) = value {
                    called(divui_element_set_property(element, property, &value));
                    // Tags up to 5 hold no pointer.
                    if value.tag > 5 {
                        // SAFETY: the interface made this value, and its tag
                        // says that it holds a compound.
                        let compound = unsafe { value.data.compound };
                        assert!(called(divui_style_compound_destroy(compound.cast_mut())));
                    }
                } else {
                    output(|out| divui_element_remove_property(element, property, out));
                }
            }
            13 if self.listeners.len() < LISTENERS => {
                // One past the last event type, too.
                let kind = input.index(30) as i32;
                let capture = input.byte() & 1;
                let action = input.index(5) as *mut c_void;
                let element = self.element(input);
                self.listeners.extend(output(|out| {
                    divui_element_add_event_listener(
                        element,
                        kind,
                        capture,
                        Some(listener),
                        action,
                        out,
                    )
                }));
            }
            14 if !self.listeners.is_empty() => {
                let index = input.index(self.listeners.len());
                assert!(called(divui_listener_destroy(
                    self.listeners.swap_remove(index)
                )));
            }
            15 => {
                let kind = 1 + input.index(28) as u32;
                let mut event = event(kind, input);
                called(divui_document_dispatch_event(
                    document,
                    self.element(input),
                    &mut event,
                ));
            }
            16 | 17 => {
                let kind = input.pick(&[1, 2, 3, 24]);
                let mut event = event(kind, input);
                called(divui_document_dispatch_pointer_event(document, &mut event));
            }
            18 => {
                let mut event = event(input.pick(&[6, 7]), input);
                let (code, name) = input.pick(&[
                    (8, "Backspace"),
                    (9, "Tab"),
                    (13, "Enter"),
                    (37, "ArrowLeft"),
                    (65, "a"),
                    (90, "z"),
                ]);
                event.key_code = code;
                event.text = view(name);
                called(divui_document_dispatch_key_input_v1(
                    document,
                    &event,
                    view(if name.len() == 1 { name } else { "" }),
                ));
            }
            19 => {
                called(divui_document_dispatch_text_input_v1(
                    document,
                    view(input.pick(TEXTS)),
                ));
            }
            20 => {
                let element = self.element(input);
                called(divui_element_focus(element));
                called(divui_element_set_control_value(
                    element,
                    view(input.pick(TEXTS)),
                ));
                let (anchor, focus) = (input.index(16), input.index(16));
                called(divui_element_set_selection(element, anchor, focus));
                let mut length = 0;
                let mut value = [0_u8; 8];
                called(divui_element_copy_control_value(
                    element,
                    value.as_mut_ptr(),
                    value.len(),
                    &mut length,
                ));
            }
            21 => {
                let element = self.element(input);
                output(|out| divui_element_get_bounds(element, out));
                let mut count = 0;
                let mut rects = [DivUiRect {
                    x: 0.0,
                    y: 0.0,
                    width: 0.0,
                    height: 0.0,
                }; 2];
                called(divui_element_get_client_rects_v1(
                    element,
                    rects.as_mut_ptr(),
                    rects.len(),
                    &mut count,
                ));
                called(divui_element_scroll_to(element, 3.0, 40.0));
            }
            22 => {
                let source = self.element(input);
                let copy = output(|out| divui_element_clone_subtree_v1(source, out));
                self.keep(copy);
            }
            23 => {
                let (x, y) = (input.coordinate(), input.coordinate());
                let hit = output(|out| divui_document_hit_test(document, x, y, out));
                self.borrowed(hit);
                let direction = input.pick(&[1, -1, 0]);
                let next = output(|out| divui_document_advance_focus(document, direction, out));
                self.borrowed(next);
                let found = output(|out| divui_document_element_by_id(document, view("a"), out));
                self.keep(found);
            }
            24 if self.paints < PAINTS => {
                self.paints += 1;
                self.paint();
            }
            _ => {
                self.time += 16.0;
                // An update that is begun and not ended: the calls in it
                // are one batch, or are refused.
                match input.byte() % 4 {
                    0 => called(divui_document_begin_update(document)),
                    1 => called(divui_document_end_update(document)),
                    _ => called(divui_document_set_animation_time(document, self.time)),
                };
                called(divui_document_update(document));
                output(|out| divui_document_dispatch_pending_events_v1(document, out));
            }
        }
    }

    fn paint(&mut self) {
        let mut bitmap = DivUiBitmap {
            struct_size: size_of::<DivUiBitmap>() as u32,
            abi_version: DIVUI_ABI_VERSION,
            width: 0,
            height: 0,
            stride: 0,
            pixels: ptr::null_mut(),
        };
        if called(divui_document_render_rgba(self.document, &mut bitmap)) {
            assert_eq!(
                divui_buffer_length(bitmap.pixels),
                bitmap.stride * bitmap.height as usize
            );
            assert!(called(divui_buffer_destroy(bitmap.pixels)));
        }
    }
}

pub fn ffi_calls(data: &[u8]) {
    let mut input = Input::new(data);
    let config = DivUiDocumentConfig {
        struct_size: size_of::<DivUiDocumentConfig>() as u32,
        abi_version: DIVUI_ABI_VERSION,
        viewport: DivUiViewportMetrics {
            logical_width: 96.0,
            logical_height: 64.0,
            physical_width: 96,
            physical_height: 64,
            device_scale_factor: 1.0,
            authority: 1,
            reserved: 0,
        },
    };
    let document = output(|out| divui_document_create(&config, out)).unwrap();
    let root = output(|out| divui_document_root(document, out)).unwrap();
    let mut session = Session {
        document,
        elements: vec![root],
        listeners: Vec::new(),
        time: 0.0,
        paints: 0,
    };
    let document_last = input.flag();
    for _ in 0..OPERATIONS {
        if input.is_empty() {
            break;
        }
        session.step(&mut input);
    }
    session.paint();
    // Handles may outlive their document.
    if !document_last {
        assert!(called(divui_document_destroy(document)));
    }
    for listener in session.listeners {
        assert!(called(divui_listener_destroy(listener)));
    }
    for element in session.elements {
        assert!(called(divui_element_destroy(element)));
    }
    if document_last {
        assert!(called(divui_document_destroy(document)));
    }
}
