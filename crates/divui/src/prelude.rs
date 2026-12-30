//! Convenience prelude for common imports.
//!
//! ```ignore
//! use div::prelude::*;
//! ```

pub use crate::animation_frame::AnimationFrameHandle;
pub use crate::app::{
    App, AppBuilder, AppExitHandle, BackendPreference, HeadlessApp, LogicalSize, RenderOptions,
    WindowOptions,
};
pub use crate::app_spec::AppSpec;
pub use crate::children::Children;
pub use crate::context::{current_document, with_document};
pub use crate::document::{Document, FormData};
pub use crate::element::{Element, WeakElement};
pub use crate::error_boundary::{use_error_boundary, ErrorBoundary, ErrorBoundaryHandle};
pub use crate::events::*;
pub use crate::intersection_observer::{
    IntersectionObserver, IntersectionObserverEntry, IntersectionObserverInit,
};
pub use crate::keyboard::Key;
pub use crate::node::{Node, NodeType};
pub use crate::node_ref::{create_node_ref, NodeRef};
pub use crate::panics::PanicPolicy;
pub use crate::pointer::{
    Buttons, MouseInfo, Point, PointerId, PointerInfo, PointerInput, PointerInputKind, PointerType,
};
pub use crate::renderer::{DynChild, For, Show};
pub use crate::reported_error::ReportedError;
pub use crate::resize_observer::{
    ResizeObserver, ResizeObserverBox, ResizeObserverEntry, ResizeObserverSize,
};
pub use crate::scoped_style::ScopedStyle;
pub use crate::scroll_button::{
    ScrollButton, ScrollButtonAvailability, ScrollButtonDirection, ScrollButtonState,
    ScrollSnapStrictness,
};
pub use crate::style::*;
pub use crate::text_node::{TextNode, WeakTextNode};
pub use crate::typed_style::*;
pub use crate::view_node::{mount_view, IntoView, ViewNode};
pub use crate::virtual_list::{
    create_virtual_list, RowAlign, VirtualFor, VirtualList, VirtualListOptions,
};
pub use crate::window::{Close, WindowHandle, WindowKey, WindowSpec};
pub use crate::ElementTag;
pub use crate::FocusOptions;
pub use crate::StylePreset;
pub use crate::{expect_context, provide_context, use_context};
pub use crate::{
    AccessibilityAction, AccessibilityLive, AccessibilityRelation, AccessibilityRole, EditCommand,
    EngineOptions, RangeSelectionMode, RasterBackend, RasterConfiguration, RasterPixelGeometry,
    ScrollMetrics, SelectionDirection, TextDirection, TextEdging, TextHinting,
    TextRasterConfiguration, TextUnit, ViewportAuthority, ViewportMetrics,
};
pub use div_macros::{component, css, style, stylesheet, view};
pub use div_text::{
    FontAxisRange, FontCollection, FontFaceDescriptor, FontFaceHandle, FontFeatureDefault,
    FontMetricOverrides, FontPaletteBase, FontPaletteEntryOverride, FontPaletteHandle,
    FontPaletteValuesDescriptor, FontStyleRange, FontUnicodeRange, HyphenationDictionaryHandle,
    HyphenationRegistry,
};

// Reactive primitives
pub use crate::effect::{batch, create_effect, untrack};
pub use crate::runtime::{EffectId, ScopeId, SignalId};
pub use crate::scope::{create_scope, dispose_scope, on_cleanup};
pub use crate::signal::{create_memo, create_signal, Memo, Signal};
