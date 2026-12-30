//! # Div
//!
//! A framework for desktop apps in Rust, over Div's own engine. The engine is
//! written in Rust and draws with Skia, a C++ library.
//! Application interaction uses Rust callbacks and native [`Document`] and
//! [`Element`] methods. Browser-like element behavior needed by applications
//! belongs in this public native Rust API. Div does not execute JavaScript
//! or expose browser script bindings.
//!
//! ```no_run
//! use div::prelude::*;
//!
//! # fn main() -> Result<(), Error> {
//! let count = create_signal(0_i32);
//! let app = App::builder()
//!     .title("Div")
//!     .size(LogicalSize::new(800.0, 600.0))
//!     .backend(BackendPreference::Auto)
//!     .build()?;
//!
//! app.run(move || view! {
//!     <button
//!         style:display={Display::Flex}
//!         style:padding="8px 16px"
//!         on:click={move |_| count.update(|value| *value += 1)}
//!     >
//!         {count.get()}
//!     </button>
//! })?;
//! # Ok(())
//! # }
//! ```
//!
//! ## Reactive primitives
//!
//! | Primitive | Purpose |
//! |-----------|---------|
//! | [`Signal`] | Readable/writable reactive value |
//! | [`Memo`] | Cached derived value |
//! | [`create_effect`] | Side-effect that re-runs on dependency changes |
//! | [`batch`] | Defer effect execution across multiple updates |
//! | [`create_scope`] | Group effects for batch disposal |
//! | [`dispose_scope`] | Tear down a scope and its children |
//! | [`on_cleanup`] | Register a cleanup callback in the current scope |
//!
//! ## Native document and element handles
//!
//! | Type | Purpose |
//! |------|---------|
//! | [`Document`] | Native retained document and rendering context |
//! | [`Element`] | A node in the retained document tree |
//! | [`Node`] | An element or text node, for walking and editing children with the DOM's rules |
//! | [`TextNode`] | Native text data that can be created, edited, attached, and moved |
//! | [`AnimationFrameHandle`] | A callback from [`Document::request_animation_frame`], run at the next frame |
//! | [`ListenerHandle`] | One event listener from [`Element::on`] or [`Element::on_with`], removable on its own |
//! | [`ListenerOptions`] | `capture`, `once` and `passive`, as the web's `AddEventListenerOptions` |
//! | [`WheelDeltaMode`] | The unit of a wheel event's deltas, as the web's `WheelEvent.deltaMode` |
//! | [`PointerInput`] | One input from a mouse, pen or touch, for [`Document::dispatch_pointer_input`] |
//! | [`PointerInfo`] | A pointer event's data, as the web's `PointerEvent`, from [`Event::pointer_info`] |
//! | [`MouseInfo`] | A mouse event's data, as the web's `MouseEvent`, from [`Event::mouse_info`] |
//! | [`PointerId`] | A pointer's id; the mouse is [`PointerId::MOUSE`], as in Chromium |
//! | [`Buttons`] | The pressed buttons, as the web's `MouseEvent.buttons` bits |
//! | [`ClickCounter`] | Counts repeated clicks for `detail`, by Chromium's Windows or Linux rule |
//! | [`DoubleClickSettings`] | A platform's double-click time and box, for [`ClickCounter`] |
//! | [`TapCounter`] | Counts repeated touch taps, as Chromium's gesture detector |
//! | [`ResizeObserver`] | Calls back when observed elements' boxes change size |
//! | [`ReportedError`] | An error a document reports to [`Document::on_error`] |
//!
//! ## View system
//!
//! | Type / Macro | Purpose |
//! |--------------|---------|
//! | [`view!`] | JSX-like declarative UI macro |
//! | [`style!`] | CSS declaration block compiled to a typed [`Style`] |
//! | [`component`] | Attribute macro to define a component |
//! | [`ViewNode`] | A renderable node in the UI tree |
//! | [`IntoView`] | Trait for converting values into view nodes |
//! | [`mount_view`] | Mount a view node onto a parent element |
//! | [`with_document`] | Set the render context document |
//! | [`current_document`] | Access the current render context document |

//! Div does not embed a browser or run JavaScript. Tags such as `iframe`,
//! `audio`, `object` and `embed` do not load pages or play media. A `video`
//! shows the frames that the application gives it ([`video`]).
//!
//! ## Build and mount a styled component
//!
//! A document does not require a desktop backend. Adopt styles once, build
//! the view inside a document context, then mount it in that document:
//!
//! ```
//! use div::prelude::*;
//! use div::{component, css, style, stylesheet, with_document};
//!
//! stylesheet!(theme {
//!     .heading { color: rgb(37, 99, 235) }
//! });
//!
//! #[component]
//! fn Heading(title: String) -> ViewNode {
//!     let space = style!("padding: 8px 16px");
//!     let local = css!("&:hover { opacity: 0.9 }");
//!     view! {
//!         <h1 class="heading" style={space}>
//!             <span class={local}>{title}</span>
//!         </h1>
//!     }
//! }
//!
//! # fn main() -> Result<(), Error> {
//! let doc = Document::new(360, 180)?;
//! doc.adopt_stylesheet(&theme::SHEET)?;
//! let heading = with_document(&doc, || view! { <Heading title="Notes" /> });
//! div::mount_view(&doc.body(), heading);
//! assert_eq!(doc.body().text_content()?, "Notes");
//! # Ok(())
//! # }
//! ```

#![deny(missing_docs)]

extern crate self as div;

// ─── Reactive runtime modules ───────────────────────────────

mod accessibility_actions;
pub mod effect;
mod reactive_context;
pub mod runtime;
pub mod scope;
#[cfg(test)]
mod scope_cost;
pub mod signal;

// ─── DOM wrapper modules ────────────────────────────────────

#[doc(hidden)]
#[path = "attribute.rs"]
pub mod __attribute;
mod animation_frame;
pub use __attribute::{AttributeValue, ClassValue};
pub use animation_frame::AnimationFrameHandle;
mod error_boundary;
mod error_text;
#[cfg(feature = "testing")]
mod lifecycle_counts;
mod listener_store;
mod mac_keys;
mod panics;
mod reported_error;
mod startup;
pub use startup::run_main;
mod resource_provider;
mod teardown;
mod text_replacement;
mod view_traversal;
pub use error_boundary::{use_error_boundary, ErrorBoundary, ErrorBoundaryHandle};
pub use panics::PanicPolicy;
pub use reported_error::ReportedError;
mod focus_keys;
mod focus_options;
pub use focus_options::FocusOptions;
mod resize_observer;
pub use resize_observer::{
    ResizeObserver, ResizeObserverBox, ResizeObserverEntry, ResizeObserverSize,
};
mod intersection_observer;
pub use intersection_observer::{
    IntersectionObserver, IntersectionObserverEntry, IntersectionObserverInit,
};
mod animation_timeline;
mod selector_search;
pub use animation_timeline::AnimationTimelineBinding;
mod media_query_list;
pub use media_query_list::{MediaQueryList, MediaQueryListEvent};

mod access_key;
mod backdrop;
pub mod canvas;
#[cfg(any(
    test,
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
mod caret_blink;
pub mod click_count;
mod date_fields;
mod details_element;
mod dialog_element;
mod dom_exception;
mod drag_drop;
mod find;
mod popover_element;
mod search_field;
mod select_keys;
pub use dom_exception::DomException;
pub use drag_drop::{DataTransfer, DroppedFile};
pub use find::FindOptions;
pub mod document;
pub mod element;
mod element_names;
pub mod events;
mod image;
mod image_decoding;
mod image_element;
mod image_source;
mod image_source_set;
mod keyboard;
mod live_css_macro;
pub mod native_popup;
pub use native_popup::{FieldMenu, FieldMenuCommand, FileChooserRequest};
mod node;
mod node_ref;
mod sha256;
#[doc(hidden)]
pub use node_ref::{__call_ref, __forward_ref};
pub use node_ref::{create_node_ref, ElementRef, NodeRef};
pub mod pointer;
mod printing;
pub use printing::{
    LinkTarget, PageBitmap, PageMargins, PrintOptions, PrintedDocument, PrintedLink, PrintedPage,
    PrintedText,
};
mod runtime_style;
mod scoped_style;
pub mod scroll_button;
pub mod selection;
pub mod style;
mod style_preset;
pub mod text_geometry;
pub mod text_node;

// ─── View system modules ────────────────────────────────────

#[doc(hidden)]
#[path = "view_child.rs"]
pub mod __view_child;
mod children;
pub mod context;
mod presence;
pub(crate) mod region;
pub use presence::{use_presence, Presence, PresenceFor, PresenceHold, PresenceMode, PresenceShow};
pub use region::Region;
pub mod renderer;
pub mod view_node;

mod generated_style_setters;

// ─── Application shell ─────────────────────────────────────

pub mod app;
mod app_spec;
pub mod clipboard;
mod clipboard_commands;
#[cfg(feature = "menu")]
mod context_menu;
#[cfg(feature = "dialog")]
pub mod dialog;
#[cfg(feature = "drawing-bench")]
#[doc(hidden)]
pub mod drawing_bench;
#[cfg(feature = "http")]
pub mod http;
#[cfg(feature = "menu")]
pub mod menu;
#[cfg(feature = "menu")]
mod menu_bar;
#[cfg(all(
    feature = "notification",
    any(target_os = "linux", target_os = "macos", target_os = "windows")
))]
pub mod notification;
pub mod paths;
mod png_frame;
#[cfg(feature = "async")]
mod resource;
pub mod shell;
#[cfg(feature = "async")]
pub mod task;
#[cfg(feature = "testing")]
pub mod testing;
#[cfg(feature = "tray")]
pub mod tray;
pub mod video;
mod viewport;
mod virtual_list;
pub use virtual_list::{
    create_virtual_list, RowAlign, VirtualFor, VirtualList, VirtualListOptions,
};
#[cfg(feature = "websocket")]
pub mod websocket;
pub mod window;
mod window_focus;

/// Convenience prelude for common imports.
pub mod prelude;

#[cfg(feature = "live-css")]
#[doc(hidden)]
#[path = "live_css.rs"]
pub mod __live_css;
#[cfg(feature = "live-css")]
use __live_css as live_css;

// ─── Re-exports: reactive primitives ────────────────────────

pub use effect::{batch, create_effect, untrack};
pub use reactive_context::{expect_context, provide_context, use_context};
#[cfg(feature = "async")]
pub use resource::{create_resource, Resource};
pub use runtime::{EffectId, ScopeId, SignalId};
pub use scope::{__create_scope_in, __current_scope};
pub use scope::{create_scope, dispose_scope, on_cleanup};
#[cfg(feature = "async")]
pub use signal::SignalSender;
pub use signal::{create_memo, create_signal, Memo, Signal};

// ─── Re-exports: DOM wrappers ───────────────────────────────

pub use canvas::{
    CanvasRenderingContext2d, CanvasRenderingContext2dSettings, FrameLoop, HtmlCanvasElement,
    PredefinedColorSpace,
};
pub use click_count::{ClickCountRule, ClickCounter, ClickInput, DoubleClickSettings, TapCounter};
pub use div_dom::{AttributeNamespace, ElementTag, Namespace};
pub use document::{Document, FormData};
pub use element::{Element, WeakElement};
pub use events::{
    AnimationEventInfo, Event, EventPhase, InputEventInfo, InputType, KeyEventType, ListenerHandle,
    ListenerOptions, Modifiers, MouseButton, MouseEventType, WheelDeltaMode,
};
pub use keyboard::{Key, KeyLocation};
pub use node::{Node, NodeType};
pub use pointer::{
    Buttons, MouseInfo, Point, PointerId, PointerInfo, PointerInput, PointerInputKind, PointerType,
};
pub use scoped_style::ScopedStyle;
pub use scroll_button::{
    ScrollButton, ScrollButtonAvailability, ScrollButtonDirection, ScrollButtonState,
    ScrollSnapStrictness,
};
pub use selection::{Selection, SelectionPoint, SelectionType};
pub use style::{Bitmap, Error, Rect};
pub use style_preset::{StylePreset, UserAgentStyle};
pub use text_geometry::CaretPosition;
pub use text_node::{TextNode, WeakTextNode};
pub use viewport::VisibilityState;

/// Canonical typed style values shared with the engine, macro, and C schema.
pub mod typed_style {
    pub use div_style::*;
}
pub use div_engine::AriaNotifyPriority;
pub use div_style::media_query::{ColorScheme, ContrastPreference};
pub use div_style::ForcedColors;
pub use div_style::{ComputedStyle, Style, StyleProperty, StyleValue};
pub use div_text::{
    AppliedPlatformFontSettings, AppliedSkFontSettings, FontFaceSourceInfo, FontInstantiation,
    FontProviderConstruction, FontRenderHintStyle, FontRenderPreference, FontRenderQueryIntent,
    FontRenderStyle, FontSelectionOrigin, FontSelectionSource,
};
pub use div_text::{
    FontAxisRange, FontCollection, FontCollectionError, FontCollectionStats, FontContainerFormat,
    FontFaceDescriptor, FontFaceHandle, FontFaceInfo, FontFeatureDefault, FontMetricOverrides,
    FontPaletteBase, FontPaletteEntryOverride, FontPaletteHandle, FontPaletteValuesDescriptor,
    FontStyleRange, FontUnicodeRange, HyphenationDictionaryHandle, HyphenationRegistry,
    HyphenationRegistryError,
};

// ─── Re-exports: view system ────────────────────────────────

pub use children::Children;
pub use context::{current_document, with_document};
pub use renderer::{DynChild, For, Show};
#[doc(hidden)]
pub use teardown::__built;
pub use view_node::{__component, __forward_listener};
#[doc(hidden)]
#[path = "props.rs"]
pub mod __props;
pub use view_node::{mount_view, IntoView, ViewNode};

// ─── Re-exports: application shell ─────────────────────────

pub use app::{
    App, AppBuilder, AppExitHandle, BackendPreference, HeadlessApp, LogicalSize, RenderOptions,
    WindowOptions,
};
pub use app_spec::AppSpec;
pub use div_engine::{
    AccessibilityAction, AccessibilityLive, AccessibilityNode, AccessibilityNodeId,
    AccessibilityPlatformAction, AccessibilityRelation, AccessibilityRole,
    AccessibilityScrollDirection, AccessibilityTreeUpdate, AnimationAttachmentSnapshot,
    AnimationEvent, AnimationEventKind, AnimationId, AnimationResolvedTimelineRanges,
    AnimationState, AnimationTimelineSnapshot, AnimationTimelineSource, ControlAdjustment,
    EditCommand, EngineError, EngineOptions, FocusOrigin, PhaseTimes, PointerEventKind,
    RangeSelectionMode, RasterBackend, RasterConfiguration, RasterPixelGeometry, ScrollAlignment,
    ScrollAnimationId, ScrollIntoViewContainer, ScrollIntoViewOptions, ScrollMetrics,
    ScrollToBehavior, SelectionDirection, TextDirection, TextEdging, TextHinting,
    TextRasterConfiguration, TextUnit, Validity, ViewportAuthority, ViewportMetrics,
    ViewportMetricsError,
};
pub use div_engine::{StyleSheetError, StyleSheetId};
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
pub use div_platform::{KeyboardInput, PlatformEvent};
pub use div_style::stylesheet::StyleSheet;
pub use image::Image;
pub use image_element::ImageDecode;
#[cfg(all(
    feature = "notification",
    any(target_os = "linux", target_os = "macos", target_os = "windows")
))]
pub use notification::{Notification, NotificationOptions, NotificationPermission};
pub use shell::system_time_zone;

// ─── Re-exports: proc macros ────────────────────────────────

pub use div_macros::{component, css, style, stylesheet, view};

#[cfg(test)]
mod dialog_oracle_tests;
#[cfg(test)]
mod form_association_tests;
#[cfg(test)]
mod tests;
