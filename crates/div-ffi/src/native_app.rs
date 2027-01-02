//! C applications run the Rust application shell over their retained document.

use super::*;

pub(crate) fn native_error(error: div::Error) -> ApiError {
    match error {
        div::Error::Engine(error) => error.into(),
        div::Error::ReentrantMutation => ApiError::new(DivUiStatus::Reentrant, error.to_string()),
        div::Error::Io(error) if error.kind() == std::io::ErrorKind::OutOfMemory => {
            ApiError::new(DivUiStatus::OutOfMemory, error.to_string())
        }
        div::Error::InvalidArgument(message) => invalid(message),
        _ => ApiError::new(DivUiStatus::InvalidState, error.to_string()),
    }
}

pub(crate) fn app_state(app: *mut DivUiApp) -> Result<Rc<AppState>, ApiError> {
    match get(app as usize, HandleKind::App)? {
        LocalHandle::App(state) => Ok(state),
        _ => unreachable!("kind checked by registry"),
    }
}

struct RawEventContext {
    document: std::rc::Weak<DocumentState>,
    native_address: usize,
    target_address: usize,
}

thread_local! {
    static RAW_EVENTS: RefCell<Vec<RawEventContext>> = const { RefCell::new(Vec::new()) };
}

/// Retain the caller's target alias only for this synchronous native event.
/// A projected pseudo target uses the already resolved public origin alias.
/// Nested events get independent scopes; no borrowed C event is retained.
pub(crate) struct RawEventScope {
    native_address: usize,
}

impl RawEventScope {
    pub(crate) fn new(
        state: &Rc<DocumentState>,
        native: &div::Event,
        target_address: usize,
    ) -> Result<Self, ApiError> {
        let native_address = native as *const div::Event as usize;
        RAW_EVENTS.with(|events| {
            let mut events = events.try_borrow_mut().map_err(|_| {
                ApiError::new(DivUiStatus::Reentrant, "raw event context is borrowed")
            })?;
            events.try_reserve(1).map_err(|_| {
                ApiError::new(
                    DivUiStatus::OutOfMemory,
                    "raw event context allocation failed",
                )
            })?;
            events.push(RawEventContext {
                document: Rc::downgrade(state),
                native_address,
                target_address,
            });
            Ok(Self { native_address })
        })
    }
}

impl Drop for RawEventScope {
    fn drop(&mut self) {
        RAW_EVENTS.with(|events| {
            let removed = events.borrow_mut().pop();
            debug_assert!(removed.is_some_and(|event| event.native_address == self.native_address));
        });
    }
}

fn raw_event_target_address(state: &Rc<DocumentState>, native: &div::Event) -> Option<usize> {
    RAW_EVENTS.with(|events| {
        events
            .borrow()
            .iter()
            .rev()
            .find(|event| {
                event.native_address == native as *const div::Event as usize
                    && event
                        .document
                        .upgrade()
                        .is_some_and(|document| Rc::ptr_eq(&document, state))
            })
            .map(|event| event.target_address)
    })
}

pub(crate) fn dispatch_native_listener(
    state: &Rc<DocumentState>,
    listener_id: u64,
    node: NodeHandle,
    target: NodeHandle,
    native: &div::Event,
    capture: Option<bool>,
) -> Result<(), ApiError> {
    let event_type = match native.event_type.as_str() {
        "pointerdown" => 1,
        "pointerup" => 2,
        "pointermove" => 3,
        "click" => 4,
        "wheel" => 5,
        "keydown" => 6,
        "keyup" => 7,
        "textinput" => 8,
        "compositionstart" => 9,
        "compositionupdate" => 10,
        "compositionend" => 11,
        "focus" => 12,
        "blur" => 13,
        "pointerenter" => 14,
        "pointerleave" => 15,
        "input" => 16,
        "change" => 17,
        "beforeinput" => 18,
        "scroll" => 19,
        "animationstart" => 20,
        "animationiteration" => 21,
        "animationend" => 22,
        "animationcancel" => 23,
        "pointercancel" => 24,
        "focusin" => 25,
        "focusout" => 26,
        "select" => 27,
        "selectionchange" => 28,
        _ => return Ok(()),
    };
    let mut event = synthesized_event(
        event_type,
        DivUiUtf8 {
            data: native.key_text.as_ptr(),
            length: native.key_text.len(),
        },
    );
    event.phase = match native.phase() {
        Some(div::EventPhase::Capture) => 1,
        Some(div::EventPhase::Target) => 2,
        Some(div::EventPhase::Bubble) => 3,
        None => 0,
    };
    event.timestamp_ns = native.timestamp_ns();
    event.modifiers = native.modifiers as u32;
    event.x = native.mouse_x;
    event.y = native.mouse_y;
    event.delta_x = native.delta_x;
    event.delta_y = native.delta_y;
    event.key_code = native.key_code;
    event.pointer_id = native.pointer_id as u32;
    event.target = raw_event_target_address(state, native)
        .unwrap_or_else(|| element_address(state, target).unwrap_or(0))
        as *mut DivUiElement;
    if native.default_prevented() {
        event.flags |= DIVUI_EVENT_FLAG_DEFAULT_PREVENTED;
    }
    if native.propagation_stopped() {
        event.flags |= DIVUI_EVENT_FLAG_PROPAGATION_STOPPED;
    }
    if native.immediate_propagation_stopped() {
        event.flags |= DIVUI_EVENT_FLAG_IMMEDIATE_PROPAGATION_STOPPED;
    }
    let _event_scope = super::event_properties::EventPropertiesScope::new(state, native, &event);
    let _focus_scope = super::focus_events::FocusEventScope::new(state, native, &event);
    let _input_scope = super::input_events::InputEventScope::new(state, native, &event);
    invoke_event_listener(
        state,
        listener_id,
        node,
        capture,
        native.cancelable(),
        &mut event,
    )?;
    if event.flags & DIVUI_EVENT_FLAG_DEFAULT_PREVENTED != 0 {
        native.prevent_default();
    }
    if event.flags & DIVUI_EVENT_FLAG_IMMEDIATE_PROPAGATION_STOPPED != 0 {
        native.stop_immediate_propagation();
    } else if event.flags & DIVUI_EVENT_FLAG_PROPAGATION_STOPPED != 0 {
        native.stop_propagation();
    }
    Ok(())
}

/// One name per C event kind. The shared native listener adapter also matches
/// the historical mouse aliases for pointer registrations.
pub(crate) fn native_event_name(event_type: u32) -> Option<&'static str> {
    Some(match event_type {
        1 => "pointerdown",
        2 => "pointerup",
        3 => "pointermove",
        4 => "click",
        5 => "wheel",
        6 => "keydown",
        7 => "keyup",
        8 => "textinput",
        9 => "compositionstart",
        10 => "compositionupdate",
        11 => "compositionend",
        12 => "focus",
        13 => "blur",
        14 => "pointerenter",
        15 => "pointerleave",
        16 => "input",
        17 => "change",
        18 => "beforeinput",
        19 => "scroll",
        20 => "animationstart",
        21 => "animationiteration",
        22 => "animationend",
        23 => "animationcancel",
        24 => "pointercancel",
        25 => "focusin",
        26 => "focusout",
        27 => "select",
        28 => "selectionchange",
        _ => return None,
    })
}

pub(crate) fn callback_error(error: ApiError) -> div::Error {
    match error.status {
        DivUiStatus::Reentrant => div::Error::ReentrantMutation,
        _ => div::Error::Platform(error.message),
    }
}

thread_local! {
    static NATIVE_RUN_ACTIVE: Cell<bool> = const { Cell::new(false) };
}

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
struct RunGuard(Rc<AppState>);

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
impl Drop for RunGuard {
    fn drop(&mut self) {
        self.0.running.set(false);
        self.0.exit_handle.borrow_mut().take();
        NATIVE_RUN_ACTIVE.with(|active| active.set(false));
    }
}

// SAFETY CONTRACT: app is a live owning-thread handle. config is readable;
// callback and user_data stay valid until this blocking call returns. Callbacks
// must not unwind, retain event pointers, or begin another native run.
#[no_mangle]
pub extern "C" fn divui_app_run(
    app_handle: *mut DivUiApp,
    config: *const DivUiAppRunConfig,
) -> DivUiStatus {
    ffi(|| {
        let state = app_state(app_handle)?;
        if config.is_null() {
            return Err(invalid("app run configuration is null"));
        }
        // SAFETY: the versioned configuration starts with a readable u32 size.
        // Read the header before constructing a reference to the full layout.
        let struct_size = unsafe { ptr::read(config.cast::<u32>()) };
        if struct_size < 2 * size_of::<u32>() as u32 {
            return Err(invalid("app run configuration header is too small"));
        }
        // SAFETY: a declared header includes the ABI-version field.
        let abi_version = unsafe { ptr::read(config.cast::<u32>().add(1)) };
        check_header(struct_size, abi_version, size_of::<DivUiAppRunConfig>())?;
        // SAFETY: the validated size covers the complete current layout. The
        // caller supplies readable storage for its declared struct_size.
        let config = unsafe { *config };
        if config.flags != 0 || config.reserved != 0 {
            return Err(invalid("app run reserved fields must be zero"));
        }
        if NATIVE_RUN_ACTIVE.with(Cell::get) || state.running.get() {
            return Err(ApiError::new(
                DivUiStatus::Reentrant,
                "a native application run is already active",
            ));
        }
        if state.has_run.get() {
            return Err(ApiError::new(
                DivUiStatus::InvalidState,
                "an app can attempt its native run only once",
            ));
        }
        #[cfg(not(any(
            all(feature = "linux", target_os = "linux"),
            all(feature = "macos", target_os = "macos"),
            all(feature = "windows", target_os = "windows")
        )))]
        return Err(native_error(div::Error::PlatformUnavailable));
        #[cfg(any(
            all(feature = "linux", target_os = "linux"),
            all(feature = "macos", target_os = "macos"),
            all(feature = "windows", target_os = "windows")
        ))]
        {
            let mut application = native_application(&state)?;
            let exit = application.exit_handle();
            if state.exit_requested.get() {
                exit.request_exit();
            }
            *state.exit_handle.borrow_mut() = Some(exit);
            state.running.set(true);
            state.has_run.set(true);
            NATIVE_RUN_ACTIVE.with(|active| active.set(true));
            let _guard = RunGuard(state.clone());
            let address = app_handle as usize;
            application.on_platform_event(move |event| {
                let events = state
                    .document
                    .native
                    .drain_animation_events()
                    .expect("native event processing released document borrows");
                state.document.animation_events.borrow_mut().extend(events);
                // An event the frozen C raw event cannot carry reaches only
                // the document, through the App.
                if let (Some(callback), Some(raw)) = (config.callback, platform_event(event)) {
                    // SAFETY: callback/user_data validity spans this run. Text
                    // and path borrow the event for this call only. No engine,
                    // registry, document, or listener-list borrow is held.
                    unsafe { callback(address as *mut DivUiApp, &raw, config.user_data) };
                }
            });
            application.run_document().map_err(native_error)
        }
    })
}

// SAFETY CONTRACT: app is a live handle owned by the calling UI thread.
#[no_mangle]
pub extern "C" fn divui_app_request_exit(app_handle: *mut DivUiApp) -> DivUiStatus {
    ffi(|| {
        let state = app_state(app_handle)?;
        state.exit_requested.set(true);
        if let Some(exit) = state
            .exit_handle
            .try_borrow()
            .map_err(|_| ApiError::new(DivUiStatus::Reentrant, "exit handle is borrowed"))?
            .as_ref()
        {
            exit.request_exit();
        }
        Ok(())
    })
}

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
pub(crate) fn native_application(state: &AppState) -> Result<div::App, ApiError> {
    let viewport = borrow_engine(&state.document)?.viewport();
    div::App::from_document(
        state.document.native.clone(),
        div::WindowOptions {
            title: state.title.clone(),
            icon: None,
            size: div::LogicalSize::new(viewport.logical_width(), viewport.logical_height()),
            backend: match state.backend {
                1 => div::BackendPreference::OpenGl,
                2 => div::BackendPreference::Software,
                _ => div::BackendPreference::Auto,
            },
        },
    )
    .map_err(native_error)
}

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
fn platform_event(event: &div_platform::PlatformEvent) -> Option<DivUiPlatformEvent> {
    use div_platform::{KeyPhase, PlatformEvent, PointerButton, PointerPhase};
    let mut raw = DivUiPlatformEvent {
        struct_size: size_of::<DivUiPlatformEvent>() as u32,
        abi_version: DIVUI_ABI_VERSION,
        event_type: 0,
        phase: 0,
        flags: 0,
        backend: 0,
        pointer_id: 0,
        x: 0.0,
        y: 0.0,
        delta_x: 0.0,
        delta_y: 0.0,
        key_code: 0,
        modifiers: 0,
        button: 0,
        reserved: 0,
        frame_number: 0,
        time_ms: 0.0,
        text: DivUiUtf8 {
            data: ptr::null(),
            length: 0,
        },
        path: ptr::null(),
        path_length: 0,
        viewport: DivUiViewportMetrics {
            logical_width: 0.0,
            logical_height: 0.0,
            physical_width: 0,
            physical_height: 0,
            device_scale_factor: 0.0,
            authority: 0,
            reserved: 0,
        },
    };
    let utf8 = |text: &str| DivUiUtf8 {
        data: text.as_ptr(),
        length: text.len(),
    };
    let modifiers = |value: &div_platform::Modifiers| {
        u32::from(value.shift)
            | (u32::from(value.control) << 1)
            | (u32::from(value.alt) << 2)
            | (u32::from(value.meta) << 3)
    };
    match event {
        PlatformEvent::BackendChanged(status) => {
            raw.event_type = 1;
            raw.backend = match status.active {
                // The current C ABI has only auto, OpenGL and software.
                div_platform::BackendPreference::Auto
                | div_platform::BackendPreference::Metal
                | div_platform::BackendPreference::Vulkan
                | div_platform::BackendPreference::VulkanHighPerformance => 0,
                div_platform::BackendPreference::OpenGl => 1,
                div_platform::BackendPreference::Software => 2,
            };
            if let Some(reason) = &status.fallback_reason {
                raw.text = utf8(reason);
                raw.flags = 4;
            }
        }
        PlatformEvent::Resized(viewport) => {
            raw.event_type = 2;
            raw.viewport = DivUiViewportMetrics {
                logical_width: viewport.logical_width(),
                logical_height: viewport.logical_height(),
                physical_width: viewport.physical_width(),
                physical_height: viewport.physical_height(),
                device_scale_factor: viewport.device_scale_factor(),
                authority: 2,
                reserved: 0,
            };
        }
        PlatformEvent::Pointer {
            pointer_id,
            phase,
            x,
            y,
            button,
            modifiers: keys,
        } => {
            raw.event_type = 3;
            raw.pointer_id = *pointer_id;
            raw.x = *x;
            raw.y = *y;
            raw.phase = match phase {
                PointerPhase::Move => 0,
                PointerPhase::Down => 1,
                PointerPhase::Up => 2,
                PointerPhase::Cancel => 3,
                PointerPhase::Leave => 4,
            };
            raw.button = match button {
                PointerButton::Left => 0,
                PointerButton::Middle => 1,
                PointerButton::Right => 2,
                PointerButton::Other(value) => 3 + u32::from(*value),
            };
            raw.modifiers = modifiers(keys);
        }
        // The frozen v0.2 raw event has no delta mode. Native wheels report
        // pixels; only Windows' "one screen at a time" setting reports pages,
        // whose notch then reaches C as one pixel.
        PlatformEvent::Wheel {
            x,
            y,
            delta_x,
            delta_y,
            delta_mode: _,
            modifiers: keys,
        } => {
            raw.event_type = 4;
            raw.x = *x;
            raw.y = *y;
            raw.delta_x = *delta_x;
            raw.delta_y = *delta_y;
            raw.modifiers = modifiers(keys);
        }
        PlatformEvent::Key {
            phase,
            key_code,
            text,
            modifiers: keys,
            repeat,
        } => {
            raw.event_type = 5;
            raw.phase = u32::from(*phase == KeyPhase::Up);
            raw.key_code = *key_code;
            raw.modifiers = modifiers(keys);
            raw.flags = u32::from(*repeat);
            if let Some(text) = text {
                raw.text = utf8(text);
            }
        }
        PlatformEvent::TextInput(text) => {
            raw.event_type = 6;
            raw.text = utf8(text);
        }
        PlatformEvent::CompositionStart => raw.event_type = 7,
        PlatformEvent::CompositionUpdate(text) => {
            raw.event_type = 8;
            raw.text = utf8(text);
        }
        PlatformEvent::CompositionEnd(text) => {
            raw.event_type = 9;
            raw.text = utf8(text);
        }
        PlatformEvent::Focused(focused) => {
            raw.event_type = 10;
            raw.flags = u32::from(*focused) << 1;
        }
        PlatformEvent::DroppedFile(path) | PlatformEvent::HoveredFile(path) => {
            raw.event_type = if matches!(event, PlatformEvent::DroppedFile(_)) {
                11
            } else {
                12
            };
            // Native filesystem bytes on Unix; UTF-8 (WTF-8 for unpaired
            // surrogates) on Windows. Borrowed for the callback's duration.
            let bytes = path.as_os_str().as_encoded_bytes();
            raw.path = bytes.as_ptr();
            raw.path_length = bytes.len();
        }
        PlatformEvent::HoveredFileCancelled => raw.event_type = 13,
        PlatformEvent::Presented {
            frame_number,
            time_ms,
        } => {
            raw.event_type = 14;
            raw.frame_number = *frame_number;
            raw.time_ms = *time_ms;
        }
        PlatformEvent::CloseRequested => raw.event_type = 15,
        // The App applies it to the document. The v0.2 raw event has no
        // type for it, so C callbacks do not see it.
        PlatformEvent::SystemPreferencesChanged(_) => return None,
        // The App moves the document's file drag with it; the v0.2 raw event
        // has no type for it either.
        PlatformEvent::FileDragMoved { .. } => return None,
        // The frozen v0.2 raw event has no phase for it.
        PlatformEvent::MouseReleaseMissed { .. } => return None,
        // The App tells the document; the v0.2 raw event has no type for it.
        PlatformEvent::StatusChanged(_) => return None,
        // C applications draw no native popups.
        PlatformEvent::ScreenArea { .. } => return None,
    }
    Some(raw)
}
