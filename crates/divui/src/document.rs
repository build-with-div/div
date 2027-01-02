//! Safe, single-thread-affine document API over `div-engine`.

use crate::element::{class_tokens, validate_class_token, Element};
use crate::events::{
    Event, EventCallback, EventPhase, InputType, KeyEventType, Listener, ListenerHandle,
    ListenerOptions, Modifiers, MouseButton, MouseEventType, WheelDeltaMode,
};
use crate::mac_keys::MacKey;
use crate::pointer::{PointerInput, PointerInputKind};
use crate::style::{Bitmap, Error};
use crate::{AriaNotifyPriority, ColorScheme, ContrastPreference, ForcedColors, MediaQueryList};
use div_compositor::SoftwareCompositor;
use div_dom::{ElementTag, FormControlRole};
use div_engine::{
    AccessibilityAction, AccessibilityTreeUpdate, AnimationEvent, AnimationEventKind, AnimationId,
    AnimationState, ControlAdjustment, EditCommand, Engine, EngineOptions,
    EventPhase as EngineEventPhase, FocusAfterPress, FocusLeft, FocusOrigin, NodeHandle,
    PointerEventKind, RasterConfiguration, ScrollAnimationId, ScrollButtonDirection,
    ScrollGranularity, TextDirection, TextUnit, ViewportMetrics,
};
use div_style::ImageResourceId;
use div_text::{
    FontCollection, FontFaceDescriptor, FontFaceHandle, FontFaceInfo, FontPaletteHandle,
    FontPaletteValuesDescriptor, HyphenationDictionaryHandle,
};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

#[path = "form_data.rs"]
mod form_data;
#[path = "form_submission.rs"]
mod form_submission;
#[path = "label_activation.rs"]
mod label_activation;
#[cfg(test)]
#[path = "listener_tests.rs"]
mod listener_tests;
#[path = "output_element.rs"]
mod output_element;
#[path = "pointer_dispatch.rs"]
mod pointer_dispatch;
#[path = "range_drag.rs"]
mod range_drag;
#[cfg(test)]
#[path = "raw_event_tests.rs"]
mod raw_event_tests;
#[cfg(test)]
#[path = "scroll_notification_tests.rs"]
mod scroll_notification_tests;
#[path = "selection_tasks.rs"]
mod selection_tasks;
#[path = "text_editing.rs"]
mod text_editing;
#[path = "touch_pan.rs"]
mod touch_pan;

pub use form_data::FormData;

type ResourceProvider = dyn Fn(&str) -> Option<Vec<u8>>;
#[cfg(feature = "ffi-integration")]
type ForeignEventHandler =
    dyn Fn(NodeHandle, NodeHandle, &Event, Option<bool>) -> Result<(), Error>;

static NEXT_LISTENER_REGISTRATION_ID: AtomicU64 = AtomicU64::new(1);

/// A new listener id, unique across every document and listener kind, so a
/// [`ListenerHandle`](crate::ListenerHandle) names one listener.
pub(crate) fn next_listener_id() -> Result<u64, Error> {
    NEXT_LISTENER_REGISTRATION_ID
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
        .map_err(|_| listener_allocation_error())
}

#[derive(Clone)]
pub(crate) enum RegisteredCallback {
    Rust(EventCallback),
    #[cfg(feature = "ffi-integration")]
    Foreign(Rc<ForeignEventHandler>),
}

#[derive(Clone)]
pub(crate) struct RegisteredListener {
    pub(crate) id: u64,
    capture: bool,
    /// Removed before its first call (`AddEventListenerOptions.once`).
    once: bool,
    /// Resolved when added, as Chromium resolves the default.
    passive: bool,
    callback: RegisteredCallback,
}

/// An attribute whose change can make the focused element unfocusable at
/// once: pinned Chromium 147 blurs it synchronously when it becomes
/// `disabled` or loses its `tabindex` (`focus-fixup-v1`). A change that
/// stops it being rendered waits for the frame's focus fixup instead.
fn changes_focusability(name: &str) -> bool {
    name.eq_ignore_ascii_case("disabled")
        || name.eq_ignore_ascii_case("tabindex")
        // A link without `href` is no longer focusable.
        || name.eq_ignore_ascii_case("href")
}

/// The HTML Standard's document under the engine's viewport: an `html`
/// element holding a `body` element. An engine that already holds them, made
/// for another document over the same engine, keeps them.
fn document_root(engine: &mut Engine) -> Result<(NodeHandle, NodeHandle), Error> {
    let root = engine.root();
    let html = engine
        .children(root)?
        .into_iter()
        .find(|&child| matches!(engine.element_tag(child), Ok(ElementTag::Html)));
    if let Some(html) = html {
        let body = engine
            .children(html)?
            .into_iter()
            .find(|&child| matches!(engine.element_tag(child), Ok(ElementTag::Body)))
            .ok_or(div_engine::EngineError::InvalidInput(
                "the engine's html element has no body",
            ))?;
        return Ok((html, body));
    }
    let html = engine.create_native_element(ElementTag::Html)?;
    let body = engine.create_native_element(ElementTag::Body)?;
    engine.append_child(root, html)?;
    engine.append_child(html, body)?;
    Ok((html, body))
}

pub(crate) fn listener_allocation_error() -> Error {
    Error::Io(std::io::Error::from(std::io::ErrorKind::OutOfMemory))
}

fn owned_listener_event_key(value: &str) -> Result<String, Error> {
    let mut key = String::new();
    key.try_reserve(value.len())
        .map_err(|_| listener_allocation_error())?;
    key.push_str(value);
    Ok(key)
}

pub(crate) struct DocumentInner {
    pub engine: Rc<RefCell<Engine>>,
    /// Others hold the engine too and read it without this document.
    pub shares_engine: bool,
    /// The document's `html` element, the viewport's only child.
    document_element: NodeHandle,
    /// The document's `body` element, the `html` element's only child when
    /// the document is created.
    body: NodeHandle,
    pub listeners: RefCell<crate::listener_store::ListenerStore>,
    pub resource_provider: RefCell<Option<Rc<ResourceProvider>>>,
    pub clipboard: RefCell<crate::clipboard::ClipboardContent>,
    pub(crate) composition_target: Cell<Option<NodeHandle>>,
    pub(crate) keyboard_activation: Cell<Option<(NodeHandle, u64)>>,
    keyboard_activation_generation: Cell<u64>,
    /// The keys of text are those of macOS (mac_keys.rs).
    pub(crate) mac_keys: Cell<bool>,
    /// The left button was last pressed with Control there, which opens a
    /// menu.
    pub(crate) control_click: Cell<bool>,
    /// The element that heard `focus` before the document entered its
    /// window, until the first activation (window_focus.rs).
    pub(crate) focus_heard: Cell<Option<NodeHandle>>,
    /// Whether the document is in a window that the system has not activated
    /// yet (window_focus.rs).
    pub(crate) window_is_new: Cell<bool>,
    composition_generation: Cell<u64>,
    /// What the composition is doing, and the generation that does it.
    composition_step: Cell<(text_editing::CompositionStep, u64)>,
    modal_generation: Cell<u64>,
    pub(crate) animation_events: RefCell<div_engine::AnimationEventQueue>,
    pub(crate) animation_frames: RefCell<crate::animation_frame::AnimationFrameCallbacks>,
    pub(crate) resize_observers: RefCell<crate::resize_observer::ResizeObservers>,
    pub(crate) virtual_lists: crate::virtual_list::VirtualLists,
    pub(crate) intersection_observers: RefCell<crate::intersection_observer::IntersectionObservers>,
    pub(crate) error_handlers: RefCell<crate::reported_error::ErrorHandlers>,
    pub(crate) panic_policy: Cell<Option<crate::PanicPolicy>>,
    pub(crate) error_view: RefCell<Option<crate::error_boundary::ErrorView>>,
    pub(crate) media_query_listeners: RefCell<crate::media_query_list::MediaQueryListeners>,
    pub(crate) view: crate::viewport::ViewState,
    active_clicks: RefCell<HashSet<NodeHandle>>,
    /// The app's code clicks, not the user.
    scripted_click: Cell<bool>,
    form_events: form_submission::FormEvents,
    pointers: RefCell<pointer_dispatch::PointerDispatchState>,
    pub(crate) drag: RefCell<crate::drag_drop::DragState>,
    /// A press began on a search field's clear button (search_field.rs).
    pub(crate) search_cancel_press: Cell<Option<NodeHandle>>,
    pub(crate) selection_tasks: selection_tasks::SelectionTasks,
    pub(crate) dialog_events: crate::dialog_element::DialogEvents,
    pub(crate) image_elements: crate::image_element::ImageElements,
    pub(crate) video_elements: crate::video::VideoElements,
    pub(crate) native_popups: crate::native_popup::NativePopups,
    transaction_depth: Cell<usize>,
    /// The compositor `render_to_bitmap` keeps between frames, so a frame
    /// rasters only the tiles its damage meets (RFC 0006 A2). It goes with
    /// the document.
    compositor: RefCell<Option<SoftwareCompositor>>,
    style_preset: Cell<crate::StylePreset>,
    /// The classes of the `css!` blocks this document has adopted.
    pub(crate) scoped_styles: RefCell<HashSet<&'static str>>,
    #[cfg(feature = "testing")]
    _counted: crate::lifecycle_counts::CountedDocument,
    pub(crate) lifetimes: crate::teardown::Lifetimes,
    #[cfg(feature = "ffi-integration")]
    foreign_event_handler: RefCell<Option<Rc<ForeignEventHandler>>>,
}

struct KeyboardActivationRelease {
    document: Rc<DocumentInner>,
    activation: Option<(NodeHandle, u64)>,
}
impl KeyboardActivationRelease {
    fn release(&self) -> bool {
        let current = self.document.keyboard_activation.get();
        let matches = self.activation.is_some() && current == self.activation;
        if matches {
            self.document.keyboard_activation.set(None);
        }
        matches
    }
}
impl Drop for KeyboardActivationRelease {
    fn drop(&mut self) {
        if self.document.keyboard_activation.get() == self.activation {
            self.document.keyboard_activation.set(None);
        }
    }
}

struct ClickScope {
    document: Rc<DocumentInner>,
    target: NodeHandle,
}
impl Drop for ClickScope {
    fn drop(&mut self) {
        self.document
            .active_clicks
            .borrow_mut()
            .remove(&self.target);
    }
}

fn legacy_pointer_input(
    pointer_id: u64,
    kind: PointerInputKind,
    x: f32,
    y: f32,
    button: MouseButton,
    modifiers: Modifiers,
    touch: bool,
) -> Result<PointerInput, Error> {
    let input = PointerInput::mouse(kind, x, y)
        .with_button(button)
        .with_modifiers(modifiers);
    if !touch {
        return Ok(input);
    }
    let id =
        i32::try_from(pointer_id).map_err(|_| Error::InvalidArgument("pointer id out of range"))?;
    Ok(PointerInput {
        pointer_id: crate::pointer::PointerId(id),
        pointer_type: crate::pointer::PointerType::Touch,
        ..input
    })
}

/// Cloneable owner reference for one retained native document.
///
/// # Nesting
///
/// Elements may nest 128 levels deep, and 32 in a debug build, on the 8 MiB
/// of stack that a program's main thread has on Linux and macOS and in an app
/// made with `div new`. Creating, moving and removing elements works at any
/// depth, but drawing descends one call per level: a much deeper tree ends
/// the program with a stack overflow, which [`PanicPolicy`](crate::PanicPolicy)
/// cannot catch. Limit the depth where it follows from data, as in a comment
/// thread or a tree view.
///
/// Multi-column boxes directly in each other, and `display: table-cell` boxes
/// in each other without a table, take more stack: keep those to 20 levels.
/// A `fieldset` with columns in another one still takes about twice as long to
/// lay out with each level: keep those below ten levels.
#[derive(Clone)]
pub struct Document {
    pub(crate) inner: Rc<DocumentInner>,
}

impl Document {
    /// Create a document with the given logical size at scale 1. Returns an error for invalid
    /// dimensions.
    pub fn new(width: i32, height: i32) -> Result<Self, Error> {
        let width = u32::try_from(width).map_err(|_| Error::InvalidArgument("invalid width"))?;
        let height = u32::try_from(height).map_err(|_| Error::InvalidArgument("invalid height"))?;
        Self::with_viewport_metrics(ViewportMetrics::from_logical_size(
            f64::from(width),
            f64::from(height),
            1.0,
        )?)
    }

    /// Create a document with explicit logical dimensions and device scale.
    pub fn with_viewport_metrics(viewport: ViewportMetrics) -> Result<Self, Error> {
        Self::with_options(viewport, EngineOptions::default())
    }

    /// Create a native document with an explicit, immutable engine configuration.
    /// Backend selection is retained by this document; it never probes the environment.
    pub fn with_options(viewport: ViewportMetrics, options: EngineOptions) -> Result<Self, Error> {
        Self::with_font_collection_and_options(viewport, FontCollection::system(), options)
    }

    /// Create a document using the supplied font collection for text measurement and painting.
    pub fn with_font_collection(
        viewport: ViewportMetrics,
        font_collection: std::sync::Arc<FontCollection>,
    ) -> Result<Self, Error> {
        Self::with_font_collection_and_options(viewport, font_collection, EngineOptions::default())
    }

    /// Create a native document with application-supplied fonts and immutable options.
    pub fn with_font_collection_and_options(
        viewport: ViewportMetrics,
        font_collection: std::sync::Arc<FontCollection>,
        options: EngineOptions,
    ) -> Result<Self, Error> {
        let mut engine =
            Engine::new_with_font_collection_and_options(viewport, font_collection, options)?;
        let (document_element, body) = document_root(&mut engine)?;
        let document = Self {
            inner: Rc::new(DocumentInner {
                engine: Rc::new(RefCell::new(engine)),
                shares_engine: false,
                document_element,
                body,
                listeners: RefCell::default(),
                resource_provider: RefCell::new(None),
                clipboard: RefCell::default(),
                composition_target: Cell::new(None),
                keyboard_activation: Cell::new(None),
                keyboard_activation_generation: Cell::new(0),
                mac_keys: Cell::new(false),
                control_click: Cell::new(false),
                focus_heard: Cell::new(None),
                window_is_new: Cell::new(false),
                composition_generation: Cell::new(0),
                composition_step: Default::default(),
                modal_generation: Cell::new(0),
                animation_events: RefCell::default(),
                animation_frames: RefCell::default(),
                resize_observers: RefCell::default(),
                virtual_lists: Default::default(),
                intersection_observers: RefCell::default(),
                error_handlers: RefCell::default(),
                panic_policy: Cell::new(None),
                error_view: RefCell::new(None),
                media_query_listeners: RefCell::default(),
                view: Default::default(),
                active_clicks: RefCell::new(HashSet::new()),
                scripted_click: Cell::new(false),
                form_events: Default::default(),
                pointers: RefCell::default(),
                drag: RefCell::default(),
                search_cancel_press: Cell::new(None),
                selection_tasks: selection_tasks::SelectionTasks::default(),
                dialog_events: Default::default(),
                image_elements: Default::default(),
                video_elements: Default::default(),
                native_popups: Default::default(),
                transaction_depth: Cell::new(0),
                compositor: RefCell::new(None),
                style_preset: Cell::new(crate::StylePreset::NONE),
                scoped_styles: RefCell::default(),
                #[cfg(feature = "testing")]
                _counted: Default::default(),
                lifetimes: Default::default(),
                #[cfg(feature = "ffi-integration")]
                foreign_event_handler: RefCell::new(None),
            }),
        };
        document.set_local_time(crate::shell::local_seconds)?;
        document.install_css_image_loader()?;
        document.install_font_file_loader()?;
        Ok(document)
    }

    /// Return an owned copy of the document's immutable raster configuration.
    pub fn raster_configuration(&self) -> Result<RasterConfiguration, Error> {
        self.with_engine(Engine::raster_configuration)
    }

    /// Give the document the scroll bars of macOS: those that lie over the
    /// content, or those that always show. `track_jumps` is whether a press on
    /// the track brings the thumb there. An app on a Mac calls it with what its
    /// user chose.
    #[doc(hidden)]
    pub fn set_mac_scroll_bars(&self, overlay: bool, track_jumps: bool) -> Result<(), Error> {
        self.with_engine_mut(|engine| {
            engine.set_scroll_bar_look(if overlay {
                div_dom::ScrollBarLook::MacOverlay
            } else {
                div_dom::ScrollBarLook::MacClassic
            });
            engine.set_scroll_bar_track_jumps(track_jumps);
            Ok(())
        })
    }

    /// Integration boundary for another native language facade over this engine.
    /// The shared cell remains confined to its owning thread. Callers must release
    /// every borrow before dispatching input or invoking application callbacks.
    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    ///
    /// The document gets the engine's `html` and `body`, made here unless
    /// another document over the same engine made them.
    pub fn from_shared_engine(engine: Rc<RefCell<Engine>>) -> Result<Self, Error> {
        let (document_element, body) = {
            let mut engine = engine
                .try_borrow_mut()
                .map_err(|_| Error::ReentrantMutation)?;
            document_root(&mut engine)?
        };
        let document = Self {
            inner: Rc::new(DocumentInner {
                engine,
                shares_engine: true,
                document_element,
                body,
                listeners: RefCell::default(),
                resource_provider: RefCell::new(None),
                clipboard: RefCell::default(),
                composition_target: Cell::new(None),
                keyboard_activation: Cell::new(None),
                keyboard_activation_generation: Cell::new(0),
                mac_keys: Cell::new(false),
                control_click: Cell::new(false),
                focus_heard: Cell::new(None),
                window_is_new: Cell::new(false),
                composition_generation: Cell::new(0),
                composition_step: Default::default(),
                modal_generation: Cell::new(0),
                animation_events: RefCell::default(),
                animation_frames: RefCell::default(),
                resize_observers: RefCell::default(),
                virtual_lists: Default::default(),
                intersection_observers: RefCell::default(),
                error_handlers: RefCell::default(),
                panic_policy: Cell::new(None),
                error_view: RefCell::new(None),
                media_query_listeners: RefCell::default(),
                view: Default::default(),
                active_clicks: RefCell::new(HashSet::new()),
                scripted_click: Cell::new(false),
                form_events: Default::default(),
                pointers: RefCell::default(),
                drag: RefCell::default(),
                search_cancel_press: Cell::new(None),
                selection_tasks: selection_tasks::SelectionTasks::default(),
                dialog_events: Default::default(),
                image_elements: Default::default(),
                video_elements: Default::default(),
                native_popups: Default::default(),
                transaction_depth: Cell::new(0),
                compositor: RefCell::new(None),
                style_preset: Cell::new(crate::StylePreset::NONE),
                scoped_styles: RefCell::default(),
                #[cfg(feature = "testing")]
                _counted: Default::default(),
                lifetimes: Default::default(),
                foreign_event_handler: RefCell::new(None),
            }),
        };
        document.set_local_time(crate::shell::local_seconds)?;
        document.install_css_image_loader()?;
        document.install_font_file_loader()?;
        Ok(document)
    }

    /// Install a native facade's listener bridge. The handler runs without
    /// document, engine, or listener-list borrows and must not retain the event.
    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn set_foreign_event_handler(&self, handler: Rc<ForeignEventHandler>) -> Result<(), Error> {
        let previous = {
            self.inner
                .foreign_event_handler
                .try_borrow_mut()
                .map_err(|_| Error::ReentrantMutation)?
                .replace(handler)
        };
        drop(previous);
        Ok(())
    }

    /// Apply a native facade's validated editing command through the same
    /// state and event path as `Element::edit_text` and keyboard defaults.
    /// Callers must release every engine and facade borrow before calling.
    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn edit_control_for_native_facade(
        &self,
        target: NodeHandle,
        command: EditCommand,
    ) -> Result<(), Error> {
        self.edit_control(target, command)
    }

    /// Share native focus state, composition cancellation and event delivery
    /// with another language facade. No engine borrow may be held by the caller.
    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn focus_element_for_native_facade(&self, target: NodeHandle) -> Result<(), Error> {
        Element::from_handle(self.clone(), target).focus()
    }

    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn blur_element_for_native_facade(&self, target: NodeHandle) -> Result<(), Error> {
        self.blur_element(target)
    }

    /// Route a facade's explicit focusin/focusout notification through the
    /// shared listener pipeline. This does not change the focused element.
    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn dispatch_focus_notification_for_native_facade(
        &self,
        target: NodeHandle,
        entering: bool,
    ) -> Result<Event, Error> {
        self.with_engine(|engine| target.downgrade().upgrade(engine))??;
        let event = Event::focus(if entering { "focusin" } else { "focusout" }, None);
        self.dispatch_to(target, &event)?;
        Ok(event)
    }

    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn focus_accessibility_element_for_native_facade(
        &self,
        target: NodeHandle,
    ) -> Result<(), Error> {
        self.change_focus(Some(target), FocusOrigin::Accessibility)
    }

    /// The engine handles of the document's `html` and `body`, in that
    /// order, for a native facade's handle table.
    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn document_root_for_native_facade(&self) -> (NodeHandle, NodeHandle) {
        (self.inner.document_element, self.inner.body)
    }

    /// Refuse, as [`Element::set_text`] does, replacing `target`'s children
    /// with text where that would remove `body` or `html`.
    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn validate_text_replacement_for_native_facade(
        &self,
        target: NodeHandle,
    ) -> Result<(), Error> {
        self.validate_text_replacement(target)
    }

    /// Refuse, as [`Element::remove`] does, removing the document's `html`
    /// or `body`.
    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn validate_removal_for_native_facade(&self, target: NodeHandle) -> Result<(), Error> {
        self.validate_document_root_move(target)
    }

    /// Refuse, as [`Element::remove_all_children`] does, removing `target`'s
    /// children when one of them is the document's `html` or `body`.
    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn validate_children_removal_for_native_facade(
        &self,
        target: NodeHandle,
    ) -> Result<(), Error> {
        let children = self.with_engine(|engine| engine.children(target))??;
        for child in children {
            self.validate_document_root_move(child)?;
        }
        Ok(())
    }

    /// Refuse, as [`Element::clone_subtree`] does, copying the document's
    /// `html`, `body` or viewport.
    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn validate_clone_for_native_facade(&self, target: NodeHandle) -> Result<(), Error> {
        self.validate_clone(target)
    }

    /// The node a native facade's scroll call on `handle` acts on, as for
    /// [`Element`]'s scroll methods: the viewport for the document element.
    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn scroll_node_for_native_facade(&self, handle: NodeHandle) -> Result<NodeHandle, Error> {
        self.scroll_node(handle)
    }

    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn set_modal_root_for_native_facade(&self, root: Option<NodeHandle>) -> Result<(), Error> {
        self.set_modal_root_handle(root)
    }

    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn focus_pointer_element_for_native_facade(&self, target: NodeHandle) -> Result<(), Error> {
        self.focus_from(target, FocusOrigin::Pointer)
    }

    /// The focus after a press on a scroll bar of `target`: most of them leave
    /// it where it is.
    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn press_scroll_bar_for_native_facade(
        &self,
        target: NodeHandle,
        (x, y): (f32, f32),
    ) -> Result<(), Error> {
        self.press_focus(target, x, y)
    }

    /// Deliver one bounded native selection/scroll task turn on the owning thread.
    /// Callbacks run after all engine/listener/task borrows are released. Callback
    /// mutations may leave tasks for a later turn; recursive pumping does no work.
    ///
    /// The turn ends with the `<dialog>` events queued before it: `toggle`
    /// and `close` ([`Element::show_modal`] and its siblings), the `load`
    /// and `error` events of `<img>`, and those of [`<video>`](crate::video).
    pub fn dispatch_pending_events(&self) -> Result<(), Error> {
        self.queue_page_selection_change()?;
        self.inner.selection_tasks.dispatch(self)?;
        self.dispatch_dialog_events()?;
        self.dispatch_image_events()?;
        self.dispatch_video_events()?;
        self.deliver_intersection_records();
        self.start_image_loads()?;
        self.start_video_posters()
    }
    /// Return whether the document has events waiting for a later dispatch turn.
    pub fn has_pending_events(&self) -> Result<bool, Error> {
        Ok(self.inner.selection_tasks.is_pending()?
            || self.with_engine(Engine::page_selection_changed)?
            || self.inner.dialog_events.is_pending()?
            || self.inner.image_elements.is_pending()
            || self
                .inner
                .video_elements
                .is_pending(self.visibility_state())
            || self.inner.intersection_observers.borrow().has_records()
            || self.with_engine(Engine::has_pending_scroll_events)?)
    }
    fn control_selection_snapshot(
        engine: &Engine,
        target: NodeHandle,
    ) -> Result<Option<(String, usize, usize, crate::SelectionDirection)>, div_engine::EngineError>
    {
        Ok(engine
            .control_state(target)?
            .filter(|state| {
                matches!(
                    state.role,
                    FormControlRole::TextInput | FormControlRole::TextArea
                )
            })
            .map(|state| {
                let (start, end) = state.selection();
                (state.value.clone(), start, end, state.selection_direction())
            }))
    }
    pub(crate) fn mutate_control<T>(
        &self,
        target: NodeHandle,
        request_select: bool,
        mutation: impl FnOnce(&mut Engine) -> Result<T, div_engine::EngineError>,
    ) -> Result<T, Error> {
        let (before, result, after) = self.with_engine_mut(|engine| {
            let before = Self::control_selection_snapshot(engine, target)?;
            let result = mutation(engine)?;
            let after = Self::control_selection_snapshot(engine, target)?;
            Ok((before, result, after))
        })?;
        if let (Some(before), Some(after)) = (before, after) {
            self.inner.selection_tasks.schedule(
                target,
                before.0 != after.0,
                (before.1, before.2, before.3) != (after.1, after.2, after.3),
                request_select,
            )?;
        }
        Ok(result)
    }
    pub(crate) fn set_control_value(&self, target: NodeHandle, value: &str) -> Result<(), Error> {
        self.mutate_control(target, false, |engine| {
            if engine.is_drop_down(target) || engine.is_list_box(target) {
                return engine.choose_option_value(target, value);
            }
            engine.set_control_value(target, value)
        })
    }
    /// Give a control the value of a state that its own events write.
    pub(crate) fn follow_control_value(
        &self,
        target: NodeHandle,
        value: &str,
    ) -> Result<(), Error> {
        self.mutate_control(target, false, |engine| {
            if engine.is_drop_down(target) || engine.is_list_box(target) {
                return engine.choose_option_value(target, value);
            }
            engine.follow_control_value(target, value)
        })
    }
    pub(crate) fn set_selection(
        &self,
        target: NodeHandle,
        anchor: usize,
        focus: usize,
    ) -> Result<(), Error> {
        self.mutate_control(target, true, |engine| {
            engine.set_selection(target, anchor, focus)
        })
    }
    pub(crate) fn set_selection_range(
        &self,
        target: NodeHandle,
        start: usize,
        end: usize,
        direction: crate::SelectionDirection,
    ) -> Result<(), Error> {
        self.mutate_control(target, true, |engine| {
            engine.set_selection_range(target, start, end, direction)
        })
    }
    pub(crate) fn replace_control_range(
        &self,
        target: NodeHandle,
        replacement: &str,
        start: usize,
        end: usize,
        mode: crate::RangeSelectionMode,
    ) -> Result<(), Error> {
        self.mutate_control(target, true, |engine| {
            engine.replace_control_range(target, replacement, start, end, mode)
        })
    }
    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn set_control_value_for_native_facade(
        &self,
        target: NodeHandle,
        value: &str,
    ) -> Result<(), Error> {
        self.set_control_value(target, value)
    }
    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn set_selection_for_native_facade(
        &self,
        target: NodeHandle,
        anchor: usize,
        focus: usize,
    ) -> Result<(), Error> {
        self.set_selection(target, anchor, focus)
    }
    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn set_selection_range_for_native_facade(
        &self,
        target: NodeHandle,
        start: usize,
        end: usize,
        direction: crate::SelectionDirection,
    ) -> Result<(), Error> {
        self.set_selection_range(target, start, end, direction)
    }
    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn replace_control_range_for_native_facade(
        &self,
        target: NodeHandle,
        replacement: &str,
        start: usize,
        end: usize,
        mode: crate::RangeSelectionMode,
    ) -> Result<(), Error> {
        self.replace_control_range(target, replacement, start, end, mode)
    }

    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn dispatch_selection_notification_for_native_facade(
        &self,
        target: NodeHandle,
        select: bool,
    ) -> Result<Event, Error> {
        self.with_engine(|engine| target.downgrade().upgrade(engine))??;
        let event = Event::keyboard(
            if select { "select" } else { "selectionchange" },
            0,
            None,
            Modifiers::NONE,
        );
        self.dispatch_to(target, &event)?;
        Ok(event)
    }

    pub(crate) fn set_element_attribute(
        &self,
        target: NodeHandle,
        name: &str,
        value: &str,
    ) -> Result<(), Error> {
        let popover = self.popover_state_before(target, name)?;
        let details = self.details_open_before(target, name)?;
        self.build_with_engine(|engine| {
            engine.set_attribute(target, name.to_owned(), value.to_owned())
        })?;
        self.follow_image_attribute(target, name, Some(value))?;
        if let Some(was_open) = details {
            self.details_attribute_changed(target, name, was_open)?;
        }
        self.settle_focus_after_attribute(name)?;
        match popover {
            Some(old) => self.popover_attribute_changed(target, old),
            None => Ok(()),
        }
    }

    /// The popover state before a change to the attribute `name`, when it
    /// is `popover`.
    fn popover_state_before(
        &self,
        target: NodeHandle,
        name: &str,
    ) -> Result<Option<div_engine::PopoverState>, Error> {
        if !name.eq_ignore_ascii_case("popover") {
            return Ok(None);
        }
        Ok(Some(
            self.with_engine(|engine| engine.popover_state(target))??,
        ))
    }

    pub(crate) fn remove_element_attribute(
        &self,
        target: NodeHandle,
        name: &str,
    ) -> Result<bool, Error> {
        let popover = self.popover_state_before(target, name)?;
        let details = self.details_open_before(target, name)?;
        let removed = self.with_engine_mut(|engine| engine.remove_attribute(target, name))?;
        if removed {
            self.follow_image_attribute(target, name, None)?;
            if let Some(was_open) = details {
                self.details_attribute_changed(target, name, was_open)?;
            }
            self.settle_focus_after_attribute(name)?;
            if let Some(old) = popover {
                self.popover_attribute_changed(target, old)?;
            }
        }
        Ok(removed)
    }

    /// Settle focus after a change to the attribute `name`. Engine mutation
    /// has ended before the shared focus/change callbacks. Reentrant
    /// callbacks may reenable or focus another live control.
    pub(crate) fn settle_focus_after_attribute(&self, name: &str) -> Result<(), Error> {
        if changes_focusability(name) {
            self.settle_focus_eligibility()?;
        }
        Ok(())
    }

    pub(crate) fn settle_focus_eligibility(&self) -> Result<(), Error> {
        if self.read_tree(|engine| engine.focused().is_none())? {
            return Ok(());
        }
        let invalid = self.with_engine(|engine| {
            engine
                .focused()
                .filter(|focused| !engine.can_focus(*focused).unwrap_or(false))
        })?;
        if let Some(focused) = invalid {
            self.blur_element(focused)?;
        }
        Ok(())
    }

    pub(crate) fn blur_subtree_before_move(&self, subtree: NodeHandle) -> Result<(), Error> {
        let focused = self.read_tree(|engine| {
            let Some(focused) = engine.focused() else {
                return Ok(None);
            };
            let mut current = Some(focused);
            while let Some(node) = current {
                if node == subtree {
                    return Ok(Some(focused));
                }
                current = engine.parent(node)?;
            }
            Ok::<_, div_engine::EngineError>(None)
        })??;
        if let Some(focused) = focused {
            // Chromium sends these callbacks before removing the old parent.
            // change_focus handles commit ordering, composition and reentry.
            self.blur_element(focused)?;
        }
        Ok(())
    }

    /// Append a text node that was just made.
    pub(crate) fn append_new_text(
        &self,
        parent: NodeHandle,
        text: NodeHandle,
    ) -> Result<(), Error> {
        if self.read_tree(|engine| engine.builds_a_tree(parent, text))? {
            self.build_with_engine(|engine| engine.append_child(parent, text))
        } else {
            self.with_engine_mut(|engine| engine.append_child(parent, text))
        }
    }

    pub(crate) fn append_element_child(
        &self,
        parent: NodeHandle,
        child: NodeHandle,
    ) -> Result<(), Error> {
        self.validate_document_root_move(child)?;
        self.read_tree(|engine| engine.validate_append_or_move_child(parent, child))??;
        self.blur_subtree_before_move(child)?;
        let from = self.read_tree(|engine| engine.parent(child))??;
        if self.read_tree(|engine| engine.builds_a_tree(parent, child))? {
            self.build_with_engine(|engine| engine.append_or_move_child(parent, child))?;
        } else {
            self.with_engine_mut(|engine| engine.append_or_move_child(parent, child))?;
        }
        self.follow_insertion(from, parent, child)?;
        self.settle_focus_eligibility()
    }

    pub(crate) fn insert_element_before(
        &self,
        parent: NodeHandle,
        child: NodeHandle,
        before: NodeHandle,
    ) -> Result<(), Error> {
        self.validate_document_root_move(child)?;
        self.with_engine(|engine| engine.validate_insert_before(parent, child, before))??;
        self.blur_subtree_before_move(child)?;
        let from = self.with_engine(|engine| engine.parent(child))??;
        self.with_engine_mut(|engine| engine.insert_before(parent, child, before))?;
        self.follow_insertion(from, parent, child)?;
        self.settle_focus_eligibility()
    }

    /// Do what an insertion means for the element itself: a `details` joins
    /// its group, and an `img` or `source` that came into a `picture`, or
    /// left one, chooses anew.
    pub(crate) fn follow_insertion(
        &self,
        from: Option<NodeHandle>,
        parent: NodeHandle,
        child: NodeHandle,
    ) -> Result<(), Error> {
        self.settle_details_groups(child)?;
        self.follow_picture_move(from, parent, child)
    }

    /// The part of [`Self::follow_insertion`] that a move with its state has
    /// too (`Element::move_before`).
    pub(crate) fn follow_picture_move(
        &self,
        from: Option<NodeHandle>,
        parent: NodeHandle,
        child: NodeHandle,
    ) -> Result<(), Error> {
        if let Some(from) = from.filter(|from| *from != parent) {
            self.follow_picture_child(from, child)?;
        }
        self.follow_picture_child(parent, child)
    }

    /// Put nodes in their places in `parent`, each before the node beside
    /// it or last. A child of `parent` keeps its state, as with
    /// [`Element::move_before`]; a node from elsewhere is inserted.
    pub(crate) fn place_nodes(
        &self,
        parent: NodeHandle,
        places: &[(NodeHandle, Option<NodeHandle>)],
    ) -> Result<(), Error> {
        for (node, _) in places {
            self.validate_document_root_move(*node)?;
        }
        if self.read_tree(|engine| engine.focused().is_some())? {
            for (node, _) in places {
                let from = self.read_tree(|engine| engine.parent(*node))??;
                if from.is_some_and(|from| from != parent) {
                    self.blur_subtree_before_move(*node)?;
                }
            }
        }
        let from = self.read_tree(|engine| {
            let parents = places.iter().map(|(node, _)| engine.parent(*node));
            parents.collect::<Result<Vec<_>, _>>()
        })??;
        let builds = |engine: &Engine| {
            let mut nodes = places.iter().map(|(node, _)| *node);
            nodes.all(|node| engine.builds_a_tree(parent, node))
        };
        let place = |engine: &mut Engine| engine.place_children(parent, places);
        if self.read_tree(builds)? {
            self.build_with_engine(place)?;
        } else {
            self.with_engine_mut(place)?;
        }
        for ((node, _), from) in places.iter().zip(from) {
            self.follow_insertion(from, parent, *node)?;
        }
        self.settle_focus_eligibility()
    }

    /// The `html` and `body` elements stay where the document put them for
    /// its whole life, so [`Document::document_element`] and
    /// [`Document::body`] always return attached elements: they cannot be
    /// moved, detached or removed.
    pub(crate) fn validate_document_root_move(&self, handle: NodeHandle) -> Result<(), Error> {
        if handle == self.inner.document_element || handle == self.inner.body {
            return Err(div_engine::EngineError::RootRemoval.into());
        }
        Ok(())
    }

    /// Whether `handle` is the viewport, which `Element::parent` does not
    /// return: `html` has no parent element.
    pub(crate) fn is_hidden_viewport(&self, handle: NodeHandle) -> bool {
        self.read_tree(|engine| engine.root())
            .is_ok_and(|root| handle == root)
    }

    /// The viewport, which an event's target can name, stands for the
    /// document: it takes no children, attributes, classes or style.
    pub(crate) fn refuse_viewport(&self, handle: NodeHandle) -> Result<(), Error> {
        if self.is_hidden_viewport(handle) {
            return Err(div_engine::EngineError::InvalidInput(
                "the viewport stands for the document and takes no children, attributes or style",
            )
            .into());
        }
        Ok(())
    }

    /// Replacing an element's children with text removes them, so the
    /// document element (whose child is `body`) and the viewport (whose
    /// child is `html`, and which an event's target can name) refuse it.
    pub(crate) fn validate_text_replacement(&self, handle: NodeHandle) -> Result<(), Error> {
        let root = self.with_engine(|engine| engine.root())?;
        if handle == self.inner.document_element || handle == root {
            return Err(div_engine::EngineError::RootRemoval.into());
        }
        Ok(())
    }

    /// The node whose scroll position `handle`'s scroll methods read and
    /// write. For the document element, which is the scrolling element
    /// (CSSOM View `document.scrollingElement`), that is the viewport.
    pub(crate) fn scroll_node(&self, handle: NodeHandle) -> Result<NodeHandle, Error> {
        if handle == self.inner.document_element {
            return self.with_engine(|engine| engine.root());
        }
        Ok(handle)
    }

    /// Whether `handle` is this document's `body` element.
    pub(crate) fn is_body(&self, handle: NodeHandle) -> bool {
        handle == self.inner.body
    }

    /// CSSOM View's `offsetParent` for `handle`, given the engine's answer,
    /// which is the viewport where the standard's is the body element.
    pub(crate) fn offset_parent_element(
        &self,
        handle: NodeHandle,
        parent: Option<NodeHandle>,
    ) -> Result<Option<NodeHandle>, Error> {
        let root = self.with_engine(|engine| engine.root())?;
        if parent != Some(root) {
            return Ok(parent);
        }
        if handle == self.inner.body || handle == self.inner.document_element {
            return Ok(None);
        }
        // CSSOM View's ancestor walk returns `body` only when it meets it: an
        // element under `html` but outside `body` has no offset parent.
        let inside_body = self.with_engine(|engine| {
            let mut node = engine.parent(handle)?;
            while let Some(ancestor) = node {
                if ancestor == self.inner.body {
                    return Ok(true);
                }
                node = engine.parent(ancestor)?;
            }
            Ok::<_, div_engine::EngineError>(false)
        })??;
        Ok(inside_body.then_some(self.inner.body))
    }

    /// `html`, `body` and the viewport refuse to be cloned: a copy would be a
    /// second `html` or `body`, which layout and paint would take for the
    /// document's own, and which `Element::create` refuses to make for the
    /// same reason.
    pub(crate) fn validate_clone(&self, handle: NodeHandle) -> Result<(), Error> {
        let root = self.with_engine(|engine| engine.root())?;
        if handle == self.inner.document_element || handle == self.inner.body || handle == root {
            return Err(div_engine::EngineError::InvalidInput(
                "the document's html and body cannot be cloned",
            )
            .into());
        }
        Ok(())
    }

    /// The element key events target when nothing has focus: the body
    /// (HTML Standard, "focused area of the document").
    fn unfocused_key_target(&self) -> Result<NodeHandle, Error> {
        let body = self.inner.body;
        self.with_engine(|engine| engine.focused().unwrap_or(body))
    }

    /// Take a node out of its parent for its caller to use again, so the end
    /// of the scope that built it does not remove it.
    pub(crate) fn detach_node(&self, target: NodeHandle) -> Result<(), Error> {
        self.validate_document_root_move(target)?;
        self.with_engine(|engine| engine.validate_detach(target))??;
        // Before the events: a listener may end that scope.
        self.note_detached(target);
        self.popup_owner_leaves(target)?;
        self.blur_subtree_before_move(target)?;
        let parent = self.with_engine(|engine| engine.parent(target))??;
        self.with_engine_mut(|engine| engine.detach(target))?;
        if let Some(parent) = parent {
            self.follow_picture_child(parent, target)?;
        }
        self.settle_focus_eligibility()
    }

    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn append_child_for_native_facade(
        &self,
        parent: NodeHandle,
        child: NodeHandle,
    ) -> Result<(), Error> {
        self.append_element_child(parent, child)
    }

    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn insert_before_for_native_facade(
        &self,
        parent: NodeHandle,
        child: NodeHandle,
        before: NodeHandle,
    ) -> Result<(), Error> {
        self.insert_element_before(parent, child, before)
    }

    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn detach_for_native_facade(&self, target: NodeHandle) -> Result<(), Error> {
        self.detach_node(target)
    }

    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn remove_attribute_for_native_facade(
        &self,
        target: NodeHandle,
        name: &str,
    ) -> Result<bool, Error> {
        self.remove_element_attribute(target, name)
    }

    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn set_attribute_for_native_facade(
        &self,
        target: NodeHandle,
        name: &str,
        value: &str,
    ) -> Result<(), Error> {
        self.set_element_attribute(target, name, value)
    }

    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn is_same_node_for_native_facade(
        &self,
        first: NodeHandle,
        other: &Document,
        second: NodeHandle,
    ) -> Result<bool, Error> {
        Element::from_handle(self.clone(), first)
            .is_same_node(&Element::from_handle(other.clone(), second))
    }

    /// The document's `body` element, inside [`Self::document_element`]. It
    /// is as tall as its content, not the viewport. The page's scroll
    /// offsets and sizes are [`Self::document_element`]'s, and the viewport's
    /// `scroll` event, and keys and pointers that bubble past `html`, reach
    /// [`Self::on`], not `body`'s listeners.
    pub fn body(&self) -> Element {
        Element::from_handle(self.clone(), self.inner.body)
    }

    /// Listen for `event_type` on the document itself, in the target and
    /// bubble phases, as `document.addEventListener` without options. The
    /// viewport stands for the document and the window: events that bubble
    /// from `html` reach it, and the document's own events (such as the
    /// viewport's `scroll`) are dispatched to it. The event's current target
    /// is then the viewport, an [`Element`] with no local name that stands
    /// for the document: read it, but do not append to it or style it.
    pub fn on<F>(&self, event_type: &str, callback: F) -> Result<ListenerHandle, Error>
    where
        F: Fn(&Event) + 'static,
    {
        self.viewport_target()?.on(event_type, callback)
    }

    /// Listen for `event_type` on the document in the capture and target
    /// phases, as `document.addEventListener` with `capture: true`.
    pub fn on_capture<F>(&self, event_type: &str, callback: F) -> Result<ListenerHandle, Error>
    where
        F: Fn(&Event) + 'static,
    {
        self.viewport_target()?.on_capture(event_type, callback)
    }

    /// Listen for `event_type` on the document with explicit options, as
    /// `document.addEventListener` with an options object.
    pub fn on_with<F>(
        &self,
        event_type: &str,
        options: ListenerOptions,
        callback: F,
    ) -> Result<ListenerHandle, Error>
    where
        F: Fn(&Event) + 'static,
    {
        self.viewport_target()?
            .on_with(event_type, options, callback)
    }

    /// The viewport as a listener target. It is not returned to callers as
    /// an element, except as an event's current target.
    pub(crate) fn viewport_target(&self) -> Result<Element, Error> {
        let root = self.with_engine(|engine| engine.root())?;
        Ok(Element::from_handle(self.clone(), root))
    }

    /// Return the document's `html` element (DOM `document.documentElement`),
    /// the viewport's only child. It is also the document's scrolling
    /// element (CSSOM View `document.scrollingElement`): its scroll offsets
    /// and scroll methods are the viewport's.
    pub fn document_element(&self) -> Element {
        Element::from_handle(self.clone(), self.inner.document_element)
    }

    /// Create a detached text node that can be attached through an element.
    pub fn create_text_node(&self, data: &str) -> Result<crate::TextNode, Error> {
        let handle = self.build_with_engine(|engine| engine.create_text(data))?;
        Ok(crate::TextNode::from_handle(self.clone(), handle))
    }

    /// Return the document's style preset.
    pub fn style_preset(&self) -> crate::StylePreset {
        self.inner.style_preset.get()
    }

    /// Set the document's starting style (RFC 0004). A document starts with
    /// [`StylePreset::NONE`](crate::StylePreset::NONE).
    /// [`StylePreset::BROWSER`](crate::StylePreset::BROWSER) adds the browser's
    /// user-agent style sheet for HTML elements. Its normal declarations rank
    /// below every author rule, element style and `style` attribute, and its
    /// `!important` declarations rank above them, including author
    /// `!important`. A preset's base sheets are author sheets that come before
    /// every adopted sheet, whenever those were adopted. Setting another
    /// preset restyles the document once; on error the previous preset stays.
    pub fn set_style_preset(&self, preset: crate::StylePreset) -> Result<(), Error> {
        if self.inner.style_preset.get() == preset {
            return Ok(());
        }
        self.apply_style_preset(preset)?;
        #[cfg(feature = "live-css")]
        crate::live_css::preset(self, preset.base);
        Ok(())
    }

    /// Set the preset, also when the document has it already.
    pub(crate) fn apply_style_preset(&self, preset: crate::StylePreset) -> Result<(), Error> {
        let mut sheets: Vec<&div_style::stylesheet::StyleSheet> = Vec::new();
        sheets.extend(preset.user_agent.sheet());
        #[cfg(feature = "live-css")]
        let newest: Vec<_> = preset
            .base
            .iter()
            .map(|sheet| crate::live_css::newest(sheet))
            .collect();
        #[cfg(feature = "live-css")]
        sheets.extend(
            preset
                .base
                .iter()
                .zip(&newest)
                .map(|(sheet, newest)| newest.as_deref().unwrap_or(sheet)),
        );
        #[cfg(not(feature = "live-css"))]
        sheets.extend(preset.base.iter().map(|sheet| &***sheet));
        self.inner
            .engine
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)?
            .set_base_style(&sheets, preset.user_agent == crate::UserAgentStyle::Browser)?;
        self.inner.style_preset.set(preset);
        Ok(())
    }

    /// Adopt a style sheet, as `document.adoptedStyleSheets` does: its rules
    /// apply to every element of the document, after the rules of the sheets
    /// adopted before it. `stylesheet!` makes the sheets this takes.
    pub fn adopt_stylesheet(
        &self,
        sheet: &div_style::stylesheet::StyleSheet,
    ) -> Result<div_engine::StyleSheetId, Error> {
        #[cfg(feature = "live-css")]
        let newest = crate::live_css::newest(sheet);
        #[cfg(feature = "live-css")]
        let (compiled, sheet) = (sheet, newest.as_deref().unwrap_or(sheet));
        let mut engine = self
            .inner
            .engine
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)?;
        let adopted = engine.adopt_style_sheet(sheet);
        let problems = engine.take_font_face_problems();
        drop(engine);
        for problem in problems {
            self.report_error(&problem);
        }
        #[cfg(feature = "live-css")]
        if let Ok(id) = &adopted {
            crate::live_css::adopted(self, compiled, *id);
        }
        Ok(adopted?)
    }

    /// Give an adopted style sheet other rules, in the same place.
    #[cfg(feature = "live-css")]
    pub(crate) fn replace_stylesheet(
        &self,
        id: div_engine::StyleSheetId,
        sheet: &div_style::stylesheet::StyleSheet,
    ) -> Result<(), Error> {
        let mut engine = self
            .inner
            .engine
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)?;
        let replaced = engine.replace_style_sheet(id, sheet);
        let problems = engine.take_font_face_problems();
        drop(engine);
        for problem in problems {
            self.report_error(&problem);
        }
        Ok(replaced?)
    }

    /// Remove an adopted style sheet. Its rules no longer apply.
    pub fn remove_stylesheet(&self, sheet: div_engine::StyleSheetId) -> Result<(), Error> {
        let mut engine = self
            .inner
            .engine
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)?;
        Ok(engine.remove_style_sheet(sheet)?)
    }

    /// Find the first attached element with this ID in document order.
    pub fn element_by_id(&self, id: &str) -> Result<Option<Element>, Error> {
        let handle = self.with_engine(|engine| engine.element_by_id(id))?;
        Ok(handle.map(|handle| Element::from_handle(self.clone(), handle)))
    }

    /// Find attached elements with a class token in document order.
    pub fn elements_with_class(&self, class: &str) -> Result<Vec<Element>, Error> {
        validate_class_token(class)?;
        let handles = self.with_engine(|engine| {
            let mut matches = Vec::new();
            let mut pending = vec![engine.root()];
            while let Some(handle) = pending.pop() {
                if engine
                    .attribute(handle, "class")?
                    .is_some_and(|classes| class_tokens(classes).any(|token| token == class))
                {
                    matches.push(handle);
                }
                pending.extend(engine.children(handle)?.into_iter().rev());
            }
            Ok::<_, div_engine::EngineError>(matches)
        })??;
        Ok(handles
            .into_iter()
            .map(|handle| Element::from_handle(self.clone(), handle))
            .collect())
    }

    /// Find attached authored elements of this native kind in document order.
    /// Some authored tag names share a kind, such as `div` and `main`.
    pub fn elements_of_kind(&self, kind: ElementTag) -> Result<Vec<Element>, Error> {
        let handles = self.with_engine(|engine| {
            let mut matches = Vec::new();
            let mut pending = vec![engine.root()];
            while let Some(handle) = pending.pop() {
                if engine.is_authored_element(handle)? && engine.element_tag(handle)? == kind {
                    matches.push(handle);
                }
                pending.extend(engine.children(handle)?.into_iter().rev());
            }
            Ok::<_, div_engine::EngineError>(matches)
        })??;
        Ok(handles
            .into_iter()
            .map(|handle| Element::from_handle(self.clone(), handle))
            .collect())
    }

    /// Run an operation with intermediate document updates deferred. This does not roll back
    /// changes if the operation returns an error.
    pub fn transaction<T>(
        &self,
        operation: impl FnOnce(&Document) -> Result<T, Error>,
    ) -> Result<T, Error> {
        struct DepthGuard<'a> {
            depth: &'a Cell<usize>,
        }
        impl Drop for DepthGuard<'_> {
            fn drop(&mut self) {
                self.depth.set(self.depth.get() - 1);
            }
        }

        self.inner
            .transaction_depth
            .set(self.inner.transaction_depth.get() + 1);
        let _guard = DepthGuard {
            depth: &self.inner.transaction_depth,
        };
        operation(self)
    }

    /// Set the viewport's logical size and scale, invalidating affected layout and media queries.
    pub fn set_viewport(&self, viewport: ViewportMetrics) -> Result<(), Error> {
        let previous = self.with_engine(|engine| engine.viewport())?;
        if previous != viewport {
            self.close_popups(crate::native_popup::Closing::Dismissed)?;
        }
        self.note_viewport_change(previous, viewport);
        self.with_engine_mut(|engine| engine.set_viewport(viewport))?;
        self.note_media_input_change();
        Ok(())
    }

    /// A media query input changed: a frame must run to report it to
    /// [`MediaQueryList::on_change`] listeners, even when no style reads it.
    fn note_media_input_change(&self) {
        if let Ok(mut listeners) = self.inner.media_query_listeners.try_borrow_mut() {
            listeners.note_input_change();
        }
    }

    /// Whether a media query input changed since the last frame while the
    /// document has media query lists, so the next frame may fire `change`
    /// events.
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    pub(crate) fn has_pending_media_query_report(&self) -> bool {
        self.inner
            .media_query_listeners
            .try_borrow()
            .is_ok_and(|listeners| listeners.report_pending())
    }

    /// Register the bytes and descriptor of an author font face. Returns a handle for later
    /// inspection or removal.
    pub fn register_font_face(
        &self,
        bytes: impl Into<std::sync::Arc<[u8]>>,
        descriptor: FontFaceDescriptor,
    ) -> Result<FontFaceHandle, Error> {
        self.with_engine_mut(|engine| engine.register_font_face(bytes.into(), descriptor))
    }

    /// Remove a registered font face from this document's font collection.
    pub fn unregister_font_face(&self, handle: FontFaceHandle) -> Result<(), Error> {
        self.with_engine_mut(|engine| engine.unregister_font_face(handle))
    }

    /// Inspect the descriptor and source information of a registered face.
    pub fn font_face_info(&self, handle: FontFaceHandle) -> Result<FontFaceInfo, Error> {
        Ok(self.with_engine(|engine| engine.font_face_info(handle))??)
    }

    /// Read statistics for the font collection used by this document.
    pub fn font_collection_stats(&self) -> Result<div_text::FontCollectionStats, Error> {
        self.with_engine(|engine| engine.font_collection().stats())
    }

    /// Register named palette overrides for color fonts, like a CSS `@font-palette-values` rule.
    pub fn register_font_palette_values(
        &self,
        descriptor: FontPaletteValuesDescriptor,
    ) -> Result<FontPaletteHandle, Error> {
        self.with_engine_mut(|engine| engine.register_font_palette_values(descriptor))
    }

    /// Remove a registered override for a named font palette.
    pub fn unregister_font_palette_values(&self, handle: FontPaletteHandle) -> Result<(), Error> {
        self.with_engine_mut(|engine| engine.unregister_font_palette_values(handle))
    }

    /// Register a UTF-8 Knuth-Liang pattern dictionary for a BCP47 locale.
    pub fn register_hyphenation_dictionary(
        &self,
        locale: &str,
        bytes: impl Into<std::sync::Arc<[u8]>>,
    ) -> Result<HyphenationDictionaryHandle, Error> {
        self.with_engine_mut(|engine| engine.register_hyphenation_dictionary(locale, bytes.into()))
    }

    /// Unregister the hyphenation dictionary identified by the given handle.
    pub fn unregister_hyphenation_dictionary(
        &self,
        handle: HyphenationDictionaryHandle,
    ) -> Result<(), Error> {
        self.with_engine_mut(|engine| engine.unregister_hyphenation_dictionary(handle))
    }

    /// Bring computed style and layout up to date with pending document changes.
    pub fn update_all(&self) -> Result<(), Error> {
        self.start_image_loads()?;
        self.start_video_posters()?;
        self.with_engine_mut(|engine| engine.update().map(|_| ()))?;
        if self.start_near_images()? {
            self.start_image_loads()?;
            self.with_engine_mut(|engine| engine.update().map(|_| ()))?;
        }
        self.dispatch_animation_events()
    }

    /// The whole accessibility tree, without taking it from the updates.
    #[cfg(feature = "testing")]
    pub(crate) fn accessibility_snapshot(
        &self,
    ) -> Result<Vec<(crate::AccessibilityNodeId, crate::AccessibilityNode)>, Error> {
        self.with_engine_mut(Engine::accessibility_snapshot)
    }

    /// Compute an accessibility tree update to send to a platform adapter.
    pub fn accessibility_update(&self) -> Result<AccessibilityTreeUpdate, Error> {
        self.with_field_menu_accessibility(self.with_engine_mut(Engine::accessibility_update)?)
    }

    /// Have a screen reader say `text`, which the page does not show, after
    /// what it is saying now: `document.ariaNotify()`.
    ///
    /// For what happened without a visible sign, such as "Copied". A message
    /// that is on the page is better in a live region (`role="status"`).
    ///
    /// The text stays at the end of what a screen reader can read in the
    /// window until the next message takes its place.
    pub fn aria_notify(&self, text: &str) -> Result<(), Error> {
        self.aria_notify_with(text, AriaNotifyPriority::Normal)
    }

    /// Have a screen reader say `text` in turn, or at once:
    /// `document.ariaNotify(text, { priority })`.
    pub fn aria_notify_with(&self, text: &str, priority: AriaNotifyPriority) -> Result<(), Error> {
        self.with_engine_mut(|engine| {
            engine.aria_notify(text, priority);
            Ok(())
        })
    }

    /// Read the setting used to evaluate the `prefers-reduced-motion` media feature.
    pub fn prefers_reduced_motion(&self) -> Result<bool, Error> {
        self.with_engine(Engine::prefers_reduced_motion)
    }

    /// Change the setting used to evaluate `prefers-reduced-motion` and invalidate dependent
    /// media queries.
    pub fn set_prefers_reduced_motion(&self, reduced: bool) -> Result<(), Error> {
        self.with_engine_mut(|engine| {
            engine.set_prefers_reduced_motion(reduced);
            Ok(())
        })?;
        self.note_media_input_change();
        Ok(())
    }

    /// The user's own colours, while they replace the page's.
    pub fn forced_colors(&self) -> Result<Option<ForcedColors>, Error> {
        self.with_engine(Engine::forced_colors)
    }

    /// Show the page in the user's own colours, or in its own again:
    /// `forced-colors: active`. An app follows Windows' contrast themes by
    /// itself, and the next change of the system's settings takes the place of
    /// what is set here; this is for a test or a preview.
    ///
    /// Every system colour becomes one of `colors`, an author's colours give
    /// way to them unless `forced-color-adjust` is `none`, shadows and
    /// gradients go, and `prefers-contrast` and `prefers-color-scheme` follow
    /// `colors`.
    pub fn set_forced_colors(&self, colors: Option<ForcedColors>) -> Result<(), Error> {
        self.with_engine_mut(|engine| {
            engine.set_forced_colors(colors);
            Ok(())
        })?;
        self.force_popup_colors(colors)?;
        self.note_media_input_change();
        Ok(())
    }

    /// Set the contrast `prefers-contrast` media queries see. While the
    /// user's own colours are in use it follows from them.
    pub fn set_prefers_contrast(&self, contrast: ContrastPreference) -> Result<(), Error> {
        self.with_engine_mut(|engine| {
            engine.set_prefers_contrast(contrast);
            Ok(())
        })?;
        self.note_media_input_change();
        Ok(())
    }

    /// Set what `prefers-reduced-transparency` media queries see.
    pub fn set_prefers_reduced_transparency(&self, reduced: bool) -> Result<(), Error> {
        self.with_engine_mut(|engine| {
            engine.set_prefers_reduced_transparency(reduced);
            Ok(())
        })?;
        self.note_media_input_change();
        Ok(())
    }

    /// The color scheme `prefers-color-scheme` media queries see.
    pub fn color_scheme(&self) -> Result<ColorScheme, Error> {
        self.with_engine(Engine::color_scheme)
    }

    /// Set the color scheme `prefers-color-scheme` media queries see. The
    /// default is light. Rules it switches on or off apply at the next
    /// update, and so do the colors of elements whose `color-scheme` is
    /// `light dark`.
    pub fn set_color_scheme(&self, scheme: ColorScheme) -> Result<(), Error> {
        self.with_engine_mut(|engine| {
            engine.set_color_scheme(scheme);
            Ok(())
        })?;
        self.note_media_input_change();
        Ok(())
    }

    /// Report a desktop mouse to the native theme and media queries (the default),
    /// or report no pointing device. Injected pointer events still work.
    pub fn set_mouse_available(&self, available: bool) -> Result<(), Error> {
        self.with_engine_mut(|engine| {
            engine.set_mouse_available(available);
            Ok(())
        })?;
        self.note_media_input_change();
        Ok(())
    }

    /// `window.matchMedia(query)`: a new list that reports whether `query`
    /// matches this document. Text that is not a valid media query list
    /// becomes `not all`, which never matches, as in Chromium.
    ///
    /// Reading [`MediaQueryList::matches`] moves the list's cached result:
    /// after a color scheme change, a read before the next frame means no
    /// change event for that list, as in Chromium.
    pub fn match_media(&self, query: &str) -> Result<MediaQueryList, Error> {
        let (id, media) = self.with_engine_mut(|engine| {
            let id = engine.match_media(query);
            Ok((id, engine.media_query_list_media(id)?.to_owned()))
        })?;
        Ok(MediaQueryList::new(self, id, media))
    }

    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn perform_accessibility_action_for_native_facade(
        &self,
        target: NodeHandle,
        action: AccessibilityAction,
    ) -> Result<(), Error> {
        self.perform_accessibility_action(target, action)
    }

    pub(crate) fn perform_accessibility_action(
        &self,
        target: NodeHandle,
        action: AccessibilityAction,
    ) -> Result<(), Error> {
        if self.with_engine(|engine| engine.is_scroll_button(target))?? {
            self.with_engine_mut(|engine| engine.update().map(|_| ()))?;
        }
        match action {
            AccessibilityAction::Focus => {
                return self.change_focus(Some(target), FocusOrigin::Accessibility);
            }
            AccessibilityAction::Blur => return self.blur_element(target),
            _ => {}
        }
        if action == AccessibilityAction::Click {
            return self.press_for_accessibility(target);
        }
        if self.act_through_events(target, &action)? {
            return Ok(());
        }
        // A `details` is not a control: it gets `toggle`, not `input`.
        if self.with_engine(|engine| engine.element_tag(target))?? == ElementTag::Details {
            match action {
                AccessibilityAction::Expand => {
                    return self.set_element_attribute(target, "open", "");
                }
                AccessibilityAction::Collapse => {
                    return self.remove_element_attribute(target, "open").map(drop);
                }
                _ => {}
            }
        }
        let previous_focus = self.with_engine(Engine::focused)?;
        let changes = self.with_engine_mut(|engine| {
            engine.perform_accessibility_action(target, action.clone())
        })?;
        let next_focus = self.with_engine(Engine::focused)?;
        if previous_focus != next_focus {
            self.dispatch_focus_change(previous_focus, next_focus)?;
        }
        if matches!(
            action,
            AccessibilityAction::Click
                | AccessibilityAction::Increment
                | AccessibilityAction::Decrement
                | AccessibilityAction::Expand
                | AccessibilityAction::Collapse
                | AccessibilityAction::SetValue(_)
                | AccessibilityAction::ReplaceSelectedText(_)
        ) {
            for changed in changes.changed {
                self.dispatch_to(changed, &Event::keyboard("input", 0, None, Modifiers::NONE))?;
                self.dispatch_user_change(changed, Modifiers::NONE)?;
            }
        }
        Ok(())
    }

    /// Starts or stops measuring the engine's update phases (off by
    /// default). For measuring frame costs; not stable API.
    #[doc(hidden)]
    pub fn set_phase_timing(&self, on: bool) -> Result<(), Error> {
        self.with_engine_mut(|engine| {
            engine.set_phase_timing(on);
            Ok(())
        })
    }

    /// Time per engine update phase since the last call (style, layout,
    /// paint recording, scene), while phase timing is on. For measuring
    /// frame costs; not stable API.
    #[doc(hidden)]
    pub fn take_phase_times(&self) -> Result<crate::PhaseTimes, Error> {
        self.with_engine_mut(|engine| Ok(engine.take_phase_times()))
    }

    /// Layouts and paint recordings so far. For measuring frame costs; not
    /// stable API.
    #[doc(hidden)]
    pub fn update_counts(&self) -> Result<(u64, u64), Error> {
        self.with_engine_mut(|engine| {
            let stats = engine.stats();
            Ok((stats.layouts, stats.paints))
        })
    }

    /// Partially rastered frames, their tiles and their pixels so far, and
    /// the damaged physical area of the last render (`None`: all of it).
    /// For measuring frame costs; not stable API.
    #[doc(hidden)]
    pub fn raster_stats(&self) -> (u64, u64, u64, Option<u64>) {
        let compositor = self.inner.compositor.borrow();
        let Some(compositor) = compositor.as_ref() else {
            return (0, 0, 0, None);
        };
        let partial = compositor.partial_raster_stats();
        let damage = compositor.last_render_damage().map(|rects| {
            rects
                .iter()
                .map(|rect| u64::from(rect.width) * u64::from(rect.height))
                .sum()
        });
        (partial.frames, partial.tiles, partial.pixels, damage)
    }

    /// The physical rects the last render re-rastered (`None`: all). For
    /// measuring frame costs; not stable API.
    #[doc(hidden)]
    pub fn last_render_damage(&self) -> Option<Vec<(u32, u32, u32, u32)>> {
        let compositor = self.inner.compositor.borrow();
        compositor.as_ref()?.last_render_damage().map(|rects| {
            rects
                .iter()
                .map(|r| (r.x, r.y, r.width, r.height))
                .collect()
        })
    }

    /// The font instance cache's hits, misses and size. For measuring frame
    /// costs; not stable API.
    #[doc(hidden)]
    pub fn font_cache_stats(&self) -> Result<(u64, u64, usize), Error> {
        self.with_engine(|engine| {
            let stats = engine.font_collection().stats();
            (stats.cache_hits, stats.cache_misses, stats.cached_instances)
        })
    }

    /// Replays unchanged recordings from the previous frame, or records every
    /// frame anew. For tests of recording reuse, which is not on by default.
    #[cfg(feature = "testing")]
    #[doc(hidden)]
    pub fn set_recording_reuse(&self, reuse: bool) -> Result<(), Error> {
        let mode = if reuse {
            div_engine::RecordingReuseMode::On
        } else {
            div_engine::RecordingReuseMode::Off
        };
        self.with_engine_mut(|engine| {
            engine.set_recording_reuse_mode(mode);
            Ok(())
        })
    }

    /// The counts of recording reuse since the last call, as text. For
    /// measuring recording reuse, which is not on by default.
    #[cfg(feature = "testing")]
    #[doc(hidden)]
    pub fn take_recording_reuse_report(&self) -> Result<String, Error> {
        self.with_engine_mut(|engine| Ok(format!("{:?}", engine.take_recording_reuse_report())))
    }

    /// Render a frame into a software bitmap, including its size, stride and viewport.
    pub fn render_to_bitmap(&self) -> Result<Bitmap, Error> {
        let scene = self.with_engine_mut(|engine| engine.scene())?;
        self.dispatch_animation_events()?;
        #[cfg(feature = "async")]
        self.start_image_decodes()?;
        let frame = self
            .inner
            .compositor
            .borrow_mut()
            .get_or_insert_with(SoftwareCompositor::default)
            .render(&scene)?;
        let mut frame = frame;
        self.overlay_popups(&mut crate::native_popup::Pixels {
            bytes: &mut frame.pixels,
            width: frame.width,
            height: frame.height,
            stride: frame.stride,
            scale: frame.viewport.device_scale_factor(),
        })?;
        Ok(Bitmap {
            pixels: frame.pixels,
            width: frame.width,
            height: frame.height,
            stride: frame.stride,
            viewport: frame.viewport,
        })
    }

    /// Render the current frame again with a new compositor, which keeps
    /// nothing of earlier frames: what [`Document::render_to_bitmap`] must
    /// equal byte for byte. Not stable API: it exists for frame checks.
    #[doc(hidden)]
    pub fn render_fresh_to_bitmap(&self) -> Result<Bitmap, Error> {
        let scene = self.with_engine_mut(|engine| engine.scene())?;
        let mut frame = SoftwareCompositor::default().render(&scene)?;
        self.overlay_popups(&mut crate::native_popup::Pixels {
            bytes: &mut frame.pixels,
            width: frame.width,
            height: frame.height,
            stride: frame.stride,
            scale: frame.viewport.device_scale_factor(),
        })?;
        Ok(Bitmap {
            pixels: frame.pixels,
            width: frame.width,
            height: frame.height,
            stride: frame.stride,
            viewport: frame.viewport,
        })
    }

    /// Render a frame as encoded PNG bytes without writing to disk.
    pub fn render_to_png_buffer(&self) -> Result<Vec<u8>, Error> {
        if self.has_open_popup() {
            return self.render_popups_to_png();
        }
        let scene = self.with_engine_mut(|engine| engine.scene())?;
        self.dispatch_animation_events()?;
        Ok(SoftwareCompositor::default().render_png(&scene)?)
    }

    /// Render a PNG to `path`, replacing any existing contents. Rendering and I/O errors are
    /// returned.
    pub fn render_to_png(&self, path: impl AsRef<std::path::Path>) -> Result<(), Error> {
        std::fs::write(path, self.render_to_png_buffer()?)?;
        Ok(())
    }

    /// Return the element hit at a viewport-relative point in logical pixels, or `None` if there
    /// is no hit.
    pub fn hit_test(&self, x: f32, y: f32) -> Result<Option<Element>, Error> {
        let handle = self.with_engine_mut(|engine| engine.hit_test(x, y))?;
        Ok(handle.map(|handle| Element::from_handle(self.clone(), handle)))
    }

    /// Set the document's animation time in milliseconds and dispatch animation events.
    pub fn advance_time(&self, time_ms: f64) -> Result<(), Error> {
        self.with_engine_mut(|engine| engine.set_animation_time(time_ms))?;
        self.dispatch_animation_events()
    }

    /// Add a finite delta in milliseconds to the animation clock, then dispatch animation events.
    pub fn advance_time_by(&self, delta_ms: f64) -> Result<(), Error> {
        if !delta_ms.is_finite() {
            return Err(Error::InvalidArgument("animation delta must be finite"));
        }
        self.with_engine_mut(|engine| {
            let next = engine.animation_time() + delta_ms;
            engine.set_animation_time(next)
        })?;
        self.dispatch_animation_events()
    }

    /// Read the current document animation time in milliseconds.
    pub fn get_time(&self) -> Result<f64, Error> {
        self.with_engine(|engine| engine.animation_time())
    }

    /// Return whether animations or drag autoscroll currently need frames.
    pub fn is_animating(&self) -> Result<bool, Error> {
        // A drag at the edge of a scroller scrolls it a step each frame.
        let animates =
            self.with_engine(|engine| engine.is_animating() || engine.is_autoscrolling())?;
        Ok(animates || self.popup_is_animating())
    }

    /// Read the state of an animation by ID. Returns an error if the ID is unknown.
    pub fn animation_state(&self, animation: AnimationId) -> Result<AnimationState, Error> {
        self.with_engine(|engine| engine.animation_state(animation))?
            .map_err(Into::into)
    }

    /// Resolve and copy a scroll/view timeline's range, axis and percentage time.
    pub fn animation_timeline_snapshot(
        &self,
        animation: AnimationId,
    ) -> Result<Option<crate::AnimationTimelineSnapshot>, Error> {
        let snapshot =
            self.with_engine_mut(|engine| engine.animation_timeline_snapshot(animation))?;
        self.dispatch_animation_events()?;
        Ok(snapshot)
    }

    /// Copy authored browser endpoints and optional currently resolved named ranges.
    pub fn animation_attachment_snapshot(
        &self,
        animation: AnimationId,
    ) -> Result<Option<crate::AnimationAttachmentSnapshot>, Error> {
        let snapshot =
            self.with_engine_mut(|engine| engine.animation_attachment_snapshot(animation))?;
        self.dispatch_animation_events()?;
        Ok(snapshot)
    }

    /// Rebind an existing animation to a checked native clock source.
    /// Equivalent value bindings are an idle no-op; range, target and effect
    /// identity survive. The source Element borrow is copied during this call.
    pub fn set_animation_timeline_source(
        &self,
        animation: AnimationId,
        binding: crate::AnimationTimelineBinding<'_>,
    ) -> Result<(), Error> {
        let source = binding.checked_source(self)?;
        self.with_engine_mut(|engine| engine.set_animation_timeline_source(animation, source))?;
        self.dispatch_animation_events()
    }

    /// Replace the attachment range that maps the scroll or view timeline onto the animation.
    pub fn set_animation_attachment_range(
        &self,
        animation: AnimationId,
        range: div_style::AnimationAttachmentRange,
    ) -> Result<(), Error> {
        self.with_engine_mut(|engine| engine.set_animation_attachment_range(animation, range))?;
        self.dispatch_animation_events()
    }

    /// Seek a scroll- or view-timeline animation to the supplied progress and dispatch events.
    pub fn seek_animation_progress(
        &self,
        animation: AnimationId,
        percentage: f64,
    ) -> Result<(), Error> {
        self.with_engine_mut(|engine| engine.seek_animation_progress(animation, percentage))?;
        self.dispatch_animation_events()
    }

    /// Pause the animation at its current position and dispatch any resulting events.
    pub fn pause_animation(&self, animation: AnimationId) -> Result<(), Error> {
        self.with_engine_mut(|engine| engine.pause_animation(animation))?;
        self.dispatch_animation_events()
    }

    /// Start or resume the animation and dispatch any resulting events.
    pub fn play_animation(&self, animation: AnimationId) -> Result<(), Error> {
        self.with_engine_mut(|engine| engine.play_animation(animation))?;
        self.dispatch_animation_events()
    }

    /// Set an animation's current time and dispatch any resulting events.
    pub fn seek_animation(
        &self,
        animation: AnimationId,
        current_time_ms: f64,
    ) -> Result<(), Error> {
        self.with_engine_mut(|engine| engine.seek_animation(animation, current_time_ms))?;
        self.dispatch_animation_events()
    }

    /// Change the animation's playback rate and dispatch any resulting events.
    pub fn set_animation_playback_rate(
        &self,
        animation: AnimationId,
        playback_rate: f64,
    ) -> Result<(), Error> {
        self.with_engine_mut(|engine| {
            engine.set_animation_playback_rate(animation, playback_rate)
        })?;
        self.dispatch_animation_events()
    }

    /// Move the animation to its finished state and dispatch resulting events.
    pub fn finish_animation(&self, animation: AnimationId) -> Result<(), Error> {
        self.with_engine_mut(|engine| engine.finish_animation(animation))?;
        self.dispatch_animation_events()
    }

    /// Cancel the animation and dispatch resulting events.
    pub fn cancel_animation(&self, animation: AnimationId) -> Result<(), Error> {
        self.with_engine_mut(|engine| engine.cancel_animation(animation))?;
        self.dispatch_animation_events()
    }

    /// Cancel a smooth scroll by its animation ID.
    pub fn cancel_smooth_scroll(&self, animation: ScrollAnimationId) -> Result<(), Error> {
        self.with_engine_mut(|engine| engine.cancel_smooth_scroll(animation))
    }

    /// Take the animation events retained by this document, leaving the queue empty.
    ///
    /// These are the events of [`Element::animate`] and its siblings, which
    /// also reach listeners, so an app that listens does not need this. An
    /// app that polls has to do so regularly: only the newest 65,536 events
    /// are kept.
    pub fn drain_animation_events(&self) -> Result<Vec<AnimationEvent>, Error> {
        let mut events = self
            .inner
            .animation_events
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)?;
        Ok(events.take())
    }

    /// Run the steps of one frame at `time_ms`, in the order of HTML's
    /// "update the rendering": `resize` if the viewport's size changed, the
    /// pending scroll and selection events, the media query lists' `change`
    /// events
    /// ([`MediaQueryList::on_change`]), the animations and their events, the
    /// newest picture of each [`<video>`](crate::video) and the callbacks for
    /// it, the animation frame callbacks
    /// ([`request_animation_frame`](Self::request_animation_frame)), then
    /// style and layout, repeated with the resize observations
    /// ([`ResizeObserver`](crate::ResizeObserver)) while they change sizes,
    /// then the hover of a resting mouse where the content moved under it,
    /// and last the focus fixup: a focused element that can no longer take
    /// focus, because it stopped being rendered or became hidden, disabled
    /// or inert, is blurred, with `blur` and `focusout` and no related
    /// target. The intersection observations
    /// ([`IntersectionObserver`](crate::IntersectionObserver)) are measured
    /// last; their callbacks run in the next event turn. Painting follows, by
    /// the caller.
    pub fn begin_frame(&self, time_ms: f64) -> Result<(), Error> {
        self.run_frame(time_ms, false)
    }

    pub(crate) fn run_frame(&self, time_ms: f64, finite_only: bool) -> Result<(), Error> {
        self.with_engine_mut(|engine| engine.autoscroll_page_selection().map(|_| ()))?;
        self.run_resize_steps()?;
        self.dispatch_pending_events()?;
        self.inner
            .selection_tasks
            .dispatch_second_scroll_batch(self)?;
        crate::media_query_list::report_changes(self)?;
        self.with_engine_mut(|engine| {
            engine.set_between_frames(false);
            Ok(())
        })?;
        if finite_only {
            self.with_engine_mut(|engine| engine.set_preview_time(time_ms))?;
            self.dispatch_animation_events()?;
        } else {
            self.advance_time(time_ms)?;
        }
        self.repeat_spin(time_ms)?;
        self.advance_popups(time_ms)?;
        self.present_video_frames(time_ms)?;
        self.run_animation_frame_callbacks(time_ms, finite_only);
        self.scroll_virtual_lists();
        self.update_all()?;
        self.settle_virtual_lists();
        self.broadcast_resize_observations()?;
        if self.refresh_hover()? {
            self.update_all()?;
        }
        self.with_engine_mut(|engine| {
            engine.set_between_frames(true);
            Ok(())
        })?;
        self.settle_popups()?;
        // HTML's focus fixup. Pinned Chromium 147 blurs an element that
        // stopped being rendered after a forced layout and before the second
        // frame (`focus-fixup-v1`), so not when script reads layout. Focus
        // moves to the viewport and the sequential focus navigation starting
        // point stays where the element was.
        self.settle_focus_eligibility()?;
        self.update_intersection_observations(time_ms)?;
        #[cfg(feature = "async")]
        self.start_image_decodes()?;
        Ok(())
    }

    pub(crate) fn dispatch_animation_events(&self) -> Result<(), Error> {
        let events = self.with_engine_mut(|engine| Ok(engine.drain_animation_events()))?;
        for animation_event in &events {
            if !self.with_engine(|engine| engine.event_route(animation_event.target).is_ok())? {
                continue;
            }
            let event_type = match animation_event.kind {
                AnimationEventKind::Start => "animationstart",
                AnimationEventKind::Iteration => "animationiteration",
                AnimationEventKind::End => "animationend",
                AnimationEventKind::Cancel => "animationcancel",
            };
            self.dispatch_to(
                animation_event.target,
                &Event::keyboard(event_type, 0, None, Modifiers::NONE),
            )?;
        }
        self.inner
            .animation_events
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)?
            .extend(events);
        for event in self.with_engine_mut(|engine| Ok(engine.drain_css_animation_events()))? {
            if self.with_engine(|engine| engine.event_route(event.target).is_ok())? {
                self.dispatch_to(event.target, &Event::css_animation(&event))?;
            }
        }
        Ok(())
    }

    /// Dispatch a mouse input with the mouse's pointer, as
    /// [`Self::dispatch_pointer_input`] does: pointer events, then the
    /// compatibility mouse event, then the release's click.
    pub fn dispatch_mouse_event(
        &self,
        event_type: MouseEventType,
        x: f32,
        y: f32,
        button: MouseButton,
        modifiers: Modifiers,
    ) -> Result<(), Error> {
        let kind = match event_type {
            MouseEventType::Down => PointerInputKind::Down,
            MouseEventType::Up => PointerInputKind::Up,
            MouseEventType::Move => PointerInputKind::Move,
        };
        self.dispatch_pointer_input(
            PointerInput::mouse(kind, x, y)
                .with_button(button)
                .with_modifiers(modifiers),
        )
    }

    /// Dispatch an input of the mouse, or with `pointer_names` of the touch
    /// `pointer_id`, through [`Self::dispatch_pointer_input`].
    #[deprecated(note = "use `dispatch_pointer_input`, which names the pointer's type")]
    #[allow(clippy::too_many_arguments)]
    pub fn dispatch_pointer_event(
        &self,
        pointer_id: u64,
        event_type: PointerEventKind,
        x: f32,
        y: f32,
        button: MouseButton,
        modifiers: Modifiers,
        pointer_names: bool,
    ) -> Result<(), Error> {
        let kind = match event_type {
            PointerEventKind::Down => PointerInputKind::Down,
            PointerEventKind::Up => PointerInputKind::Up,
            PointerEventKind::Move => PointerInputKind::Move,
            PointerEventKind::Cancel => PointerInputKind::Cancel,
        };
        self.dispatch_pointer_input(legacy_pointer_input(
            pointer_id,
            kind,
            x,
            y,
            button,
            modifiers,
            pointer_names,
        )?)
    }

    /// The pointer left the window, through [`Self::dispatch_pointer_input`]
    /// with [`PointerInputKind::Leave`].
    #[deprecated(note = "use `dispatch_pointer_input` with `PointerInputKind::Leave`")]
    pub fn dispatch_pointer_leave(
        &self,
        pointer_id: u64,
        x: f32,
        y: f32,
        button: MouseButton,
        modifiers: Modifiers,
        pointer_names: bool,
    ) -> Result<(), Error> {
        self.dispatch_pointer_input(legacy_pointer_input(
            pointer_id,
            PointerInputKind::Leave,
            x,
            y,
            button,
            modifiers,
            pointer_names,
        )?)
    }

    /// Dispatch a key event using a native key code and optional text. Prefer
    /// [`Self::dispatch_key`] for named Rust keys.
    pub fn dispatch_key_event(
        &self,
        event_type: KeyEventType,
        key_code: i32,
        key_text: Option<&str>,
        modifiers: Modifiers,
    ) -> Result<(), Error> {
        let physical = crate::keyboard::PhysicalKey::on_us_keyboard(key_code, key_text);
        self.dispatch_native_key(
            event_type, key_code, key_text, None, modifiers, false, &physical,
        )
    }

    /// Dispatch `key` as the native adapter does: a `keydown` or `keyup`
    /// with the key's code and DOM name, and on keydown the text a `Char`
    /// or `Space` key types, through the same cancelable defaults as
    /// [`Self::dispatch_key_input`]. `repeat` marks a keydown the platform
    /// repeats while the key is held; it is ignored for keyup.
    ///
    /// A modifier key sets its own flag on keydown and clears it on keyup,
    /// so `modifiers` only names the other keys held down.
    pub fn dispatch_key(
        &self,
        event_type: KeyEventType,
        key: crate::Key,
        modifiers: Modifiers,
        repeat: bool,
    ) -> Result<(), Error> {
        let key = match key {
            crate::Key::Char(' ') => crate::Key::Space,
            key => key,
        };
        let key_text = key.dom_text();
        let text = key.typed_text();
        let modifiers = match key.modifier() {
            Some(own) if event_type == KeyEventType::Down => modifiers | own,
            Some(own) => modifiers.without(own),
            None => modifiers,
        };
        self.dispatch_native_key(
            event_type,
            key.event_code(),
            Some(&key_text),
            text.as_deref(),
            modifiers,
            repeat,
            &key.us_position(),
        )
    }

    /// Dispatch a logical key and its separately committed text through the
    /// same cancelable defaults as the native platform adapter. Key-up never
    /// commits text; control characters and control/meta shortcuts are filtered.
    pub fn dispatch_key_input(
        &self,
        event_type: KeyEventType,
        key_code: i32,
        key_text: Option<&str>,
        text: Option<&str>,
        modifiers: Modifiers,
    ) -> Result<(), Error> {
        let physical = crate::keyboard::PhysicalKey::on_us_keyboard(key_code, key_text);
        self.dispatch_native_key(
            event_type, key_code, key_text, text, modifiers, false, &physical,
        )
    }

    /// [`Self::dispatch_key_input`] with the platform's key repeat flag and
    /// physical key.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn dispatch_native_key(
        &self,
        event_type: KeyEventType,
        key_code: i32,
        key_text: Option<&str>,
        text: Option<&str>,
        modifiers: Modifiers,
        repeat: bool,
        physical: &crate::keyboard::PhysicalKey,
    ) -> Result<(), Error> {
        if crate::focus_keys::indicates_focus(event_type, modifiers) {
            self.with_engine_mut(|engine| {
                engine.note_keyboard_event();
                Ok(())
            })?;
        }
        if self.popup_key(event_type, key_code, key_text, modifiers)? {
            return Ok(());
        }
        let outcome = self.dispatch_key_event_default(
            event_type, key_code, key_text, modifiers, repeat, physical,
        )?;
        // A cancelled or handled keydown suppresses its keypress, as
        // Chromium suppresses the character event that follows it.
        if event_type != KeyEventType::Down || outcome != KeyDefault::Unhandled {
            return Ok(());
        }
        let committed = text.filter(|text| {
            !text.is_empty()
                && text.chars().all(|character| !character.is_control())
                && !modifiers.contains(Modifiers::CTRL)
                && !modifiers.contains(Modifiers::META)
        });
        let key = key_text.unwrap_or_default();
        let is_space = key_code == 32 || key == " ";
        let Some(char_code) = keypress_char_code(key_code, key, committed, is_space, modifiers)
        else {
            return Ok(());
        };
        let target = self.unfocused_key_target()?;
        let mut event =
            Event::keyboard("keypress", char_code, key_text, modifiers).with_physical_key(physical);
        event.repeat = repeat;
        self.dispatch_to(target, &event)?;
        if event.default_prevented() {
            return Ok(());
        }
        if self.native_control_keypress(target, char_code, committed)? {
            return Ok(());
        }
        // Enter breaks a line, clicks or submits a form (form_submission.rs).
        if char_code == 13 {
            return self.enter_key_default(target, key_code, key_text, modifiers);
        }
        // keypress's default action inserts the character, and on a space
        // that nothing consumed scrolls a page (`KeyboardEventManager::
        // DefaultSpaceEventHandler`): Shift pages back; Ctrl, Alt and Meta
        // do not scroll.
        if let Some(text) = committed {
            if self.date_field_text(target, text)? || self.select_text(target, text)? {
                return Ok(());
            }
            self.dispatch_text_input(text)?;
        }
        if is_space
            && !modifiers.contains(Modifiers::CTRL)
            && !modifiers.contains(Modifiers::META)
            && !modifiers.contains(Modifiers::ALT)
            && !self.space_keypress_consumed()?
        {
            let direction = if modifiers.contains(Modifiers::SHIFT) {
                ScrollButtonDirection::BlockStart
            } else {
                ScrollButtonDirection::BlockEnd
            };
            self.with_engine_mut(|engine| {
                engine.scroll_logical(direction, ScrollGranularity::Page)
            })?;
        }
        Ok(())
    }

    /// Whether the focused element handles a space keypress itself: text
    /// editing inserts it, and buttons, checkboxes, radios, selects and
    /// summaries handle it as their activation key.
    fn space_keypress_consumed(&self) -> Result<bool, Error> {
        let Some(focused) = self.with_engine(Engine::focused)? else {
            return Ok(false);
        };
        if self.is_editable_target(focused)?
            || self.focused_editing_host()?.is_some()
            || self.with_engine(|engine| engine.opens_details(focused))?
        {
            return Ok(true);
        }
        let role = self.with_engine(|engine| {
            engine
                .control_state(focused)
                .ok()
                .flatten()
                .map(|state| state.role)
        })?;
        Ok(matches!(
            role,
            Some(
                FormControlRole::Button
                    | FormControlRole::Checkbox
                    | FormControlRole::Radio
                    | FormControlRole::Select
            )
        ))
    }

    fn dispatch_key_event_default(
        &self,
        event_type: KeyEventType,
        key_code: i32,
        key_text: Option<&str>,
        modifiers: Modifiers,
        repeat: bool,
        physical: &crate::keyboard::PhysicalKey,
    ) -> Result<KeyDefault, Error> {
        // A committed character is text input, not an input notification.
        // The shared path emits beforeinput and then input only after an edit.
        if event_type == KeyEventType::Char {
            if let Some(text) = key_text.filter(|text| !text.is_empty()) {
                self.dispatch_text_input(text)?;
            }
            return Ok(KeyDefault::Unhandled);
        }
        // A drag takes the keyboard: Escape cancels it, and the page sees no
        // key until it ends, as under the system's drag loop.
        if self.drag_active() {
            let escape = key_code == 27 || key_text == Some("Escape");
            if event_type == KeyEventType::Down && escape {
                self.end_drag(true)?;
            }
            return Ok(KeyDefault::Handled);
        }
        let target = self.unfocused_key_target()?;
        // `key_text` is the DOM key name (`Key::dom_text`), which the Tab
        // and Enter checks below also read, so `key == "Escape"` covers a
        // caller that sends the name with key code 0.
        let key = key_text.unwrap_or_default();
        let is_space = key_code == 32 || key == " ";
        let release =
            (event_type == KeyEventType::Up && is_space).then(|| KeyboardActivationRelease {
                document: self.inner.clone(),
                activation: self.inner.keyboard_activation.get(),
            });
        let is_escape = key_code == 27 || key == "Escape";
        // A keydown other than Escape is a user activation (HTML's
        // activation-triggering input events).
        if event_type == KeyEventType::Down && !is_escape {
            self.inner.dialog_events.note_user_activation();
        }
        let mut event = Event::keyboard(event_type.name(), key_code, key_text, modifiers)
            .with_physical_key(physical);
        event.repeat = repeat && event_type == KeyEventType::Down;
        self.dispatch_to(target, &event)?;
        if let Some(release) = release {
            let armed = release.activation.map(|(node, _)| node);
            let was_armed = release.release();
            self.show_key_press()?;
            if !event.default_prevented()
                && was_armed
                && armed == Some(target)
                && self.target_is_live(target)?
                && self.with_engine(Engine::focused)? == Some(target)
                && self.with_engine(|engine| engine.can_focus(target))??
            {
                let clicked = self.with_engine(|engine| {
                    Ok::<_, div_engine::EngineError>(match engine.control_state(target)? {
                        Some(state) => match state.role {
                            FormControlRole::Button | FormControlRole::Checkbox => Some(target),
                            FormControlRole::Radio if !state.checked => Some(target),
                            _ => None,
                        },
                        None => engine.details_key_target(target)?,
                    })
                })??;
                if let Some(clicked) = clicked {
                    self.dispatch_keyboard_click(clicked, modifiers)?;
                }
            }
            return Ok(if event.default_prevented() {
                KeyDefault::Cancelled
            } else {
                KeyDefault::Unhandled
            });
        }
        // An access key runs after its keydown, even a cancelled one, as
        // pinned Windows Chromium 147 runs it (access_key.rs).
        if event_type == KeyEventType::Down && self.run_access_key(key_code, key, modifiers)? {
            return Ok(KeyDefault::Handled);
        }
        if event.default_prevented() {
            return Ok(KeyDefault::Cancelled);
        }
        if event_type == KeyEventType::Down && self.search_field_key(key)? {
            return Ok(KeyDefault::Handled);
        }
        if event_type == KeyEventType::Down && self.suggestions_key(key)? {
            return Ok(KeyDefault::Handled);
        }
        // The context menu key opens a menu on its release, and Shift+F10 on
        // its press, as pinned Windows Chromium 147 sends `contextmenu`
        // (tests/fidelity/fixtures/contextmenu-v1).
        let shift_only = modifiers.contains(Modifiers::SHIFT)
            && !modifiers.contains(Modifiers::CTRL)
            && !modifiers.contains(Modifiers::ALT)
            && !modifiers.contains(Modifiers::META);
        if (event_type == KeyEventType::Up && (key_code == 93 || key == "ContextMenu"))
            || (event_type == KeyEventType::Down && key_code == 121 && shift_only)
        {
            self.dispatch_keyboard_contextmenu(modifiers)?;
            return Ok(KeyDefault::Handled);
        }
        if event_type != KeyEventType::Down {
            return Ok(KeyDefault::Unhandled);
        }
        // An Escape that nothing cancelled is a close request for the
        // topmost modal dialog (RFC 0015 section 5).
        if is_escape && self.escape_close_request()? {
            return Ok(KeyDefault::Handled);
        }
        if (is_space || key_code == 13 || key.eq_ignore_ascii_case("enter"))
            && self.target_is_live(target)?
            && self.with_engine(|engine| engine.is_scroll_button(target))??
        {
            // Scroll buttons activate directly on keydown. They neither
            // synthesize click nor arm generic Button's Space-keyup action.
            self.inner.keyboard_activation.set(None);
            self.with_engine_mut(|engine| engine.update().map(|_| ()))?;
            if self.target_is_live(target)?
                && self.with_engine(Engine::focused)? == Some(target)
                && self.with_engine(|engine| engine.can_focus(target))??
            {
                let previous = self.with_engine(Engine::focused)?;
                self.with_engine_mut(|engine| engine.activate(target))?;
                let next = self.with_engine(Engine::focused)?;
                self.dispatch_focus_change(previous, next)?;
            }
            return Ok(KeyDefault::Handled);
        }
        if key_code == 9 || key.eq_ignore_ascii_case("tab") {
            if self.tab_in_date_field(target, !modifiers.contains(Modifiers::SHIFT))? {
                return Ok(KeyDefault::Handled);
            }
            return self
                .advance_focus(if modifiers.contains(Modifiers::SHIFT) {
                    -1
                } else {
                    1
                })
                .map(|_| KeyDefault::Handled);
        }
        if self.native_control_key(target, key_code, key, modifiers)? {
            return Ok(KeyDefault::Handled);
        }
        let (mut key_code, mut key, mut modifiers) = (key_code, key, modifiers);
        let mut in_text = true;
        match self.mac_key(target, key_code, key, modifiers)? {
            MacKey::Same => {}
            MacKey::Like(code, name, held) => (key_code, key, modifiers) = (code, name, held),
            MacKey::Do(action) => {
                if self.do_mac_action(target, action)? {
                    return Ok(KeyDefault::Handled);
                }
            }
            MacKey::Scroll => in_text = false,
        }
        if self.is_shortcut(modifiers) {
            let handled = |result: Result<(), Error>| result.map(|_| KeyDefault::Handled);
            match key.to_ascii_lowercase().as_str() {
                "a" => return handled(self.select_all()),
                "z" if modifiers.contains(Modifiers::SHIFT) => {
                    return handled(self.edit_focused(EditCommand::Redo))
                }
                "z" => return handled(self.edit_focused(EditCommand::Undo)),
                "y" if !self.inner.mac_keys.get() => {
                    return handled(self.edit_focused(EditCommand::Redo))
                }
                "c" => return handled(self.copy_selection(false)),
                "x" => return handled(self.copy_selection(true)),
                "v" => return handled(self.paste_clipboard()),
                _ => {}
            }
        }
        // The older keys of the clipboard (`window-events-v1` `edit_keys`).
        let older = |insert| {
            (key_code == 45 || key == "Insert") && insert
                || (key_code == 46 || key == "Delete") && !insert
        };
        if modifiers == Modifiers::CTRL && older(true) {
            return self.copy_selection(false).map(|_| KeyDefault::Handled);
        }
        if modifiers == Modifiers::SHIFT && older(true) {
            return self.paste_clipboard().map(|_| KeyDefault::Handled);
        }
        if modifiers == Modifiers::SHIFT && older(false) {
            return self.copy_selection(true).map(|_| KeyDefault::Handled);
        }
        if in_text && self.editing_host_key(key_code, key, modifiers)? {
            return Ok(KeyDefault::Handled);
        }
        if self.date_field_key(target, key_code, key, modifiers)? {
            return Ok(KeyDefault::Handled);
        }
        let adjustment = match (key_code, key.to_ascii_lowercase().as_str()) {
            (37 | 38, _) | (_, "arrowleft" | "arrowup") => Some(ControlAdjustment::Previous),
            (39 | 40, _) | (_, "arrowright" | "arrowdown") => Some(ControlAdjustment::Next),
            (33, _) | (_, "pageup") => Some(ControlAdjustment::PageBackward),
            (34, _) | (_, "pagedown") => Some(ControlAdjustment::PageForward),
            (36, _) | (_, "home") => Some(ControlAdjustment::Minimum),
            (35, _) | (_, "end") => Some(ControlAdjustment::Maximum),
            _ => None,
        };
        let role = self.with_engine(|engine| {
            engine
                .control_state(target)
                .ok()
                .flatten()
                .map(|state| state.role)
        })?;
        if role == Some(FormControlRole::Radio) {
            if let Some(adjustment) = adjustment {
                if matches!(
                    adjustment,
                    ControlAdjustment::Previous | ControlAdjustment::Next
                ) && !modifiers.contains(Modifiers::CTRL)
                    && !modifiers.contains(Modifiers::META)
                    && !modifiers.contains(Modifiers::ALT)
                {
                    let horizontal = matches!(key_code, 37 | 39)
                        || key.eq_ignore_ascii_case("ArrowLeft")
                        || key.eq_ignore_ascii_case("ArrowRight");
                    let next = self.with_engine(|engine| {
                        let reversed = horizontal
                            && engine.computed_style(target)?.direction
                                == div_style::Direction::Rtl;
                        let forward = matches!(adjustment, ControlAdjustment::Next) ^ reversed;
                        engine.radio_keyboard_target(target, forward)
                    })??;
                    // A radio with no other radio to move to leaves the key
                    // to scrolling, as Chromium 147 does (keyboard-scroll-v1
                    // `controls`).
                    if let Some(next) = next {
                        self.change_focus(Some(next), FocusOrigin::Keyboard)?;
                        self.dispatch_keyboard_click(next, modifiers)?;
                        return Ok(KeyDefault::Handled);
                    }
                }
            }
        }
        // With Alt, a select's arrows open its list.
        let opens = role == Some(FormControlRole::Select) && modifiers.contains(Modifiers::ALT);
        if matches!(role, Some(FormControlRole::Range | FormControlRole::Select)) && !opens {
            if let Some(adjustment) = adjustment {
                return self.adjust_focused(adjustment).map(|_| KeyDefault::Handled);
            }
        }
        // Text controls keep their caret keys: arrows, Home and End move the
        // caret and never scroll the page. Page Up and Page Down move the
        // caret of a text area that has another line, else they scroll
        // (keyboard-scroll-v1 `text_field` and `textarea`).
        let text_control = matches!(
            role,
            Some(FormControlRole::TextInput | FormControlRole::TextArea)
        );
        if text_control && in_text && self.text_key(target, key_code, key, modifiers)? {
            return Ok(KeyDefault::Handled);
        }
        if is_space {
            // First whether it still has the focus: a listener can have
            // removed it.
            if self.with_engine(Engine::focused)? == Some(target)
                && self.with_engine(|engine| engine.can_focus(target))??
                && (matches!(
                    role,
                    Some(
                        FormControlRole::Button
                            | FormControlRole::Checkbox
                            | FormControlRole::Radio
                    )
                ) || self
                    .with_engine(|engine| engine.details_key_target(target))??
                    .is_some())
            {
                let generation = self
                    .inner
                    .keyboard_activation_generation
                    .get()
                    .wrapping_add(1);
                self.inner.keyboard_activation_generation.set(generation);
                self.inner
                    .keyboard_activation
                    .set(Some((target, generation)));
                self.show_key_press()?;
            }
            return Ok(KeyDefault::Unhandled);
        }
        if self.extend_page_selection(key_code, key, modifiers)? {
            return Ok(KeyDefault::Handled);
        }
        // With the keys of macOS, Command and an arrow scroll to the end.
        let up = key_code == 38 || key == "ArrowUp";
        let (key_code, key, modifiers) = match (key_code == 40 || key == "ArrowDown", up) {
            (down, up) if down != up && self.scrolls_to_an_end(modifiers) => {
                let (code, name) = if up { (36, "Home") } else { (35, "End") };
                (code, name, Modifiers::NONE)
            }
            _ => (key_code, key, modifiers),
        };
        if let Some((direction, granularity)) = keyboard_scroll(key_code, key, modifiers) {
            if self.with_engine_mut(|engine| engine.scroll_logical(direction, granularity))? {
                return Ok(KeyDefault::Handled);
            }
        }
        Ok(KeyDefault::Unhandled)
    }

    /// Dispatch a `wheel` event in CSS pixels at a viewport point, then
    /// scroll as its default action. Deltas are the DOM's: positive scrolls
    /// right or down.
    pub fn dispatch_wheel_event(
        &self,
        x: f32,
        y: f32,
        delta_x: f32,
        delta_y: f32,
        modifiers: Modifiers,
    ) -> Result<(), Error> {
        self.dispatch_wheel_event_with_mode(
            x,
            y,
            delta_x,
            delta_y,
            WheelDeltaMode::Pixel,
            modifiers,
        )
    }

    /// [`Self::dispatch_wheel_event`] with deltas in `mode`'s unit.
    ///
    /// The default action follows Chromium 147 on Windows and Linux:
    /// - Ctrl+wheel zooms the page there instead of scrolling
    ///   (`WebMouseWheelEvent::GetPlatformSpecificDefaultEventAction`). Div
    ///   has no page zoom, so it does not scroll.
    /// - Shift+wheel with no horizontal delta scrolls horizontally by the
    ///   vertical delta (`MouseWheelEventQueue`). The event keeps its deltas.
    /// - Each scroller in the chain moves at most its client size, a line
    ///   is 40 pixels and a page is 87.5% of the smaller of the scroller and
    ///   the viewport ([`div_engine::Engine::scroll_wheel_by`]).
    pub fn dispatch_wheel_event_with_mode(
        &self,
        x: f32,
        y: f32,
        delta_x: f32,
        delta_y: f32,
        mode: WheelDeltaMode,
        modifiers: Modifiers,
    ) -> Result<(), Error> {
        if self.popup_wheel((x, y), (delta_x, delta_y), mode, modifiers)? {
            return Ok(());
        }
        let target = self.with_engine_mut(|engine| engine.hit_test(x, y))?;
        let Some(target) = target else {
            return Ok(());
        };
        let event = Event::wheel(x, y, delta_x, delta_y, mode, modifiers);
        self.dispatch_to(target, &event)?;
        if event.default_prevented() || modifiers.contains(Modifiers::CTRL) {
            return Ok(());
        }
        let (scroll_x, scroll_y) = if modifiers.contains(Modifiers::SHIFT) && delta_x == 0.0 {
            (delta_y as f64, 0.0)
        } else {
            (delta_x as f64, delta_y as f64)
        };
        let granularity = match mode {
            WheelDeltaMode::Pixel => div_engine::WheelGranularity::Pixel,
            WheelDeltaMode::Line => div_engine::WheelGranularity::Line,
            WheelDeltaMode::Page => div_engine::WheelGranularity::Page,
        };
        self.with_engine_mut(|engine| {
            engine.scroll_wheel_from_target_by(target, scroll_x, scroll_y, granularity)
        })?;
        Ok(())
    }

    /// Return the focused element, or `None` when no element has focus.
    pub fn focused_element(&self) -> Result<Option<Element>, Error> {
        let handle = self.with_engine(|engine| {
            engine
                .focused()
                .map(|node| engine.public_event_target(node))
        })?;
        Ok(handle.map(|handle| Element::from_handle(self.clone(), handle)))
    }

    /// Restrict focus to a subtree, or clear that restriction with `None`. A root from another
    /// document is an error.
    pub fn set_modal_root(&self, root: Option<&Element>) -> Result<(), Error> {
        if let Some(root) = root {
            if !Rc::ptr_eq(&self.inner, &root.document.inner) {
                return Err(div_engine::EngineError::WrongDocument.into());
            }
        }
        self.set_modal_root_handle(root.map(|root| root.handle))
    }

    fn set_modal_root_handle(&self, root: Option<NodeHandle>) -> Result<(), Error> {
        let previous = self.with_engine(Engine::modal_root)?;
        let next = self.with_engine_mut(|engine| engine.prepare_modal_focus(root))?;
        if previous != root {
            self.inner
                .modal_generation
                .set(self.inner.modal_generation.get().wrapping_add(1));
        }
        self.change_focus(next, FocusOrigin::Keyboard)
    }

    /// Move sequential focus forward (`1`) or backward (`-1`). Other directions are errors.
    pub fn advance_focus(&self, direction: i32) -> Result<(), Error> {
        if direction != -1 && direction != 1 {
            return Err(Error::InvalidArgument("focus direction must be -1 or 1"));
        }
        self.with_engine_mut(|engine| engine.update().map(|_| ()))?;
        let next = self.with_engine(|engine| engine.next_focus_target(direction))??;
        if let Some(next) = next {
            self.change_focus(Some(next), FocusOrigin::Keyboard)?;
            if direction < 0 {
                // Going backwards starts at a date field's last part.
                self.with_engine_mut(|engine| match engine.focused() {
                    Some(focused) => engine.enter_date_field(focused, true),
                    None => Ok(()),
                })?;
            }
            self.reveal_new_focus()?;
        }
        Ok(())
    }

    /// Scroll to the element that has the focus now, which a listener may
    /// have moved on.
    pub(crate) fn reveal_new_focus(&self) -> Result<(), Error> {
        self.with_engine_mut(|engine| match engine.focused() {
            Some(focused) => engine.reveal_new_focus(focused),
            None => Ok(()),
        })?;
        self.dispatch_animation_events()
    }

    pub(crate) fn target_is_live(&self, target: NodeHandle) -> Result<bool, Error> {
        self.with_engine(|engine| target.downgrade().upgrade(engine).is_ok())
    }

    pub(crate) fn is_editable_target(&self, target: NodeHandle) -> Result<bool, Error> {
        self.with_engine(|engine| engine.can_edit_text(target).unwrap_or(false))
    }

    /// Supply in-memory resources by source name. With [`crate::PanicPolicy::Report`],
    /// a provider panic is reported and that resource is treated as failed.
    pub fn set_resource_provider<F>(&self, callback: F) -> Result<(), Error>
    where
        F: Fn(&str) -> Option<Vec<u8>> + 'static,
    {
        self.with_engine_mut(|engine| {
            engine.retry_css_images();
            Ok(())
        })?;
        let previous = self
            .inner
            .resource_provider
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)?
            .replace(Rc::new(callback));
        drop(previous);
        let problems = self.with_engine_mut(|engine| {
            engine.retry_font_files()?;
            Ok(engine.take_font_face_problems())
        })?;
        for problem in problems {
            self.report_error(&problem);
        }
        Ok(())
    }

    /// Register encoded image bytes for elements to use in this document and return its resource
    /// handle.
    pub fn register_image_resource(
        &self,
        source: impl Into<String>,
        mime_type: impl Into<String>,
        sha256: impl Into<String>,
        bytes: impl Into<Vec<u8>>,
    ) -> Result<ImageResourceId, Error> {
        let source = source.into();
        let mime_type = mime_type.into();
        let sha256 = sha256.into();
        let bytes = bytes.into();
        self.with_engine_mut(|engine| {
            Ok(engine.register_image_resource(source, mime_type, sha256, bytes))
        })
    }

    /// Look up image bytes through the resource provider and register them. Returns `None` when
    /// the provider supplies no bytes.
    pub fn load_image_resource(
        &self,
        source: &str,
        mime_type: &str,
        sha256: &str,
    ) -> Result<Option<ImageResourceId>, Error> {
        match self.lookup_resource(source)? {
            crate::resource_provider::ResourceLookup::Provided(bytes) => self
                .register_image_resource(source, mime_type, sha256, bytes)
                .map(Some),
            _ => Ok(None),
        }
    }

    pub(crate) fn add_listener(
        &self,
        handle: NodeHandle,
        event_type: &str,
        listener: Listener,
    ) -> Result<crate::ListenerHandle, Error> {
        let callback = crate::error_boundary::bind_listener(self, listener.callback);
        self.add_bound_listener(handle, event_type, listener.options, callback)
    }

    /// Add a listener that [`bind_listener`](crate::error_boundary::bind_listener)
    /// has bound where it was written.
    pub(crate) fn add_bound_listener(
        &self,
        handle: NodeHandle,
        event_type: &str,
        options: crate::ListenerOptions,
        callback: EventCallback,
    ) -> Result<crate::ListenerHandle, Error> {
        let top_level = self.is_top_level_listener_target(handle)?;
        let id = self.add_registered_listener(
            handle,
            event_type,
            options.capture,
            options.once,
            options.resolved_passive(event_type, top_level),
            RegisteredCallback::Rust(callback),
        )?;
        Ok(crate::ListenerHandle {
            document: Rc::downgrade(&self.inner),
            id,
        })
    }

    /// Chromium 147's `EventTarget::IsTopLevelNode`: the window, the
    /// document, its element or its body. The viewport stands for the window
    /// and the document.
    fn is_top_level_listener_target(&self, handle: NodeHandle) -> Result<bool, Error> {
        if handle == self.inner.document_element || handle == self.inner.body {
            return Ok(true);
        }
        self.with_engine(|engine| handle == engine.root())
    }

    /// Remove the listener registered as `id`, if it is still registered.
    pub(crate) fn remove_listener(&self, id: u64) -> Result<(), Error> {
        let removed = self
            .inner
            .listeners
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)?
            .remove(id);
        if removed.is_some() {
            // The callback's captures can run Drop; release the list borrow first.
            drop(removed);
            return Ok(());
        }
        // A media query list's `change` listener. Its callback, and the list
        // when it was the last listener, drop after the registry's borrow.
        let removed = self
            .inner
            .media_query_listeners
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)?
            .remove(id);
        drop(removed);
        Ok(())
    }

    fn add_registered_listener(
        &self,
        handle: NodeHandle,
        event_type: &str,
        capture: bool,
        once: bool,
        passive: bool,
        callback: RegisteredCallback,
    ) -> Result<u64, Error> {
        self.with_engine(|engine| handle.downgrade().upgrade(engine))??;
        let event_type = owned_listener_event_key(event_type)?;
        self.inner
            .listeners
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)?
            .add(handle, event_type, || {
                Ok(RegisteredListener {
                    id: next_listener_id()?,
                    capture,
                    once,
                    passive,
                    callback,
                })
            })
    }

    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn add_foreign_listener_for_native_facade(
        &self,
        handle: NodeHandle,
        event_type: &str,
        capture: bool,
        handler: Rc<ForeignEventHandler>,
    ) -> Result<u64, Error> {
        // The C ABI is frozen for v0.2: its listeners keep their options.
        self.add_registered_listener(
            handle,
            event_type,
            capture,
            false,
            false,
            RegisteredCallback::Foreign(handler),
        )
    }

    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn is_listener_registered_for_native_facade(&self, id: u64) -> Result<bool, Error> {
        let map = self
            .inner
            .listeners
            .try_borrow()
            .map_err(|_| Error::ReentrantMutation)?;
        Ok(map.find(id).is_some())
    }

    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn is_foreign_listener_registered_for_native_facade(
        &self,
        id: u64,
        node: NodeHandle,
        event_type: &str,
        capture: bool,
    ) -> Result<bool, Error> {
        let map = self
            .inner
            .listeners
            .try_borrow()
            .map_err(|_| Error::ReentrantMutation)?;
        Ok(map.get(node, event_type).iter().any(|listener| {
            listener.id == id
                && listener.capture == capture
                && matches!(listener.callback, RegisteredCallback::Foreign(_))
        }))
    }

    /// Remove only foreign registrations without dropping their handlers. The
    /// facade retains the returned owners until its own ownership guards end.
    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn take_foreign_listeners_for_native_facade(
        &self,
        ids: &[u64],
    ) -> Result<Vec<Rc<ForeignEventHandler>>, Error> {
        let mut map = self
            .inner
            .listeners
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)?;
        let mut count = 0;
        for listener in ids.iter().filter_map(|id| map.find(*id)) {
            if !matches!(listener.callback, RegisteredCallback::Foreign(_)) {
                return Err(Error::InvalidArgument("registration is not foreign"));
            }
            count += 1;
        }
        let mut removed = Vec::new();
        removed
            .try_reserve(count)
            .map_err(|_| listener_allocation_error())?;
        for id in ids {
            if let Some(RegisteredListener {
                callback: RegisteredCallback::Foreign(handler),
                ..
            }) = map.remove(*id)
            {
                removed.push(handler);
            }
        }
        drop(map);
        Ok(removed)
    }

    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn remove_listener_for_native_facade(&self, id: u64) -> Result<bool, Error> {
        let removed = self.take_foreign_listeners_for_native_facade(&[id])?;
        Ok(!removed.is_empty())
    }

    pub(crate) fn remove_listeners(
        &self,
        handle: NodeHandle,
        event_type: &str,
    ) -> Result<(), Error> {
        let removed = self
            .inner
            .listeners
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)?
            .remove_type(handle, event_type);
        // Last application captures can run Drop; release every list borrow first.
        drop(removed);
        Ok(())
    }

    pub(crate) fn remove_node(&self, handle: NodeHandle) -> Result<(), Error> {
        self.remove_nodes(&[handle])
    }

    /// Take the focus out of each node that still exists, with its events.
    pub(crate) fn blur_nodes(&self, nodes: &[NodeHandle]) -> Result<(), Error> {
        for node in nodes {
            if self.target_is_live(*node)? {
                self.blur_subtree_before_move(*node)?;
            }
        }
        Ok(())
    }

    /// Remove and destroy several nodes. Nothing is removed when one of them
    /// is the document's `html` or `body`.
    pub(crate) fn remove_nodes(&self, nodes: &[NodeHandle]) -> Result<(), Error> {
        for node in nodes {
            self.validate_document_root_move(*node)?;
        }
        // `blur` and `focusout` come while they are still in the document.
        self.blur_nodes(nodes)?;
        // Their listeners can have removed some themselves.
        let mut live = Vec::with_capacity(nodes.len());
        for node in nodes {
            if self.target_is_live(*node)? {
                live.push(*node);
            }
        }
        let nodes = &live[..];
        let mut handles = Vec::new();
        for node in nodes {
            self.popup_owner_leaves(*node)?;
            handles.extend(self.subtree_handles(*node)?);
        }
        let mut map = self
            .inner
            .listeners
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)?;
        let mut removed = Vec::new();
        if map.has_any(&handles) {
            removed
                .try_reserve(handles.len())
                .map_err(|_| listener_allocation_error())?;
        }
        let pictures = self.pictures_with_sources(nodes)?;
        self.with_engine_mut(|engine| engine.remove_nodes(nodes))?;
        map.remove_nodes(&handles, &mut removed);
        drop(map);
        self.forget_removed_image_elements(&handles);
        self.forget_outputs(&handles);
        self.choose_in_pictures(&pictures)?;
        self.forget_reset_callbacks(&handles);
        drop(removed);
        Ok(())
    }

    pub(crate) fn with_engine<T>(&self, f: impl FnOnce(&Engine) -> T) -> Result<T, Error> {
        let engine = self
            .inner
            .engine
            .try_borrow()
            .map_err(|_| Error::ReentrantMutation)?;
        if engine.has_unplaced_styles() {
            drop(engine);
            self.with_engine_mut(|_| Ok(()))?;
            return self.with_engine(f);
        }
        Ok(f(&engine))
    }

    /// Read the tree or its attributes, but no style, layout or state. This
    /// leaves the styles of trees that are being built for later.
    pub(crate) fn read_tree<T>(&self, f: impl FnOnce(&Engine) -> T) -> Result<T, Error> {
        let engine = self
            .inner
            .engine
            .try_borrow()
            .map_err(|_| Error::ReentrantMutation)?;
        Ok(f(&engine))
    }

    /// An edit whose restyle can wait while its tree is outside the
    /// document. It reads no styles itself.
    pub(crate) fn build_with_engine<T>(
        &self,
        f: impl FnOnce(&mut Engine) -> Result<T, div_engine::EngineError>,
    ) -> Result<T, Error> {
        if self.inner.shares_engine {
            return self.with_engine_mut(f);
        }
        let mut engine = self
            .inner
            .engine
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)?;
        Ok(engine.build(f)?)
    }

    pub(crate) fn with_engine_mut<T>(
        &self,
        f: impl FnOnce(&mut Engine) -> Result<T, div_engine::EngineError>,
    ) -> Result<T, Error> {
        let mut engine = self
            .inner
            .engine
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)?;
        engine.settle_unplaced()?;
        Ok(f(&mut engine)?)
    }

    fn subtree_handles(&self, root: NodeHandle) -> Result<Vec<NodeHandle>, Error> {
        self.with_engine(|engine| engine.owned_subtree_handles(root))?
            .map_err(Into::into)
    }

    /// Dispatch an application event through the shared native listener route.
    /// Returns false when a cancelable event was prevented. Click uses native
    /// control activation; other raw events are notifications. Use the focused
    /// input, composition and pointer APIs for normalized platform defaults.
    /// Callbacks run without document or listener borrows. A distinct event may
    /// be dispatched recursively; redispatching the active event is rejected.
    pub fn dispatch_event(&self, target: &Element, event: &Event) -> Result<bool, Error> {
        if !Rc::ptr_eq(&self.inner, &target.document.inner) {
            return Err(div_engine::EngineError::WrongDocument.into());
        }
        if event.event_type.is_empty()
            || !event.mouse_x.is_finite()
            || !event.mouse_y.is_finite()
            || !event.delta_x.is_finite()
            || !event.delta_y.is_finite()
            || event.modifiers as u32 & !0x1f != 0
        {
            return Err(Error::InvalidArgument("invalid native event payload"));
        }
        if event.event_type == "click" {
            self.dispatch_click_event(target.handle, event)
        } else {
            self.dispatch_to(target.handle, event)?;
            Ok(!event.default_prevented())
        }
    }

    /// The existing C explicit event operation has legacy text/composition
    /// defaults. Keep those mutations in the retained Document after the same
    /// listener route, distinct from normalized focused input operations.
    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn dispatch_raw_event_for_native_facade(
        &self,
        target: NodeHandle,
        event: &Event,
        apply_default: bool,
    ) -> Result<(), Error> {
        self.dispatch_to(target, event)?;
        if apply_default && !event.default_prevented() {
            match event.event_type.as_str() {
                "textinput" => {
                    self.with_engine_mut(|engine| engine.insert_text(target, &event.key_text))?;
                }
                "compositionupdate" => {
                    self.with_engine_mut(|engine| {
                        engine.update_composition(target, &event.key_text)
                    })?;
                }
                "compositionend" if event.key_text.is_empty() => {
                    self.with_engine_mut(|engine| engine.cancel_composition(target))?;
                }
                "compositionend" => {
                    self.with_engine_mut(|engine| {
                        engine.commit_composition(target, &event.key_text)
                    })?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn dispatch_click_for_native_facade(
        &self,
        target: NodeHandle,
        event: &Event,
    ) -> Result<(), Error> {
        if event.event_type != "click" {
            return Err(Error::InvalidArgument(
                "native click requires a click event",
            ));
        }
        self.dispatch_click_event(target, event).map(|_| ())
    }

    pub(crate) fn dispatch_click_event(
        &self,
        target: NodeHandle,
        event: &Event,
    ) -> Result<bool, Error> {
        self.dispatch_click_with_policy(target, event, false)?;
        Ok(!event.default_prevented())
    }

    /// Run a click that comes from the app's code. The user has not changed
    /// the box it checks, which `:user-invalid` asks.
    pub(crate) fn as_scripted_click<T>(&self, click: impl FnOnce() -> T) -> T {
        let before = self.inner.scripted_click.replace(true);
        let result = click();
        self.inner.scripted_click.set(before);
        result
    }

    fn control_target_is_live(&self, target: NodeHandle) -> Result<bool, Error> {
        match self.with_engine(|engine| engine.element_tag(target))? {
            Ok(_) => Ok(true),
            Err(div_engine::EngineError::StaleHandle) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    pub(crate) fn notify_control_activation(&self, target: NodeHandle) -> Result<(), Error> {
        if !self.control_target_is_live(target)? {
            return Ok(());
        }
        self.dispatch_to(target, &Event::keyboard("input", 0, None, Modifiers::NONE))?;
        if self.control_target_is_live(target)? {
            self.dispatch_user_change(target, Modifiers::NONE)?;
        }
        Ok(())
    }

    pub(crate) fn dispatch_keyboard_click(
        &self,
        target: NodeHandle,
        modifiers: Modifiers,
    ) -> Result<(), Error> {
        self.dispatch_click(
            target,
            &Event::pointer("click", 0, 0.0, 0.0, MouseButton::Main, modifiers),
        )
    }

    pub(crate) fn dispatch_click(&self, target: NodeHandle, event: &Event) -> Result<(), Error> {
        self.dispatch_click_with_policy(target, event, true)
    }

    fn dispatch_click_with_policy(
        &self,
        target: NodeHandle,
        event: &Event,
        simulated: bool,
    ) -> Result<(), Error> {
        if event.is_dispatching() {
            return Err(Error::ReentrantMutation);
        }
        // A normal click observes user activation eligibility and suppresses
        // reentrant simulated clicks. Explicit raw events remain dispatchable
        // on disabled controls and may nest distinct owned events.
        if self.with_engine(|engine| engine.is_scroll_button(target))?? {
            self.with_engine_mut(|engine| {
                let state = engine.scroll_button_state(target)?;
                if let div_engine::ScrollButtonAvailability::Unsupported(reason) =
                    state.availability
                {
                    return Err(div_engine::EngineError::InvalidInput(reason));
                }
                Ok(())
            })?;
        }
        if simulated && self.with_engine(|engine| engine.is_effectively_disabled(target))?? {
            return Ok(());
        }
        let _scope = if simulated {
            if !self
                .inner
                .active_clicks
                .try_borrow_mut()
                .map_err(|_| Error::ReentrantMutation)?
                .insert(target)
            {
                return Ok(());
            }
            Some(ClickScope {
                document: self.inner.clone(),
                target,
            })
        } else {
            None
        };
        let state = self.with_engine_mut(|engine| engine.begin_checkable_activation(target))?;
        let dispatched = self.dispatch_to(target, event);
        let canceled = event.default_prevented() || dispatched.is_err();
        let notify = if let Some(state) = state {
            self.with_engine_mut(|engine| engine.finish_checkable_activation(state, canceled))?
        } else {
            false
        };
        dispatched?;
        if notify {
            self.notify_control_activation(target)?;
        } else if !canceled
            && self.control_target_is_live(target)?
            && !self.with_engine(|engine| {
                engine
                    .control_state(target)
                    .ok()
                    .flatten()
                    .is_some_and(|c| {
                        matches!(c.role, FormControlRole::Checkbox | FormControlRole::Radio)
                    })
            })?
        {
            let previous = self.with_engine(Engine::focused)?;
            // A summary acts below, where a change of `open` has its events.
            let changed = self.with_engine_mut(|engine| {
                if engine.details_clicked_from(target)?.is_some() {
                    return Ok(div_engine::ActivationResult { changed: vec![] });
                }
                engine.activate(target)
            })?;
            let next = self.with_engine(Engine::focused)?;
            self.dispatch_focus_change(previous, next)?;
            for changed in changed.changed {
                self.notify_control_activation(changed)?;
            }
            self.run_click_activation(target, event)?;
        }
        Ok(())
    }

    pub(crate) fn dispatch_to(&self, target: NodeHandle, event: &Event) -> Result<(), Error> {
        let _dispatch_scope = event.dispatch_scope()?;
        let route = self.with_engine(|engine| engine.event_route(target))??;
        let target = route.target;
        event.set_dispatch_target(Element::from_handle(self.clone(), target).downgrade());
        if event.propagation_stopped() {
            return Ok(());
        }
        for step in route.steps {
            if step.phase == EngineEventPhase::Bubble && !event.bubbles() {
                continue;
            }
            if step.phase == EngineEventPhase::Target {
                event.set_phase(EventPhase::Target);
                self.invoke(step.node, target, event, Some(true))?;
                if event.propagation_stopped() {
                    return Ok(());
                }
                // Each invocation's scope clears the listener phase on exit.
                // Restore it for the separate target noncapture invocation.
                event.set_phase(EventPhase::Target);
                self.invoke(step.node, target, event, Some(false))?;
                if event.propagation_stopped() {
                    return Ok(());
                }
                continue;
            }
            let (phase, capture) = match step.phase {
                EngineEventPhase::Capture => (EventPhase::Capture, Some(true)),
                EngineEventPhase::Target => unreachable!("target listeners dispatched above"),
                EngineEventPhase::Bubble => (EventPhase::Bubble, Some(false)),
            };
            event.set_phase(phase);
            self.invoke(step.node, target, event, capture)?;
            if event.propagation_stopped() {
                return Ok(());
            }
        }
        Ok(())
    }

    fn invoke(
        &self,
        node: NodeHandle,
        target: NodeHandle,
        event: &Event,
        capture: Option<bool>,
    ) -> Result<(), Error> {
        // The engine route is resolved before invoking application callbacks.
        // Weak handles add event delegation without retaining the document;
        // the scope also clears listener state on error or panic unwinding.
        let _scope = event.listener_scope(
            Element::from_handle(self.clone(), target).downgrade(),
            Element::from_handle(self.clone(), node).downgrade(),
        );
        // Freeze registration identities before the legacy global hook. Added
        // listeners wait until a later invocation; nested dispatch sees its own
        // current list. Callback owners are cloned only immediately before use.
        let mut ids = {
            let map = self
                .inner
                .listeners
                .try_borrow()
                .map_err(|_| Error::ReentrantMutation)?;
            let mut ids = Vec::new();
            let list = map.get(node, &event.event_type);
            ids.try_reserve(list.len())
                .map_err(|_| listener_allocation_error())?;
            ids.extend(
                list.iter()
                    .filter(|listener| capture.is_none_or(|capture| listener.capture == capture))
                    .map(|listener| listener.id),
            );
            ids
        };
        ids.sort_unstable();
        #[cfg(feature = "ffi-integration")]
        {
            let handler = self
                .inner
                .foreign_event_handler
                .try_borrow()
                .map_err(|_| Error::ReentrantMutation)?
                .clone();
            if let Some(handler) = handler {
                handler(node, target, event, capture)?;
            }
        }
        if event.immediate_propagation_stopped() {
            return Ok(());
        }
        for id in ids {
            let listener = {
                let map = self
                    .inner
                    .listeners
                    .try_borrow()
                    .map_err(|_| Error::ReentrantMutation)?;
                map.find(id).cloned()
            };
            let Some(listener) = listener else {
                continue;
            };
            // Chromium's `FireEventListeners` removes a once listener before
            // calling it, so a nested dispatch doesn't reach it again.
            if listener.once {
                self.remove_listener(listener.id)?;
            }
            let passive_scope = event.passive_listener_scope(listener.passive);
            match listener.callback {
                RegisteredCallback::Rust(callback) => {
                    crate::context::run_callback(
                        self,
                        || format!("the `{}` listener", event.event_type),
                        move || callback(event),
                    );
                }
                #[cfg(feature = "ffi-integration")]
                RegisteredCallback::Foreign(handler) => {
                    handler(node, target, event, Some(listener.capture))?;
                }
            }
            drop(passive_scope);
            if event.immediate_propagation_stopped() {
                break;
            }
        }
        Ok(())
    }

    fn focus_from(&self, target: NodeHandle, origin: FocusOrigin) -> Result<(), Error> {
        match self.change_focus(Some(target), origin) {
            // Pointer input on a nonfocusable or removed target has no default focus.
            Err(Error::Engine(
                div_engine::EngineError::NotFocusable | div_engine::EngineError::StaleHandle,
            )) => Ok(()),
            result => result,
        }
    }

    /// A press's focus change, the default action of a `mousedown` that was
    /// not cancelled: the nearest element a click can focus, else none,
    /// unless the press hit a scrollbar (Blink's `HandleMouseFocus`).
    pub(crate) fn press_focus(&self, target: NodeHandle, x: f32, y: f32) -> Result<(), Error> {
        match self.with_engine_mut(|engine| engine.focus_after_press(target, x, y)) {
            Ok(FocusAfterPress::On(next)) => {
                let next = self.with_engine(|engine| engine.press_focus_owner(next))?;
                self.focus_from(next, FocusOrigin::Pointer)
            }
            Ok(FocusAfterPress::Nowhere) => self.change_focus(None, FocusOrigin::Pointer),
            Ok(FocusAfterPress::Unchanged)
            | Err(Error::Engine(div_engine::EngineError::StaleHandle)) => Ok(()),
            Err(error) => Err(error),
        }
    }

    pub(crate) fn focus_element(&self, target: NodeHandle) -> Result<(), Error> {
        // A scroll button's focusability, and a scroller's, follow layout. An
        // inert element may be on its way back.
        if self.with_engine(|engine| {
            engine.is_scroll_button(target).map(|button| {
                button || !engine.qualifies_for_focus(target) || engine.is_inert(target)
            })
        })?? {
            self.with_engine_mut(|engine| engine.update().map(|_| ()))?;
        }
        self.change_focus(Some(target), FocusOrigin::Script)
    }

    pub(crate) fn blur_element(&self, target: NodeHandle) -> Result<(), Error> {
        // A blur on another valid element is a no-op, including for composition.
        self.with_engine(|engine| target.downgrade().upgrade(engine))??;
        if self.with_engine(|engine| {
            engine.focused().is_some_and(|focused| {
                focused == target || engine.public_event_target(focused) == target
            })
        })? {
            self.change_focus(None, FocusOrigin::Script)?;
        }
        Ok(())
    }

    pub(crate) fn change_focus(
        &self,
        next: Option<NodeHandle>,
        origin: FocusOrigin,
    ) -> Result<(), Error> {
        let modal_generation = self.inner.modal_generation.get();
        if let Some(next) = next {
            if !self.with_engine(|engine| engine.can_focus(next))?? {
                return Err(div_engine::EngineError::NotFocusable.into());
            }
        }
        let previous = self.with_engine(Engine::focused)?;
        if previous == next {
            return Ok(());
        }
        self.popup_focus_moves(next)?;
        self.inner.keyboard_activation.set(None);
        self.show_key_press()?;
        if self
            .inner
            .composition_target
            .get()
            .is_some_and(|target| Some(target) != next)
        {
            self.commit_composition_preview()?;
        }
        if self.inner.modal_generation.get() != modal_generation {
            return Ok(());
        }
        let current = self.with_engine(Engine::focused)?;
        if current.is_some() && current != previous {
            // A composition callback chose another control. Keep that decision.
            return Ok(());
        }
        let mut left = FocusLeft::default();
        if let Some(current) = current {
            left = self.with_engine_mut(|engine| {
                let left = engine.leave_focus(current)?;
                engine.blur_text(current)?;
                Ok(left)
            })?;
            self.commit_text_edit(current)?;
            if self.target_is_live(current)? {
                self.dispatch_focus_event(current, "blur", next)?;
            }
            // A blur callback can replace the pending destination. Chromium
            // still sends focusout for the old element, with no related target
            // when that callback has already established another focus.
            let related = if self.with_engine(Engine::focused)?.is_some() {
                None
            } else {
                next
            };
            if self.target_is_live(current)? {
                self.dispatch_focus_event(current, "focusout", related)?;
            }
        }
        // Blur callbacks run while nothing is focused and may choose a target.
        // If they focus and then blur it, the original request may continue.
        if self.inner.modal_generation.get() != modal_generation
            || self.with_engine(Engine::focused)?.is_some()
        {
            return Ok(());
        }
        if let Some(next) = next {
            // The blur/composition callback may have removed or disabled it.
            if !self.target_is_live(next)?
                || !self.with_engine(|engine| engine.can_focus(next))??
            {
                return Ok(());
            }
            self.with_engine_mut(|engine| engine.focus_after(next, origin, &left))?;
            // The Tab key selects a field's whole text.
            let select_all = matches!(origin, FocusOrigin::Keyboard);
            self.mutate_control(next, true, |engine| {
                if origin == FocusOrigin::Pointer {
                    engine.focus_text_by_press(next);
                    return Ok(());
                }
                engine.focus_editing_host(next)?;
                engine.focus_text(next, select_all)
            })?;
            self.dispatch_focus_event(next, "focus", previous)?;
            // The focus callback may redirect, disable or destroy this target.
            // The pending focusin belongs only to the still-current focus.
            if self.inner.modal_generation.get() == modal_generation
                && self.with_engine(Engine::focused)? == Some(next)
                && self.target_is_live(next)?
            {
                self.dispatch_focus_event(next, "focusin", previous)?;
            }
        }
        Ok(())
    }

    /// The `change` event of a control that the user changed.
    pub(crate) fn dispatch_user_change(
        &self,
        target: NodeHandle,
        modifiers: Modifiers,
    ) -> Result<(), Error> {
        if !self.inner.scripted_click.get() {
            self.with_engine_mut(|engine| engine.note_user_change(target))?;
        }
        self.dispatch_to(target, &Event::keyboard("change", 0, None, modifiers))
    }

    pub(crate) fn commit_text_edit(&self, target: NodeHandle) -> Result<(), Error> {
        if self.with_engine_mut(|engine| engine.commit_text_edit(target))? {
            self.dispatch_user_change(target, Modifiers::NONE)?;
        }
        Ok(())
    }

    fn dispatch_focus_event(
        &self,
        target: NodeHandle,
        event_type: &str,
        related: Option<NodeHandle>,
    ) -> Result<(), Error> {
        // Away from its window, focus moves without events.
        if !self.has_focus() && !self.ends_heard_focus(target, event_type) {
            return Ok(());
        }
        let related = related
            .map(|handle| self.with_engine(|engine| engine.public_event_target(handle)))
            .transpose()?
            .map(|handle| Element::from_handle(self.clone(), handle).downgrade());
        self.dispatch_to(target, &Event::focus(event_type, related))
    }

    pub(crate) fn dispatch_focus_change(
        &self,
        previous: Option<NodeHandle>,
        next: Option<NodeHandle>,
    ) -> Result<(), Error> {
        if previous == next {
            return Ok(());
        }
        self.inner.keyboard_activation.set(None);
        if self
            .inner
            .composition_target
            .get()
            .is_some_and(|target| Some(target) != next)
        {
            self.dispatch_composition_cancel()?;
        }
        if let Some(previous) = previous {
            self.dispatch_focus_event(previous, "blur", next)?;
            if self.target_is_live(previous)? {
                self.dispatch_focus_event(previous, "focusout", next)?;
            }
        }
        if let Some(next) = next {
            if self.with_engine(Engine::focused)? == Some(next) && self.target_is_live(next)? {
                self.dispatch_focus_event(next, "focus", previous)?;
                if self.with_engine(Engine::focused)? == Some(next) && self.target_is_live(next)? {
                    self.dispatch_focus_event(next, "focusin", previous)?;
                }
            }
        }
        Ok(())
    }

    fn adjust_focused(&self, adjustment: ControlAdjustment) -> Result<(), Error> {
        let Some(target) = self.with_engine(|engine| engine.focused())? else {
            return Ok(());
        };
        let result = self.with_engine_mut(|engine| engine.adjust_control(target, adjustment))?;
        for changed in result.changed {
            self.dispatch_to(changed, &Event::keyboard("input", 0, None, Modifiers::NONE))?;
            self.dispatch_user_change(changed, Modifiers::NONE)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Element, StyleProperty};
    use div_style::{Display, LengthValue};
    use std::cell::Cell;
    use std::rc::Rc;

    fn mounted(document: &Document, tag: &str) -> Element {
        let element = Element::create(document, tag).unwrap();
        document.body().append_child(&element).unwrap();
        element
            .set_property(StyleProperty::Display, Display::Block.into())
            .unwrap();
        element
            .set_property(StyleProperty::Width, LengthValue::px(40.0).into())
            .unwrap();
        element
            .set_property(StyleProperty::Height, LengthValue::px(40.0).into())
            .unwrap();
        element
    }

    #[test]
    fn rust_event_dispatch_clears_phase_after_callbacks_return() {
        let document = Document::new(100, 100).unwrap();
        let button = mounted(&document, "button");
        let observed = Rc::new(RefCell::new(Vec::new()));
        let events = observed.clone();
        document
            .body()
            .on("click", move |event| {
                assert_eq!(event.phase(), Some(EventPhase::Bubble));
                events.borrow_mut().push(event.clone());
            })
            .unwrap();
        button.click().unwrap();
        assert_eq!(observed.borrow().len(), 1);
        assert_eq!(
            observed.borrow()[0].phase(),
            None,
            "event phase must clear after dispatch"
        );
    }

    #[test]
    fn rust_event_targets_follow_delegated_listener_scope_and_generations() {
        let document = Document::new(160, 160).unwrap();
        let root = document.body();
        let parent = mounted(&document, "div");
        let button = mounted(&document, "button");
        parent.append_child(&button).unwrap();
        for (element, name) in [(&root, "root"), (&parent, "parent"), (&button, "button")] {
            element.set_attribute("data-name", name).unwrap();
        }
        let saved = Rc::new(RefCell::new(Vec::<Event>::new()));
        let calls = Rc::new(RefCell::new(Vec::new()));
        for (receiver, capture, name, phase) in [
            (&root, true, "root", EventPhase::Capture),
            (&parent, true, "parent", EventPhase::Capture),
            (&button, false, "button", EventPhase::Target),
            (&parent, false, "parent", EventPhase::Bubble),
            (&root, false, "root", EventPhase::Bubble),
        ] {
            let events = saved.clone();
            let observed = calls.clone();
            let callback = move |event: &Event| {
                let target = event.target().expect("live event target");
                let current = event.current_target().expect("live listener receiver");
                assert_eq!(
                    target.get_attribute("data-name").unwrap().as_deref(),
                    Some("button")
                );
                assert_eq!(
                    current.get_attribute("data-name").unwrap().as_deref(),
                    Some(name)
                );
                assert_eq!(event.phase(), Some(phase));
                // Mutating the target proves callback access has no engine borrow.
                target.set_attribute("data-observed", name).unwrap();
                if let Some(previous) = events.borrow().first() {
                    assert_eq!(previous.phase(), Some(phase));
                    assert_eq!(
                        previous
                            .current_target()
                            .unwrap()
                            .get_attribute("data-name")
                            .unwrap()
                            .as_deref(),
                        Some(name)
                    );
                }
                events.borrow_mut().push(event.clone());
                observed.borrow_mut().push((name, phase));
            };
            if capture {
                receiver.on_capture("click", callback).unwrap();
            } else {
                receiver.on("click", callback).unwrap();
            }
        }
        button.click().unwrap();
        assert_eq!(
            calls.borrow().as_slice(),
            [
                ("root", EventPhase::Capture),
                ("parent", EventPhase::Capture),
                ("button", EventPhase::Target),
                ("parent", EventPhase::Bubble),
                ("root", EventPhase::Bubble),
            ]
        );
        for event in saved.borrow().iter() {
            assert_eq!(event.phase(), None);
            assert!(event.current_target().is_none());
            assert_eq!(
                event
                    .target()
                    .unwrap()
                    .get_attribute("data-observed")
                    .unwrap()
                    .as_deref(),
                Some("root")
            );
        }
        button.remove().unwrap();
        let replacement = mounted(&document, "button");
        replacement
            .set_attribute("data-name", "replacement")
            .unwrap();
        assert!(saved.borrow().iter().all(|event| event.target().is_none()));
        let weak = replacement.downgrade();
        drop(replacement);
        drop(button);
        drop(parent);
        drop(root);
        drop(document);
        assert!(
            weak.upgrade().is_none(),
            "saved events must not retain the document"
        );
    }

    #[test]
    fn rust_event_targets_clear_listener_state_on_callback_panic() {
        let document = Document::new(100, 100).unwrap();
        let button = mounted(&document, "button");
        let saved = Rc::new(RefCell::new(None));
        let observed = saved.clone();
        button
            .on("click", move |event| {
                assert!(event.target().is_some());
                assert!(event.current_target().is_some());
                *observed.borrow_mut() = Some(event.clone());
                panic!("application callback panic for dispatch cleanup guard");
            })
            .unwrap();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| button.click()));
        assert!(outcome.is_err());
        let event = saved.borrow().clone().unwrap();
        assert_eq!(event.phase(), None);
        assert!(event.current_target().is_none());
        assert!(event.target().is_some());
        button.set_attribute("data-after-panic", "live").unwrap();
    }

    #[cfg(feature = "ffi-integration")]
    #[test]
    fn rust_event_targets_clear_listener_state_on_foreign_callback_error() {
        let document = Document::new(100, 100).unwrap();
        // The handler runs first at the top of the event path, the document
        // (the engine's viewport node), and its error ends the dispatch there.
        let root = document.viewport_target().unwrap();
        let button = mounted(&document, "button");
        button.set_attribute("data-name", "button").unwrap();
        let saved = Rc::new(RefCell::new(None));
        let observed = saved.clone();
        document
            .set_foreign_event_handler(Rc::new(move |_, _, event, _| {
                assert_eq!(
                    event
                        .target()
                        .unwrap()
                        .get_attribute("data-name")
                        .unwrap()
                        .as_deref(),
                    Some("button")
                );
                assert_eq!(event.current_target().unwrap().handle, root.handle);
                *observed.borrow_mut() = Some(event.clone());
                Err(Error::InvalidArgument(
                    "native callback error for dispatch cleanup",
                ))
            }))
            .unwrap();
        assert!(button.click().is_err());
        let event = saved.borrow().clone().unwrap();
        assert_eq!(event.phase(), None);
        assert!(event.current_target().is_none());
        assert!(event.target().is_some());
        button.set_attribute("data-after-error", "live").unwrap();
    }

    #[test]
    fn rust_event_targets_follow_pointer_capture_and_boundary_dispatch() {
        let document = Document::new(100, 120).unwrap();
        let first = mounted(&document, "div");
        let second = mounted(&document, "div");
        first.set_attribute("data-name", "first").unwrap();
        second.set_attribute("data-name", "second").unwrap();
        let records = Rc::new(RefCell::new(Vec::new()));
        let saved = Rc::new(RefCell::new(Vec::new()));
        for (receiver, name) in [(&first, "first"), (&second, "second")] {
            for event_type in ["mouseenter", "mouseleave", "mousemove"] {
                let observed = records.clone();
                let events = saved.clone();
                receiver
                    .on(event_type, move |event| {
                        let target = event.target().unwrap();
                        let current = event.current_target().unwrap();
                        assert_eq!(event.bubbles(), event.event_type == "mousemove");
                        assert_eq!(
                            target.get_attribute("data-name").unwrap().as_deref(),
                            Some(name)
                        );
                        assert_eq!(
                            current.get_attribute("data-name").unwrap().as_deref(),
                            Some(name)
                        );
                        assert_eq!(event.phase(), Some(EventPhase::Target));
                        observed
                            .borrow_mut()
                            .push((event.event_type.clone(), name, event.mouse_y));
                        events.borrow_mut().push(event.clone());
                    })
                    .unwrap();
            }
        }
        let a = first.bounding_rect().unwrap().unwrap();
        let b = second.bounding_rect().unwrap().unwrap();
        let at = |kind, rect: crate::Rect| {
            document
                .dispatch_mouse_event(
                    kind,
                    rect.x + rect.width / 2.0,
                    rect.y + rect.height / 2.0,
                    MouseButton::Main,
                    Modifiers::NONE,
                )
                .unwrap()
        };
        at(MouseEventType::Move, a);
        at(MouseEventType::Down, a);
        first.set_pointer_capture(crate::PointerId::MOUSE).unwrap();
        at(MouseEventType::Move, b);
        assert!(records
            .borrow()
            .iter()
            .any(|(kind, name, y)| kind == "mousemove"
                && *name == "first"
                && *y == b.y + b.height / 2.0));
        first
            .release_pointer_capture(crate::PointerId::MOUSE)
            .unwrap();
        at(MouseEventType::Move, b);
        assert!(records
            .borrow()
            .iter()
            .any(|(kind, name, _)| kind == "mouseleave" && *name == "first"));
        assert!(records
            .borrow()
            .iter()
            .any(|(kind, name, _)| kind == "mouseenter" && *name == "second"));
        assert!(saved
            .borrow()
            .iter()
            .all(|event| event.current_target().is_none() && event.phase().is_none()));
    }

    #[test]
    fn programmatic_focus_uses_native_event_path_after_engine_borrow() {
        let document = Document::new(200, 100).unwrap();
        let first = mounted(&document, "button");
        let second = mounted(&document, "button");
        let events = Rc::new(RefCell::new(Vec::new()));

        let observed = events.clone();
        let mutating_element = first.clone();
        first
            .on("focus", move |_| {
                mutating_element
                    .set_attribute("data-focus-event", "delivered")
                    .unwrap();
                observed.borrow_mut().push("first-focus");
            })
            .unwrap();
        let observed = events.clone();
        first
            .on("blur", move |_| observed.borrow_mut().push("first-blur"))
            .unwrap();
        let observed = events.clone();
        second
            .on("focus", move |_| observed.borrow_mut().push("second-focus"))
            .unwrap();
        let observed = events.clone();
        second
            .on("blur", move |_| observed.borrow_mut().push("second-blur"))
            .unwrap();

        first.focus().unwrap();
        first.focus().unwrap();
        assert_eq!(
            first.get_attribute("data-focus-event").unwrap().as_deref(),
            Some("delivered")
        );
        second.focus().unwrap();
        first.blur().unwrap();
        second.blur().unwrap();
        second.blur().unwrap();

        assert_eq!(
            events.borrow().as_slice(),
            ["first-focus", "first-blur", "second-focus", "second-blur"]
        );
        assert!(document.focused_element().unwrap().is_none());
    }

    #[test]
    fn headless_text_input_handles_graphemes_clipboard_undo_and_composition() {
        let document = Document::new(200, 100).unwrap();
        let input = mounted(&document, "input");
        input.focus().unwrap();
        document.dispatch_text_input("a👩‍💻").unwrap();
        assert_eq!(input.control_value().unwrap().as_deref(), Some("a👩‍💻"));

        document
            .dispatch_key_event(KeyEventType::Down, 8, Some("Backspace"), Modifiers::NONE)
            .unwrap();
        assert_eq!(input.control_value().unwrap().as_deref(), Some("a"));
        document
            .dispatch_key_event(KeyEventType::Down, 90, Some("z"), Modifiers::CTRL)
            .unwrap();
        assert_eq!(input.control_value().unwrap().as_deref(), Some("a👩‍💻"));

        input.set_selection(0, 1).unwrap();
        document
            .dispatch_key_event(KeyEventType::Down, 67, Some("c"), Modifiers::CTRL)
            .unwrap();
        assert_eq!(document.clipboard_text().unwrap(), "a");
        let end = input.control_value().unwrap().unwrap().len();
        input.set_selection(end, end).unwrap();
        document
            .dispatch_key_event(KeyEventType::Down, 86, Some("v"), Modifiers::CTRL)
            .unwrap();
        assert_eq!(input.control_value().unwrap().as_deref(), Some("a👩‍💻a"));

        document.dispatch_composition_start().unwrap();
        document.dispatch_composition_update("é").unwrap();
        document.dispatch_composition_update("東").unwrap();
        document.dispatch_composition_end("東").unwrap();
        assert_eq!(input.control_value().unwrap().as_deref(), Some("a👩‍💻a東"));
    }

    #[test]
    fn pointer_and_keyboard_defaults_drive_controls_after_dispatch() {
        let document = Document::new(200, 100).unwrap();
        let checkbox = mounted(&document, "input");
        checkbox.set_attribute("type", "checkbox").unwrap();
        let changes = Rc::new(Cell::new(0));
        let observed = changes.clone();
        checkbox
            .on("change", move |_| observed.set(observed.get() + 1))
            .unwrap();
        document
            .dispatch_pointer_input(PointerInput::touch(
                crate::PointerId(4),
                PointerInputKind::Down,
                10.0,
                10.0,
            ))
            .unwrap();
        document
            .dispatch_pointer_input(PointerInput::touch(
                crate::PointerId(4),
                PointerInputKind::Up,
                10.0,
                10.0,
            ))
            .unwrap();
        assert!(checkbox.is_checked().unwrap());
        assert_eq!(changes.get(), 1);

        let range = mounted(&document, "input");
        range.set_attribute("type", "range").unwrap();
        range.set_attribute("min", "0").unwrap();
        range.set_attribute("max", "10").unwrap();
        range.set_attribute("step", "2").unwrap();
        range.set_control_value("4").unwrap();
        range.focus().unwrap();
        document
            .dispatch_key_event(KeyEventType::Down, 39, Some("ArrowRight"), Modifiers::NONE)
            .unwrap();
        assert_eq!(range.control_value().unwrap().as_deref(), Some("6"));
        document
            .dispatch_pointer_input(PointerInput::touch(
                crate::PointerId(5),
                PointerInputKind::Down,
                38.0,
                60.0,
            ))
            .unwrap();
        document
            .dispatch_pointer_input(PointerInput::touch(
                crate::PointerId(5),
                PointerInputKind::Up,
                38.0,
                60.0,
            ))
            .unwrap();
        assert_eq!(range.control_value().unwrap().as_deref(), Some("10"));
    }

    #[test]
    fn tab_order_skips_disabled_controls_and_modal_focus_restores() {
        let document = Document::new(200, 200).unwrap();
        let first = mounted(&document, "button");
        let disabled = mounted(&document, "button");
        disabled.set_attribute("disabled", "").unwrap();
        let last = mounted(&document, "button");
        document.advance_focus(1).unwrap();
        assert!(first.has_focus().unwrap());
        document.advance_focus(1).unwrap();
        assert!(last.has_focus().unwrap());

        let modal = mounted(&document, "div");
        let modal_button = Element::create(&document, "button").unwrap();
        modal.append_child(&modal_button).unwrap();
        document.set_modal_root(Some(&modal)).unwrap();
        assert!(modal_button.has_focus().unwrap());
        document.set_modal_root(None).unwrap();
        assert!(last.has_focus().unwrap());
    }

    #[test]
    fn accessibility_tree_and_actions_use_the_same_control_state() {
        let document = Document::new(200, 100).unwrap();
        let checkbox = mounted(&document, "input");
        checkbox.set_attribute("type", "checkbox").unwrap();
        checkbox.set_accessibility_label("Ship").unwrap();
        let clicks = Rc::new(Cell::new(0));
        let observed_clicks = clicks.clone();
        checkbox
            .on("click", move |_| {
                observed_clicks.set(observed_clicks.get() + 1)
            })
            .unwrap();
        let initial = document.accessibility_update().unwrap();
        let checkbox_id = document
            .with_engine(|engine| engine.accessibility_node_id(checkbox.handle))
            .unwrap()
            .unwrap();
        let node = &initial
            .nodes
            .iter()
            .find(|(id, _)| *id == checkbox_id)
            .unwrap()
            .1;
        assert_eq!(node.role(), div_engine::AccessibilityRole::CheckBox);
        assert_eq!(node.label(), Some("Ship"));
        checkbox
            .perform_accessibility_action(div_engine::AccessibilityAction::Click)
            .unwrap();
        assert_eq!(clicks.get(), 1);
        assert!(checkbox.is_checked().unwrap());
        assert_eq!(document.accessibility_update().unwrap().nodes.len(), 1);
    }

    #[test]
    fn native_element_click_runs_callbacks_then_control_activation() {
        let document = Document::new(200, 100).unwrap();
        let checkbox = mounted(&document, "input");
        checkbox.set_attribute("type", "checkbox").unwrap();
        let cancel = Rc::new(Cell::new(true));
        let observed = Rc::new(Cell::new(0));
        let cancel_in_callback = cancel.clone();
        let observed_in_callback = observed.clone();
        let checkbox_in_callback = checkbox.clone();
        checkbox
            .on("click", move |event| {
                observed_in_callback.set(observed_in_callback.get() + 1);
                checkbox_in_callback.set_id("clicked").unwrap();
                if cancel_in_callback.get() {
                    event.prevent_default();
                }
            })
            .unwrap();

        checkbox.click().unwrap();
        assert_eq!(observed.get(), 1);
        assert!(!checkbox.is_checked().unwrap());
        assert!(document.element_by_id("clicked").unwrap().is_some());

        cancel.set(false);
        checkbox.click().unwrap();
        assert_eq!(observed.get(), 2);
        assert!(checkbox.is_checked().unwrap());

        let details = mounted(&document, "details");
        details.set_open(true).unwrap();
        assert!(details.is_open().unwrap());
        details.set_open(false).unwrap();
        assert!(!details.is_open().unwrap());
        let summary = Element::create(&document, "summary").unwrap();
        let content = Element::create(&document, "div").unwrap();
        content
            .set_property(StyleProperty::Width, LengthValue::px(20.0).into())
            .unwrap();
        content
            .set_property(StyleProperty::Height, LengthValue::px(20.0).into())
            .unwrap();
        details.append_child(&summary).unwrap();
        details.append_child(&content).unwrap();
        assert!(content.bounding_rect().unwrap().is_none());
        let content_id = document
            .with_engine(|engine| engine.accessibility_node_id(content.handle))
            .unwrap()
            .unwrap();
        assert!(!document
            .accessibility_update()
            .unwrap()
            .nodes
            .iter()
            .any(|(id, _)| *id == content_id));
        details.set_open(true).unwrap();
        assert!(content.bounding_rect().unwrap().is_some());
        assert!(document
            .accessibility_update()
            .unwrap()
            .nodes
            .iter()
            .any(|(id, _)| *id == content_id));
        summary.click().unwrap();
        assert!(!details.is_open().unwrap());
        assert!(content.bounding_rect().unwrap().is_none());
        details
            .perform_accessibility_action(AccessibilityAction::Expand)
            .unwrap();
        assert!(content.bounding_rect().unwrap().is_some());
        details
            .perform_accessibility_action(AccessibilityAction::Collapse)
            .unwrap();
        assert!(content.bounding_rect().unwrap().is_none());
    }
}

#[cfg(test)]
mod selection_task_guards {
    use super::*;
    use crate::SelectionDirection;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    fn control(document: &Document) -> Element {
        let element = Element::create(document, "textarea").unwrap();
        document.body().append_child(&element).unwrap();
        element.set_control_value("abcdef").unwrap();
        element
            .set_selection_range(1, 4, SelectionDirection::Forward)
            .unwrap();
        while document.has_pending_events().unwrap() {
            document.dispatch_pending_events().unwrap();
        }
        element
    }

    #[test]
    fn rejected_borrow_preserves_selection_notifications() {
        let document = Document::new(320, 200).unwrap();
        let element = control(&document);
        let rows = Rc::new(RefCell::new(Vec::new()));
        for kind in ["selectionchange", "select"] {
            let rows = rows.clone();
            element
                .on(kind, move |event| {
                    rows.borrow_mut().push(event.event_type.clone())
                })
                .unwrap();
        }
        element
            .set_selection_range(2, 5, SelectionDirection::Backward)
            .unwrap();
        let borrow = document.inner.engine.borrow_mut();
        assert!(matches!(
            document.dispatch_pending_events(),
            Err(Error::ReentrantMutation)
        ));
        drop(borrow);
        assert!(document.has_pending_events().unwrap());
        document.dispatch_pending_events().unwrap();
        assert_eq!(*rows.borrow(), ["selectionchange", "select"]);
        assert!(!document.has_pending_events().unwrap());
    }

    #[test]
    fn destroyed_selection_target_does_not_notify_reused_node() {
        let document = Document::new(320, 200).unwrap();
        let element = control(&document);
        element
            .set_selection_range(2, 5, SelectionDirection::Backward)
            .unwrap();
        element.remove().unwrap();
        let replacement = Element::create(&document, "textarea").unwrap();
        document.body().append_child(&replacement).unwrap();
        let count = Rc::new(Cell::new(0));
        for kind in ["selectionchange", "select"] {
            let count = count.clone();
            replacement
                .on(kind, move |_| count.set(count.get() + 1))
                .unwrap();
        }
        document.dispatch_pending_events().unwrap();
        assert_eq!(count.get(), 0);
        assert!(!document.has_pending_events().unwrap());
    }

    #[test]
    fn panicking_select_callback_keeps_remaining_frame_notifications() {
        let document = Document::new(320, 200).unwrap();
        let a = control(&document);
        let b = control(&document);
        let rows = Rc::new(RefCell::new(Vec::new()));
        let first = Rc::new(Cell::new(true));
        let weak = a.downgrade();
        let panic_once = first.clone();
        a.on("select", move |_| {
            if panic_once.replace(false) {
                weak.upgrade()
                    .unwrap()
                    .set_selection_range(0, 3, SelectionDirection::Forward)
                    .unwrap();
                panic!("application callback panic");
            }
        })
        .unwrap();
        for (element, kind, label) in [
            (&b, "select", "select-b"),
            (&a, "selectionchange", "change-a"),
            (&a, "select", "select-a"),
        ] {
            let rows = rows.clone();
            element
                .on(kind, move |_| rows.borrow_mut().push(label))
                .unwrap();
        }
        a.set_selection_range(2, 5, SelectionDirection::Forward)
            .unwrap();
        b.set_selection_range(2, 5, SelectionDirection::Forward)
            .unwrap();
        assert!(catch_unwind(AssertUnwindSafe(|| document
            .dispatch_pending_events()
            .unwrap()))
        .is_err());
        rows.borrow_mut().clear();
        document.dispatch_pending_events().unwrap();
        assert_eq!(*rows.borrow(), ["select-b"]);
        assert!(document.has_pending_events().unwrap());
        document.dispatch_pending_events().unwrap();
        assert_eq!(*rows.borrow(), ["select-b", "change-a", "select-a"]);
        assert!(!document.has_pending_events().unwrap());
    }

    #[test]
    fn perpetual_selection_callback_gets_one_bounded_task_turn() {
        let document = Document::new(320, 200).unwrap();
        let element = control(&document);
        let weak = element.downgrade();
        let calls = Rc::new(Cell::new(0));
        let count = calls.clone();
        element
            .on("selectionchange", move |_| {
                let element = weak.upgrade().unwrap();
                count.set(count.get() + 1);
                let direction = if element.selection_direction().unwrap()
                    == Some(SelectionDirection::Backward)
                {
                    SelectionDirection::Forward
                } else {
                    SelectionDirection::Backward
                };
                element.set_selection_range(1, 4, direction).unwrap();
            })
            .unwrap();
        element
            .set_selection_range(1, 4, SelectionDirection::Backward)
            .unwrap();
        document.dispatch_pending_events().unwrap();
        assert_eq!(calls.get(), 1);
        assert!(document.has_pending_events().unwrap());
        document.dispatch_pending_events().unwrap();
        assert_eq!(calls.get(), 2);
        assert!(document.has_pending_events().unwrap());
    }
}

#[cfg(test)]
mod keyboard_activation_guards {
    use super::*;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    fn button() -> (Document, Element, Rc<Cell<usize>>) {
        let document = Document::new(100, 100).unwrap();
        let button = Element::create(&document, "button").unwrap();
        document.body().append_child(&button).unwrap();
        button.focus().unwrap();
        let clicks = Rc::new(Cell::new(0));
        let observed = clicks.clone();
        button
            .on("click", move |_| observed.set(observed.get() + 1))
            .unwrap();
        (document, button, clicks)
    }

    fn space(document: &Document, phase: KeyEventType) {
        document
            .dispatch_key_input(
                phase,
                32,
                Some(" "),
                (phase == KeyEventType::Down).then_some(" "),
                Modifiers::NONE,
            )
            .unwrap();
    }

    #[test]
    fn canceled_release_cannot_activate_on_a_later_unpaired_keyup() {
        let (document, button, clicks) = button();
        let once = Cell::new(true);
        button
            .on("keyup", move |event| {
                if once.replace(false) {
                    event.prevent_default();
                }
            })
            .unwrap();
        space(&document, KeyEventType::Down);
        space(&document, KeyEventType::Up);
        space(&document, KeyEventType::Up);
        assert_eq!(clicks.get(), 0);
        space(&document, KeyEventType::Down);
        space(&document, KeyEventType::Up);
        assert_eq!(clicks.get(), 1);
    }

    #[test]
    fn panicking_release_callback_cannot_leave_a_stale_activation() {
        let (document, button, clicks) = button();
        let once = Cell::new(true);
        button
            .on("keyup", move |_| {
                if once.replace(false) {
                    panic!("application keyup callback");
                }
            })
            .unwrap();
        space(&document, KeyEventType::Down);
        assert!(catch_unwind(AssertUnwindSafe(|| space(&document, KeyEventType::Up))).is_err());
        button.set_attribute("data-after-panic", "live").unwrap();
        space(&document, KeyEventType::Up);
        assert_eq!(clicks.get(), 0);
        space(&document, KeyEventType::Down);
        space(&document, KeyEventType::Up);
        assert_eq!(clicks.get(), 1);
    }
}

/// What a keydown's default handling did, which decides its keypress.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyDefault {
    /// A listener cancelled the event.
    Cancelled,
    /// A default action consumed the key: focus moved, the caret moved, a
    /// control changed or a scroller scrolled.
    Handled,
    Unhandled,
}

/// The `charCode` of the keypress that follows an unhandled keydown, if
/// any, as Chromium 147.0.7727.50 dispatches it from the platform's
/// character event (keyboard-scroll-v1 `keypress_keys` and
/// `modified_keypress`): a key that commits text without Ctrl or Meta, the
/// space bar, and Enter even with Shift or Ctrl. Escape and Backspace have
/// none. On Linux (X11) Delete has one, carrying the code 127. Enter with Alt
/// or Meta, and Delete with modifiers, are unmeasured and have none.
fn keypress_char_code(
    key_code: i32,
    key: &str,
    committed: Option<&str>,
    is_space: bool,
    modifiers: Modifiers,
) -> Option<i32> {
    if key_code == 13 || key.eq_ignore_ascii_case("enter") {
        return (!modifiers.contains(Modifiers::ALT) && !modifiers.contains(Modifiers::META))
            .then_some(13);
    }
    if key_code == 46 || key.eq_ignore_ascii_case("delete") {
        return (cfg!(target_os = "linux") && modifiers == Modifiers::NONE).then_some(127);
    }
    if modifiers.contains(Modifiers::CTRL) || modifiers.contains(Modifiers::META) {
        return None;
    }
    if is_space {
        return Some(32);
    }
    committed
        .and_then(|text| text.chars().next())
        .map(|character| character as i32)
}

/// The scroll a keydown's default action performs, as Chromium 147's
/// `MapKeyCodeForScroll` (`keyboard_event_manager.cc`) on Windows and Linux:
/// arrows scroll a line on their own physical axis, Page Up and Page Down a
/// page and Home and End the whole document in the block direction. Shift
/// and Meta never scroll, Alt does not scroll here (it is the system key),
/// and Ctrl scrolls only with Home and End.
fn keyboard_scroll(
    key_code: i32,
    key: &str,
    modifiers: Modifiers,
) -> Option<(ScrollButtonDirection, ScrollGranularity)> {
    use ScrollButtonDirection as D;
    use ScrollGranularity as G;
    if modifiers.contains(Modifiers::SHIFT)
        || modifiers.contains(Modifiers::META)
        || modifiers.contains(Modifiers::ALT)
    {
        return None;
    }
    let scroll = match (key_code, key) {
        (38, _) | (_, "ArrowUp") => (D::Up, G::Line),
        (40, _) | (_, "ArrowDown") => (D::Down, G::Line),
        (37, _) | (_, "ArrowLeft") => (D::Left, G::Line),
        (39, _) | (_, "ArrowRight") => (D::Right, G::Line),
        (33, _) | (_, "PageUp") => (D::BlockStart, G::Page),
        (34, _) | (_, "PageDown") => (D::BlockEnd, G::Page),
        (36, _) | (_, "Home") => (D::BlockStart, G::Document),
        (35, _) | (_, "End") => (D::BlockEnd, G::Document),
        _ => return None,
    };
    (!modifiers.contains(Modifiers::CTRL) || scroll.1 == G::Document).then_some(scroll)
}
