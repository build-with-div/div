//! Retained, thread-affine Div document engine.

mod accessibility;
mod accessibility_nodes;
mod accessibility_tree;
mod accessible_name;
mod active_chain;
mod anchored_boxes;
mod animation;
mod animation_event_queue;
mod animation_store;
mod animation_timeline;
mod announcements;
mod aria;
mod authored_attributes;
mod authored_source;
mod base_sheets;
mod blockify;
mod box_geometry;
mod browser_controls;
mod canvas_element;
mod canvas_focus;
mod client_geometry;
mod compositor_scene;
mod container_queries;
mod contextual_values;
mod control_geometry;
mod counter_style_sheets;
mod css_animations;
mod css_images;
mod css_timelines;
mod custom_properties;
mod date_fields;
mod dialog;
mod element_dimensions;
mod focus_navigation;
mod focus_visible;
mod font_face_sheet;
mod font_size_defaults;
mod forced_style;
mod foreign_elements;
mod form_pseudo_classes;
mod form_validation;
mod forms;
mod generated_boxes;
mod hit_geometry;
mod hit_map;
mod hit_order;
mod html_hints;
mod image;
mod image_fallback;
mod image_playback;
mod initial_color;
mod reported_invalid;
mod static_text_runs;
mod subtree_walk;
pub use announcements::AriaNotifyPriority;
pub use css_images::LoadedImage;
pub use div_paint::data_url::{data_url_bytes, percent_decode, strip_scheme};
#[doc(hidden)]
pub use div_paint::RecordingReuseMode;
pub use image::{image_as_icon, probe_image, DecodeRequest, DecodedPicture, ImageFile};
pub use image_fallback::MissingImage;
mod ink_changes;
mod interaction;
mod keyboard_scroll;
mod native_pickers;
pub use native_pickers::{day_date, day_number, week_of_year, RangeMove, SelectRow};
mod cursor_auto;
mod datalist;
mod details_summary;
mod find_text;
mod fixed_backgrounds;
mod html_clean;
mod html_paste;
mod html_serialize;
mod html_tokens;
mod html_tree;
mod inert_attribute;
mod search_field;
pub use datalist::Suggestion;
pub use html_clean::{clean_html, html_of, parse_clean_html, parse_html, HtmlNode};
pub use html_paste::{arrange_for_paste, PasteContent};
pub use html_serialize::escape_html;
mod intersection;
mod links;
mod list_scroll;
mod mac_editing;
mod match_media;
mod node_tree;
mod offset_metrics;
mod page_boxes;
mod page_layout;
mod page_selection;
mod page_text;
mod paragraph_moves;
mod pending_restyles;
mod popover;
mod print;
mod print_links;
mod printed_text;
mod progress_motion;
mod range_drag;
mod removed_nodes;
mod rendered_text;
mod replaced_sheet;
mod resize_observation;
mod retained_sizes;
mod rule_cascade;
mod runtime_style;
pub use list_scroll::ListBoxes;
mod scroll_bar_press;
mod scroll_button;
mod scroll_chain;
mod scroll_dependencies;
mod scroll_into_view;
mod scroll_motion;
mod scroll_notifications;
mod scroll_overflow;
mod select_choice;
mod select_input;
mod select_keys;
mod selected_paint;
mod selection_html;
mod selector_match;
mod selector_search;
mod sibling_index;
mod sibling_rules;
mod starting_style;
mod state_restyle;
mod svg_html;
mod svg_presentation;
mod table_spans;
mod text_caret;
mod text_entry;
mod text_range;
mod text_runs;
mod textarea_value;
mod top_layer;
mod tree_answers;
mod unplaced_styles;
mod video_element;
mod window_focus;
mod zoom;
use rule_cascade::SelectorChange;

pub use scroll_button::{
    ScrollButtonAvailability, ScrollButtonDirection, ScrollButtonState, ScrollSnapStrictness,
};

pub use canvas_element::{CanvasContextSettings, CanvasSource};
pub use div_paint::PageBitmap;
pub use focus_navigation::FocusAfterPress;
pub use form_validation::Validity;
pub use forms::{ClickActivation, EnterKeyAction, ImplicitSubmission};
pub use intersection::{
    IntersectionGeometry, IntersectionMargin, IntersectionMargins, IntersectionQuery,
};
pub use keyboard_scroll::ScrollGranularity;
pub use match_media::MediaQueryListId;
pub use offset_metrics::OffsetMetrics;
pub use popover::{PopoverMode, PopoverState, PopoverTargetAction, PopoverValidity};
pub use print::{PageMargins, PrintOptions, PrintedDocument, PrintedPage, PrintedText};
pub use print_links::{LinkTarget, PrintedLink};
pub use resize_observation::{LogicalBoxSize, ResizeObservation};
pub use rule_cascade::{StyleSheetError, StyleSheetId};
pub use scroll_notifications::ScrollNotification;
pub use video_element::{VideoPicture, VideoPoster};

pub use scroll_bar_press::ScrollBarInput;
pub use scroll_into_view::{ScrollAlignment, ScrollIntoViewContainer, ScrollIntoViewOptions};
pub use scroll_motion::ScrollToBehavior;
pub use selector_match::SelectorMatchError;

pub use accessibility::{
    AccessibilityAction, AccessibilityActionData, AccessibilityActionRequest, AccessibilityLive,
    AccessibilityNode, AccessibilityNodeId, AccessibilityPlatformAction, AccessibilityRelation,
    AccessibilityRole, AccessibilityScrollDirection, AccessibilityToggled, AccessibilityTreeUpdate,
};

#[doc(hidden)]
pub use div_paint::image_resource::decoded_image_cache_entries;

pub use animation_timeline::{
    AnimationAttachmentSnapshot, AnimationResolvedTimelineRanges, AnimationTimelineSnapshot,
};

pub use animation::{
    AnimationEvent, AnimationEventKind, AnimationId, AnimationState, AnimationTimeline,
    AnimationTimelineSource, ScrollAnimationId,
};
pub use animation_event_queue::{AnimationEventQueue, ANIMATION_EVENT_QUEUE_LIMIT};
pub use css_animations::{CssAnimationEvent, CssAnimationEventKind};

pub use interaction::{
    ActivationResult, CaptureChange, CheckableActivation, ControlAdjustment, ControlState,
    EditCommand, EventPhase, EventRoute, FocusOrigin, PointerEventKind, PointerUpdate,
    RangeSelectionMode, RouteStep, SelectionDirection, TextDirection, TextUnit, MOUSE_POINTER_ID,
};

pub use page_selection::{
    HostEditKind, HostMove, HostMovePlan, PagePoint, PagePress, PageSelection, SelectionMove,
};
pub use text_caret::CaretMove;
pub use text_entry::{TextEdit, TextEntry};
pub use window_focus::FocusLeft;

use authored_source::NativeStyleSource;
use box_geometry::{BoxRects, NodeTable};
use div_compositor::{SceneGeneration, SceneRect, SceneSnapshot};
use div_dom::{
    AttributeNamespace, Document as NativeDocument, ElementTag, FormControlRole, NodeId,
    PseudoElementKind, ReplacedContent, ReplacedResourceKind,
};
pub use div_geometry::{
    RasterBackend, RasterConfiguration, RasterPixelGeometry, TextEdging, TextHinting,
    TextRasterConfiguration, ViewportAuthority, ViewportMetrics, ViewportMetricsError,
};
use div_layout::Fragment;
use div_paint::record_fragment_with_program;
use div_style::{
    apply_to_computed, AuthoredStyleContribution, AuthoredStyleDeclarations, CanonicalStyleField,
    Color, ComputedStyle, Display, ImageResourceId, InvalidationClass, PseudoStyleTarget,
    RendererInternalStyleValue, RendererStyleValue, Style, StyleProperty, StyleValue,
};
pub use div_text::{
    FontAxisRange, FontCollection, FontCollectionError, FontCollectionStats, FontContainerFormat,
    FontFaceDescriptor, FontFaceHandle, FontFaceInfo, FontFeatureDefault, FontMetricOverrides,
    FontPaletteBase, FontPaletteEntryOverride, FontPaletteHandle, FontPaletteValuesDescriptor,
    FontStyleRange, FontUnicodeRange, HyphenationDictionaryHandle, HyphenationRegistry,
    HyphenationRegistryError,
};
use hit_geometry::WorldTransform;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

static NEXT_DOCUMENT_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NodeHandle {
    document: u64,
    index: u32,
    generation: u32,
}

/// The unit of wheel deltas given to [`Engine::scroll_wheel_by`], as the
/// DOM's `WheelEvent.deltaMode`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum WheelGranularity {
    /// CSS pixels.
    #[default]
    Pixel,
    /// Lines of 40 CSS pixels.
    Line,
    /// Pages: 87.5% of the smaller of the scroller and the viewport.
    Page,
}

/// Owned, resolved dimensions of an element's scrolling area, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollMetrics {
    pub client_width: f64,
    pub client_height: f64,
    pub scroll_width: f64,
    pub scroll_height: f64,
}

impl NodeHandle {
    pub fn document_id(self) -> u64 {
        self.document
    }
    pub fn index(self) -> u32 {
        self.index
    }
    pub fn generation(self) -> u32 {
        self.generation
    }
    pub fn downgrade(self) -> WeakNode {
        WeakNode(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WeakNode(NodeHandle);

/// Non-author DOM state used by deterministic renderer fixtures. Style
/// declarations are intentionally excluded and must use `set_property` or
/// `set_renderer_style`.
#[doc(hidden)]
#[derive(Debug, Clone)]
pub enum RendererNodeState {
    Text(Option<String>),
    Replaced(Option<ReplacedContent>),
    TableColumnSpan(u32),
    TableRowSpan(u32),
    FormControl(Option<FormControlRole>),
    FormControlDisabled(bool),
    FormControlNativeAppearance(bool),
    EmbeddedDocument(Option<ImageResourceId>),
    EmbeddedCanvasColor(Option<Color>),
    ScrollLeft(f32),
    ScrollTop(f32),
    ScrollMarkerInactiveBackground(Option<Color>),
    SvgForeignObject(bool),
}

impl WeakNode {
    pub fn upgrade(self, engine: &Engine) -> Result<NodeHandle, EngineError> {
        engine.resolve(self.0)?;
        Ok(self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    InvalidViewport,
    WrongDocument,
    StaleHandle,
    RootRemoval,
    Cycle,
    /// The tree cannot take this node here (the DOM's
    /// `HierarchyRequestError`), as [`EngineError::Cycle`] is for a node
    /// that would contain itself.
    Hierarchy(&'static str),
    AlreadyAttached,
    DetachedParent,
    InvalidSibling,
    PropertyType {
        property: StyleProperty,
    },
    UnknownResource,
    InvalidInput(&'static str),
    InvalidSelection,
    NotAControl,
    NotEditable,
    NotFocusable,
    /// `setPointerCapture` or `releasePointerCapture` named a pointer that
    /// is not active (the DOM's `NotFoundError`).
    PointerNotFound,
    /// `setPointerCapture` on a node that is not connected (the DOM's
    /// `InvalidStateError`).
    PointerCaptureDisconnected,
    /// A dialog cannot open in its current state (the DOM's
    /// `InvalidStateError`), with Blink's message.
    InvalidState(&'static str),
    Render(String),
    Font(FontCollectionError),
    Hyphenation(HyphenationRegistryError),
    AllocationFailure,
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AllocationFailure => f.write_str("unable to allocate owned Engine data"),
            Self::InvalidViewport => f.write_str("viewport dimensions must be positive"),
            Self::WrongDocument => {
                f.write_str("the node belongs to another document; make it in this one")
            }
            Self::StaleHandle => f.write_str(
                "the node was removed from its document and cannot be used again; `detach` \
                     takes a node out and keeps it",
            ),
            Self::RootRemoval => f.write_str("the document root cannot be removed"),
            Self::Cycle => f.write_str("tree mutation would create a cycle"),
            Self::Hierarchy(message) => f.write_str(message),
            Self::AlreadyAttached => {
                f.write_str("the node already has a parent; detach it before inserting it again")
            }
            Self::DetachedParent => f.write_str("parent is detached"),
            Self::InvalidSibling => f.write_str("reference node is not a child of the parent"),
            Self::PropertyType { property } => {
                write!(f, "wrong value type for `{}`", property.metadata().css_name)
            }
            Self::UnknownResource => f.write_str("resource does not belong to this document"),
            Self::InvalidInput(message) => f.write_str(message),
            Self::InvalidSelection => f.write_str("selection is outside the control value"),
            Self::NotAControl => f.write_str("node is not a form control"),
            Self::NotEditable => f.write_str("control is not editable"),
            Self::NotFocusable => f.write_str("node is not focusable"),
            Self::PointerNotFound => f.write_str("no active pointer has this id"),
            Self::PointerCaptureDisconnected => {
                f.write_str("pointer capture needs a connected node")
            }
            Self::InvalidState(message) => f.write_str(message),
            Self::Render(value) => write!(f, "render failed: {value}"),
            Self::Font(value) => write!(f, "font registration failed: {value}"),
            Self::Hyphenation(value) => write!(f, "hyphenation dictionary failed: {value}"),
        }
    }
}

impl std::error::Error for EngineError {}

impl From<div_style::AnimationError> for EngineError {
    fn from(value: div_style::AnimationError) -> Self {
        match value {
            div_style::AnimationError::AllocationFailure => Self::AllocationFailure,
            error => Self::Render(error.to_string()),
        }
    }
}

impl From<ViewportMetricsError> for EngineError {
    fn from(_: ViewportMetricsError) -> Self {
        Self::InvalidViewport
    }
}

impl From<FontCollectionError> for EngineError {
    fn from(value: FontCollectionError) -> Self {
        Self::Font(value)
    }
}

impl From<HyphenationRegistryError> for EngineError {
    fn from(value: HyphenationRegistryError) -> Self {
        Self::Hyphenation(value)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LifecycleStats {
    pub layouts: u64,
    pub paints: u64,
    pub scenes: u64,
}

/// Time spent in each phase of [`Engine::update`] since the last
/// [`Engine::take_phase_times`]: what a frame costs, split by phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PhaseTimes {
    /// Font synchronisation and pending selector restyles.
    pub style: std::time::Duration,
    /// Layout, including relayouts for clamped scroll offsets and snapping.
    pub layout: std::time::Duration,
    /// Recording the paint program.
    pub paint_recording: std::time::Duration,
    /// Building the retained scene from the recording.
    pub scene: std::time::Duration,
    /// Everything else in `update`: hit testing, scroll buttons, animations.
    pub other: std::time::Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct EngineOptions {
    pub raster_configuration: RasterConfiguration,
}

/// Counts of document-owned objects used by leak and soak qualification.
///
/// `handle_slots` is retained capacity and may include reusable vacant slots;
/// `live_nodes` is the number of currently valid node handles.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EngineObjectCounts {
    pub live_nodes: usize,
    pub arena_nodes: usize,
    pub reusable_arena_nodes: usize,
    pub handle_slots: usize,
    pub vacant_handle_slots: usize,
    pub controls: usize,
    pub semantic_overrides: usize,
    pub animations: usize,
    pub scroll_animations: usize,
    pub image_resources: usize,
    pub font_faces: usize,
    pub cached_font_instances: usize,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DirtyGenerations {
    pub tree: u64,
    pub intrinsic: u64,
    pub layout: u64,
    pub paint: u64,
    pub compositing: u64,
    pub accessibility: u64,
}

#[derive(Clone)]
struct Slot {
    generation: u32,
    node: Option<NodeId>,
    /// `stats.layouts` when the node was created: until it changes, the
    /// retained layout cannot name the node.
    created_at_layout: u64,
    native_source: NativeStyleSource,
    authored: rule_cascade::StoredDeclarations,
    /// No before-change style until this element is rendered.
    unrendered: bool,
    css_visit: css_animations::Visit,
    /// The parsed `style` attribute, if the element has one.
    style_attribute: Option<Arc<rule_cascade::StyleAttribute>>,
    extra: Option<Box<SlotExtras>>,
}

/// Only a node with presentational hints, a pseudo style or an
/// animation needs this storage. Ordinary cascade reads leave it absent.
#[derive(Clone, Default)]
struct SlotExtras {
    /// Presentational hints, which rank below every author rule.
    presentational_hints: rule_cascade::StoredDeclarations,
    authored_pseudo: Option<Arc<[Option<Style>; 4]>>,
    // The current unanimated computed source is distinct from presentation.
    // It survives inactive/forwards-filled effects until the final owner leaves.
    animation_base_style: Option<ComputedStyle>,
    animation_properties: Option<Arc<BTreeSet<u16>>>,
}

impl std::ops::Deref for Slot {
    type Target = SlotExtras;
    fn deref(&self) -> &Self::Target {
        static EMPTY: SlotExtras = SlotExtras {
            presentational_hints: rule_cascade::StoredDeclarations::EMPTY,
            authored_pseudo: None,
            animation_base_style: None,
            animation_properties: None,
        };
        self.extra.as_deref().unwrap_or(&EMPTY)
    }
}

impl std::ops::DerefMut for Slot {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.extra.get_or_insert_default()
    }
}

#[derive(Debug, Clone)]
struct HitClip {
    width: f32,
    height: f32,
    clip_x: bool,
    clip_y: bool,
    radii: [(f32, f32); 4],
    structural_projection: Option<Arc<div_layout::AuthoredProjection>>,
    /// A `clip-path` reference, in the same coordinates.
    region: Option<Box<div_paint::BoxClipRegion>>,
}

impl HitClip {
    fn contains(&self, x: f32, y: f32) -> bool {
        if let Some(region) = &self.region {
            region.contains(x, y)
        } else if self.clip_x && self.clip_y {
            rounded_rect_contains(x, y, self.width, self.height, self.radii)
        } else {
            (!self.clip_x || (x >= 0.0 && x < self.width))
                && (!self.clip_y || (y >= 0.0 && y < self.height))
        }
    }
}

#[derive(Debug, Clone)]
struct HitEntry {
    node: NodeId,
    world_to_local: hit_geometry::StoredWorld,
    width: f32,
    height: f32,
    /// Shared by the entries that no further clip separates.
    clips: hit_geometry::ClipList,
    /// Whether the box itself takes the hit; the shapes of an outer `svg`
    /// may take one where it does not.
    takes_hits: bool,
    outer_svg: bool,
    /// The outer `svg` and the `foreignObject` this box is in.
    svg_html: Option<(NodeId, NodeId)>,
    /// Entries with greater keys lie above.
    key: Arc<[(i32, bool, usize)]>,
}

#[derive(Debug, Clone, Copy, Default)]
struct DirtyState {
    layout: bool,
    paint: bool,
    /// Something is drawn in another color, and that is all of it.
    ink: bool,
    /// Boxes scrolled, and that is all of it. Their transforms, clips and
    /// scroll ranges are the same.
    scrolled: bool,
    compositing: bool,
    accessibility: bool,
    hit_test: bool,
}

impl DirtyState {
    fn visual(self) -> bool {
        self.layout || self.scrolled || self.restyled()
    }

    /// Whether a style may differ in the same layout.
    fn restyled(self) -> bool {
        self.ink || self.may_move_ink()
    }

    /// Whether transforms, clips or scroll ranges may differ in the same
    /// layout.
    fn may_move_ink(self) -> bool {
        self.paint || self.compositing
    }
}

/// Which nodes changed since the last recording, for recording reuse
/// (RFC 0006 A4). A change that is not attributed to nodes, or that
/// changes the tree's structure, allows no reuse.
#[derive(Debug, Default)]
struct PaintChanges {
    unattributed: bool,
    structural: bool,
    nodes: Vec<NodeId>,
    /// The same nodes, to find one among many.
    noted: std::collections::HashSet<NodeId>,
}

impl PaintChanges {
    fn note(&mut self, class: InvalidationClass, node: Option<NodeId>) {
        match class {
            InvalidationClass::Accessibility => return,
            InvalidationClass::Subtree => self.structural = true,
            _ => {}
        }
        match node {
            // Such a recording reuses nothing, whatever the nodes are.
            Some(_) if self.structural || self.unattributed => {}
            Some(node) => {
                if self.noted.insert(node) {
                    self.nodes.push(node);
                }
            }
            None => self.unattributed = true,
        }
    }

    fn take(&mut self) -> div_paint::RecordingChanges {
        let changes = std::mem::take(self);
        if changes.structural {
            div_paint::RecordingChanges::Unknown(div_paint::FullRecordReason::Structure)
        } else if changes.unattributed {
            div_paint::RecordingChanges::Unknown(div_paint::FullRecordReason::Unattributed)
        } else {
            div_paint::RecordingChanges::Nodes(changes.nodes)
        }
    }
}

/// Owns all mutable state for one UI document. `Engine` is deliberately
/// `!Send` and `!Sync`; immutable `SceneSnapshot`s may cross threads.
pub struct Engine {
    id: u64,
    viewport: ViewportMetrics,
    raster_configuration: RasterConfiguration,
    font_collection_generation: u64,
    /// Rules of adopted sheets whose font could not be loaded.
    font_face_problems: Vec<String>,
    font_file_loader: Option<Box<font_face_sheet::FontFileLoader>>,
    document: NativeDocument,
    image_fallbacks: image_fallback::ImageFallbacks,
    slots: Vec<Slot>,
    // A freed handle keeps both its index and the generation of
    // its next occupant, even if the table drops the empty tail.
    free_slots: Vec<(u32, u32)>,
    node_slots: HashMap<NodeId, u32>,
    removed_nodes: removed_nodes::RemovedNodes,
    dirty: DirtyState,
    dirty_generations: DirtyGenerations,
    anchors: anchored_boxes::AnchorTable,
    latest_fragment: Option<Arc<Fragment>>,
    timeline_boxes: animation_timeline::MeasuredBoxes,
    /// The boxes' layout results, reused where nothing changed them.
    layout_cache: div_layout::LayoutCache,
    /// Whether a layout that only styles read has changed the tree since the
    /// last one that is shown.
    looked_at_layout: bool,
    /// Now on the computer's own clock, in seconds since 1970.
    local_time: fn() -> i64,
    latest_scene: Option<SceneSnapshot>,
    scene_registry: compositor_scene::SceneIdentityRegistry,
    layered_paint_capture_enabled: bool,
    retained_scene_enabled: bool,
    paint_changes: PaintChanges,
    recording_reuse: div_paint::RecordingReuse,
    hits: hit_map::HitMap,
    focused: Option<NodeHandle>,
    window_focus: window_focus::WindowFocus,
    /// Active pointer capture: the node each captured pointer's events go
    /// to. Changes only when pending capture is processed.
    pointer_capture: HashMap<u64, NodeHandle>,
    pointers: interaction::PointerStates,
    text_entry: text_caret::TextPress,
    windows_word_navigation: bool,
    /// Keys move and delete in text as on macOS (`mac_editing.rs`).
    mac_editing: bool,
    page_selection: page_selection::PageSelectionState,
    /// The restyles that edits of children wait with while several run as one.
    child_edits: Option<rule_cascade::ChildEdits>,
    sibling_index: sibling_index::SiblingIndex,
    /// Default buttons and directions, kept by a pass that asks for many.
    tree_answers: tree_answers::TreeAnswers,
    hover_paths: HashMap<u64, Vec<NodeHandle>>,
    /// Each pressed pointer's press target, which a release activates.
    /// Removing it drops the entry, so that release clicks nothing.
    active_pointers: HashMap<u64, NodeHandle>,
    /// Each pressed pointer's `:active` element. A press sets it to the
    /// press target; removing that element moves it to the removed
    /// subtree's former parent (`clear_subtree_presentation_state`).
    active_chains: HashMap<u64, NodeHandle>,
    /// Blink's `MouseEventManager::MousePressNode`: the node the latest
    /// press hit, where keyboard scrolling starts without focus.
    mouse_press_node: Option<NodeHandle>,
    scroll_motion: scroll_motion::ScrollMotion,
    scroll_dependencies: scroll_dependencies::ScrollDependencies,
    scroll_bars: scroll_bar_press::ScrollBars,
    /// The number field whose spin button the mouse is on, and the half.
    spin_hovered: Option<(NodeHandle, bool)>,
    /// The sequential focus navigation starting point (`focus_navigation.rs`).
    navigation_start: Option<focus_navigation::NavigationStart>,
    controls: HashMap<u32, ControlState>,
    canvases: canvas_element::CanvasTable,
    scroll_buttons: scroll_button::ScrollButtons,
    unplaced: unplaced_styles::Unplaced,
    radio_associations: HashMap<u32, forms::RadioAssociation>,
    semantics: HashMap<u32, accessibility::SemanticProperties>,
    accessibility_nodes: accessibility_nodes::Nodes,
    accessibility_initialized: bool,
    focus_modality: focus_visible::FocusModality,
    /// `focus()`'s `focusVisible` for the focus change under way, and for the
    /// element that has the focus.
    requested_focus_visible: Option<bool>,
    focus_visible_option: Option<bool>,
    modal_root: Option<NodeHandle>,
    focus_before_modal: Option<NodeHandle>,
    /// The top layer and its dialogs (`dialog.rs`).
    top_layer: dialog::TopLayer,
    popovers: popover::Popovers,
    /// The elements that left the top layer and may still be drawn in it.
    top_layer_exits: Vec<starting_style::LeavingElement>,
    backdrops: top_layer::Backdrops,
    generated: generated_boxes::GeneratedBoxes,
    css_images: css_images::CssImages,
    image_playback: image_playback::ImagePlayback,
    svg_html: svg_html::SvgHtmlLayout,
    animation_time_ms: f64,
    css_animations: css_animations::CssAnimations,
    animations: animation_store::AnimationStore,
    animation_events: Vec<AnimationEvent>,
    scroll_notifications: scroll_notifications::ScrollNotifications,
    /// What `aria_notify` has to say.
    announcements: announcements::Announcements,
    /// Where canvases have drawn the focus of their descendants.
    canvas_focus_places: HashMap<NodeHandle, canvas_focus::FocusPlace>,
    next_animation_id: u64,
    scroll_animations: BTreeMap<ScrollAnimationId, animation::ScrollAnimationInstance>,
    next_scroll_animation_id: u64,
    reduced_motion: bool,
    /// What `prefers-color-scheme` media queries see.
    color_scheme: div_style::media_query::ColorScheme,
    /// What `prefers-contrast` media queries see without colours of the
    /// user's own.
    contrast: div_style::media_query::ContrastPreference,
    reduced_transparency: bool,
    /// `matchMedia()` lists, in creation order.
    match_media_lists: match_media::MatchMediaLists,
    stats: LifecycleStats,
    phase_times: PhaseTimes,
    /// Whether `update` measures its phases; off by default, and free when
    /// off.
    phase_timing: bool,
    rule_set: rule_cascade::RuleSet,
    /// What interaction or form state changed under rules that read it.
    state_restyle: state_restyle::StateRestyle,
    /// The size `@media` rules see, in CSS pixels, while the document is laid
    /// out for paper.
    printing: Option<(f64, f64)>,
    /// The user's own colours while the document is laid out for paper, where
    /// only system colours have them.
    paper_palette: Option<div_style::ForcedColors>,
    /// What the root inherits from, instead of the initial style. The page
    /// box inherits from the root element of the document it is for.
    root_parent: Option<Box<div_style::ComputedStyle>>,
    _thread_affine: PhantomData<Rc<()>>,
}

impl Engine {
    pub fn new(viewport: ViewportMetrics) -> Result<Self, EngineError> {
        Self::new_with_options(viewport, EngineOptions::default())
    }

    pub fn new_with_options(
        viewport: ViewportMetrics,
        options: EngineOptions,
    ) -> Result<Self, EngineError> {
        Self::new_with_font_collection_and_options(viewport, FontCollection::system(), options)
    }

    pub fn new_with_font_collection(
        viewport: ViewportMetrics,
        font_collection: Arc<FontCollection>,
    ) -> Result<Self, EngineError> {
        Self::new_with_font_collection_and_options(
            viewport,
            font_collection,
            EngineOptions::default(),
        )
    }

    pub fn new_with_font_collection_and_options(
        viewport: ViewportMetrics,
        font_collection: Arc<FontCollection>,
        options: EngineOptions,
    ) -> Result<Self, EngineError> {
        div_paint::initialize_skia();
        let mut document = NativeDocument::new_with_raster_configuration(
            font_collection,
            options.raster_configuration,
            1.0,
        );
        document.set_zoom(options.raster_configuration, viewport.device_scale_factor());
        let root_node = document.root();
        let font_collection_generation = document.font_collection().generation();
        let root_slot = Slot {
            generation: 1,
            node: Some(root_node),
            created_at_layout: 0,
            native_source: NativeStyleSource::Defaults(
                document.node(root_node).computed_style().clone(),
            ),
            authored: Default::default(),
            css_visit: Default::default(),
            unrendered: false,
            style_attribute: None,
            extra: None,
        };
        Ok(Self {
            id: NEXT_DOCUMENT_ID.fetch_add(1, Ordering::Relaxed),
            viewport,
            raster_configuration: options.raster_configuration,
            font_collection_generation,
            font_face_problems: Vec::new(),
            font_file_loader: None,
            document,
            slots: vec![root_slot],
            free_slots: Vec::new(),
            node_slots: HashMap::from([(root_node, 0)]),
            removed_nodes: Default::default(),
            image_fallbacks: Default::default(),
            dirty: DirtyState {
                layout: true,
                paint: true,
                ink: true,
                scrolled: true,
                compositing: true,
                accessibility: true,
                hit_test: true,
            },
            dirty_generations: DirtyGenerations::default(),
            anchors: anchored_boxes::AnchorTable::default(),
            latest_fragment: None,
            timeline_boxes: Default::default(),
            layout_cache: div_layout::LayoutCache::default(),
            looked_at_layout: false,
            local_time: date_fields::utc_time,
            latest_scene: None,
            scene_registry: compositor_scene::SceneIdentityRegistry::default(),
            layered_paint_capture_enabled: false,
            retained_scene_enabled: false,
            paint_changes: PaintChanges::default(),
            recording_reuse: div_paint::RecordingReuse::default(),
            hits: Default::default(),
            focused: None,
            window_focus: Default::default(),
            pointer_capture: HashMap::new(),
            pointers: interaction::PointerStates::default(),
            text_entry: Default::default(),
            windows_word_navigation: false,
            mac_editing: false,
            page_selection: Default::default(),
            child_edits: None,
            sibling_index: Default::default(),
            tree_answers: Default::default(),
            hover_paths: HashMap::new(),
            active_pointers: HashMap::new(),
            active_chains: HashMap::new(),
            mouse_press_node: None,
            scroll_motion: scroll_motion::ScrollMotion::default(),
            scroll_dependencies: Default::default(),
            scroll_bars: scroll_bar_press::ScrollBars::default(),
            spin_hovered: None,
            navigation_start: None,
            controls: HashMap::new(),
            canvases: Default::default(),
            scroll_buttons: scroll_button::ScrollButtons::default(),
            unplaced: Default::default(),
            radio_associations: HashMap::new(),
            semantics: HashMap::new(),
            accessibility_nodes: Default::default(),
            accessibility_initialized: false,
            focus_modality: focus_visible::FocusModality::default(),
            requested_focus_visible: None,
            focus_visible_option: None,
            modal_root: None,
            focus_before_modal: None,
            top_layer: dialog::TopLayer::default(),
            popovers: popover::Popovers::default(),
            top_layer_exits: Vec::new(),
            backdrops: top_layer::Backdrops::default(),
            generated: Default::default(),
            css_images: Default::default(),
            image_playback: Default::default(),
            svg_html: Default::default(),
            animation_time_ms: 0.0,
            css_animations: Default::default(),
            animations: animation_store::AnimationStore::default(),
            animation_events: Vec::new(),
            scroll_notifications: Default::default(),
            announcements: Default::default(),
            canvas_focus_places: HashMap::new(),
            next_animation_id: 1,
            scroll_animations: BTreeMap::new(),
            next_scroll_animation_id: 1,
            reduced_motion: false,
            color_scheme: Default::default(),
            contrast: Default::default(),
            reduced_transparency: false,
            match_media_lists: Default::default(),
            stats: LifecycleStats::default(),
            phase_times: PhaseTimes::default(),
            phase_timing: false,
            rule_set: Default::default(),
            state_restyle: Default::default(),
            printing: None,
            paper_palette: None,
            root_parent: None,
            _thread_affine: PhantomData,
        })
    }

    pub fn document_id(&self) -> u64 {
        self.id
    }
    pub fn viewport(&self) -> ViewportMetrics {
        self.viewport
    }
    pub fn raster_configuration(&self) -> RasterConfiguration {
        self.raster_configuration
    }
    pub fn font_collection(&self) -> &Arc<FontCollection> {
        self.document.font_collection()
    }
    pub fn hyphenation_registry(&self) -> &Arc<HyphenationRegistry> {
        self.document.font_collection().hyphenation_registry()
    }
    pub fn root(&self) -> NodeHandle {
        self.handle_for_slot(0)
    }
    pub fn stats(&self) -> LifecycleStats {
        self.stats
    }
    /// Starts or stops measuring the phases of [`Engine::update`].
    pub fn set_phase_timing(&mut self, on: bool) {
        self.phase_timing = on;
    }
    /// Time per phase of [`Engine::update`] since the last call, while
    /// [`Engine::set_phase_timing`] is on.
    pub fn take_phase_times(&mut self) -> PhaseTimes {
        std::mem::take(&mut self.phase_times)
    }
    pub fn object_counts(&self) -> EngineObjectCounts {
        let font_stats = self.document.font_collection().stats();
        EngineObjectCounts {
            live_nodes: self.node_slots.len(),
            arena_nodes: self.document.node_count(),
            reusable_arena_nodes: self.document.reusable_node_count(),
            handle_slots: self.node_slots.len() + self.free_slots.len(),
            vacant_handle_slots: self.free_slots.len(),
            controls: self.controls.len(),
            semantic_overrides: self.semantics.len(),
            animations: self.animations.len(),
            scroll_animations: self.scroll_animations.len(),
            image_resources: self.document.image_resource_count(),
            font_faces: font_stats.registered_faces,
            cached_font_instances: font_stats.cached_instances,
        }
    }

    pub fn register_font_face(
        &mut self,
        bytes: Arc<[u8]>,
        descriptor: FontFaceDescriptor,
    ) -> Result<FontFaceHandle, EngineError> {
        let handle = self
            .document
            .font_collection()
            .register(bytes, descriptor)?;
        self.synchronize_font_collection()?;
        Ok(handle)
    }

    pub fn unregister_font_face(&mut self, handle: FontFaceHandle) -> Result<(), EngineError> {
        self.document.font_collection().unregister(handle)?;
        self.synchronize_font_collection()?;
        Ok(())
    }

    /// Refresh retained declarations when a shared application font collection
    /// changes. Unchanged generations perform no style, layout or paint work.
    pub fn synchronize_font_collection(&mut self) -> Result<(), EngineError> {
        let generation = self.font_collection().generation();
        if generation != self.font_collection_generation {
            self.recompute_authored_styles()?;
            self.font_collection_generation = generation;
            self.mark_dirty(InvalidationClass::Intrinsic);
        }
        Ok(())
    }

    pub fn font_face_info(&self, handle: FontFaceHandle) -> Result<FontFaceInfo, EngineError> {
        Ok(self.document.font_collection().query(handle)?)
    }
    pub fn register_font_palette_values(
        &mut self,
        descriptor: FontPaletteValuesDescriptor,
    ) -> Result<FontPaletteHandle, EngineError> {
        let handle = self
            .document
            .font_collection()
            .register_palette_values(descriptor)?;
        self.mark_dirty(InvalidationClass::Intrinsic);
        Ok(handle)
    }
    pub fn unregister_font_palette_values(
        &mut self,
        handle: FontPaletteHandle,
    ) -> Result<(), EngineError> {
        self.document
            .font_collection()
            .unregister_palette_values(handle)?;
        self.mark_dirty(InvalidationClass::Intrinsic);
        Ok(())
    }
    pub fn register_hyphenation_dictionary(
        &mut self,
        locale: &str,
        bytes: Arc<[u8]>,
    ) -> Result<HyphenationDictionaryHandle, EngineError> {
        let handle = self.hyphenation_registry().register(locale, bytes)?;
        self.mark_dirty(InvalidationClass::Intrinsic);
        Ok(handle)
    }
    pub fn unregister_hyphenation_dictionary(
        &mut self,
        handle: HyphenationDictionaryHandle,
    ) -> Result<(), EngineError> {
        self.hyphenation_registry().unregister(handle)?;
        self.mark_dirty(InvalidationClass::Intrinsic);
        Ok(())
    }
    pub fn dirty_generations(&self) -> DirtyGenerations {
        self.dirty_generations
    }
    /// Whether [`Engine::scene`] would return the scene of `generation`
    /// again: nothing changed since that waits to be drawn.
    pub fn is_scene_current(&self, generation: SceneGeneration) -> bool {
        !self.dirty.visual()
            && !self.restyle_pending()
            && self
                .latest_scene
                .as_ref()
                .is_some_and(|scene| scene.generation() == generation)
    }
    pub fn native_document(&self) -> &NativeDocument {
        &self.document
    }

    pub fn set_viewport(&mut self, viewport: ViewportMetrics) -> Result<(), EngineError> {
        if self.viewport == viewport {
            return Ok(());
        }
        let logical_changed = self.viewport.logical_size() != viewport.logical_size();
        let scale_changed = self.viewport.device_scale_factor() != viewport.device_scale_factor();
        let physical_changed = self.viewport.physical_size() != viewport.physical_size();
        self.viewport = viewport;
        if scale_changed {
            self.set_document_zoom(viewport.device_scale_factor());
        }
        if logical_changed || scale_changed {
            self.note_media_change();
            self.evaluate_match_media_lists();
            self.recompute_authored_styles()?;
        }
        if logical_changed {
            self.mark_dirty(InvalidationClass::Intrinsic);
        }
        if scale_changed {
            // Until oracle evidence proves a narrower dependency, scale is a
            // font-metric, intrinsic, layout, paint, and raster invalidation.
            self.dirty.layout = true;
            self.dirty.paint = true;
            self.dirty.compositing = true;
            self.dirty.hit_test = true;
            self.paint_changes.unattributed = true;
            self.dirty_generations.intrinsic += 1;
            self.dirty_generations.layout += 1;
            self.dirty_generations.paint += 1;
            self.dirty_generations.compositing += 1;
        } else if physical_changed && !logical_changed {
            // Above scale 1 the surface's device pixels are the layout's size.
            self.dirty.layout |= self.document.zoom() != 1.0;
            self.dirty.paint = true;
            self.dirty.compositing = true;
            self.paint_changes.unattributed = true;
            self.dirty_generations.paint += 1;
            self.dirty_generations.compositing += 1;
        }
        Ok(())
    }

    /// Follow the platform's form-control accent, as Chromium's native theme
    /// follows the operating system's accent color (Windows) when one is
    /// available. `None` restores Chromium's default blue.
    pub fn set_platform_accent_color(&mut self, color: Option<Color>) {
        let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        let accent = color.map(|color| [[color.r, color.g, color.b].map(channel); 2]);
        self.set_platform_colors(div_style::PlatformColors {
            accent,
            ..self.document.platform_colors()
        });
    }

    /// Follow the system's colours for controls and selected text. macOS has
    /// both, each for a light and a dark appearance.
    pub fn set_platform_colors(&mut self, colors: div_style::PlatformColors) {
        let before = self.document.platform_colors();
        if before == colors {
            return;
        }
        self.document.set_platform_colors(colors);
        if before.selected_text != colors.selected_text {
            // `SelectedItem` has another value.
            self.restyle_the_document_later();
        }
        self.dirty.paint = true;
        self.dirty.compositing = true;
        self.paint_changes.unattributed = true;
        self.dirty_generations.paint += 1;
        self.dirty_generations.compositing += 1;
    }

    /// Select a desktop mouse or no pointing device for the native theme and media queries.
    /// This does not discard injected pointer events.
    pub fn set_mouse_available(&mut self, available: bool) {
        if self.document.mouse_available() == available {
            return;
        }
        self.document.set_mouse_available(available);
        self.note_media_change();
        self.dirty.paint = true;
        self.dirty.compositing = true;
        self.paint_changes.unattributed = true;
        self.dirty_generations.paint += 1;
        self.dirty_generations.compositing += 1;
    }

    fn recompute_authored_styles(&mut self) -> Result<(), EngineError> {
        let roots: Vec<_> = self
            .slots
            .iter()
            .filter_map(|slot| slot.node)
            .filter(|node| self.document.node(*node).parent.is_none())
            .collect();
        for root in roots {
            self.refresh_inherited_styles(root)?;
        }
        Ok(())
    }

    // A closed <details> keeps only its first direct <summary> in the visual
    // tree. Apply this to the layout/paint view of the retained document, then
    // restore authored styles so native tree inspection and later mutations
    // still see the original elements and their display values.
    fn hide_closed_details_content(&mut self) -> Vec<(NodeId, Display)> {
        let details_nodes: Vec<_> = self
            .slots
            .iter()
            .filter_map(|slot| slot.node)
            .filter(|node| {
                let data = self.document.node(*node);
                data.tag == ElementTag::Details
                    && !data.parent.is_none()
                    && self.document.attribute(*node, "open").is_none()
            })
            .collect();
        let mut hidden = Vec::new();
        for details in details_nodes {
            let mut first_summary_seen = false;
            let children: Vec<_> = self.document.children(details).collect();
            for child in children {
                if self.is_generated_child(child) {
                    continue;
                }
                if self.document.node(child).tag == ElementTag::Summary && !first_summary_seen {
                    first_summary_seen = true;
                    continue;
                }
                let display = self.document.node(child).style.display;
                if display != Display::None {
                    hidden.push((child, display));
                    self.document
                        .update_resolved_style(child, |style| style.display = Display::None);
                }
            }
        }
        hidden
    }

    fn restore_closed_details_content(&mut self, hidden: Vec<(NodeId, Display)>) {
        for (node, display) in hidden {
            self.document
                .update_resolved_style(node, |style| style.display = display);
        }
    }

    pub fn transaction<T>(
        &mut self,
        operation: impl FnOnce(&mut Self) -> Result<T, EngineError>,
    ) -> Result<T, EngineError> {
        operation(self)
    }

    pub fn create_element(&mut self, tag: ElementTag) -> Result<NodeHandle, EngineError> {
        let node = self.document.create_node(tag);
        let handle = self.register_native_node(node);
        self.initialize_control(handle, tag);
        if tag == ElementTag::Canvas {
            self.initialize_canvas_element(node);
        }
        self.mark_dirty(InvalidationClass::Subtree);
        Ok(handle)
    }

    /// Create an application element with the native kind's display default.
    /// Rust and C application bindings use this same constructor. The raw
    /// `create_element` entry point retains its initial-style behavior for
    /// Engine callers that supply a complete resolved style.
    pub fn create_native_element(&mut self, tag: ElementTag) -> Result<NodeHandle, EngineError> {
        let display = match tag {
            ElementTag::Div
            | ElementTag::Fieldset
            | ElementTag::Legend
            | ElementTag::Details
            | ElementTag::Summary
            | ElementTag::Option
            | ElementTag::OptGroup
            | ElementTag::Form
            | ElementTag::Html
            | ElementTag::Body
            | ElementTag::Viewport => Display::Block,
            ElementTag::Table => Display::Table,
            ElementTag::TableCaption => Display::TableCaption,
            ElementTag::TableColumnGroup => Display::TableColumnGroup,
            ElementTag::TableColumn => Display::TableColumn,
            ElementTag::TableHead => Display::TableHeaderGroup,
            ElementTag::TableBody => Display::TableRowGroup,
            ElementTag::TableFoot => Display::TableFooterGroup,
            ElementTag::TableRow => Display::TableRow,
            ElementTag::TableCell | ElementTag::TableHeaderCell => Display::TableCell,
            ElementTag::Canvas
            | ElementTag::Svg
            | ElementTag::IFrame
            | ElementTag::Object
            | ElementTag::Audio
            | ElementTag::Video
            | ElementTag::Input
            | ElementTag::Button
            | ElementTag::Meter
            | ElementTag::Progress
            | ElementTag::TextArea
            | ElementTag::Select
            | ElementTag::Embed => Display::InlineBlock,
            ElementTag::Span
            | ElementTag::Image
            | ElementTag::Text
            | ElementTag::Break
            | ElementTag::WordBreak
            | ElementTag::Ruby
            | ElementTag::RubyText
            | ElementTag::Style => Display::Inline,
        };
        let handle = self.create_native_element_with_display_default(tag, display)?;
        if tag == ElementTag::Image {
            self.show_missing_image(handle, MissingImage::NoSource)?;
        }
        if tag == ElementTag::Video {
            self.finish_video_creation(handle)?;
        }
        Ok(handle)
    }

    /// Create a native alias with its constructor-owned display default.
    #[doc(hidden)]
    pub fn create_native_element_with_display_default(
        &mut self,
        tag: ElementTag,
        display: Display,
    ) -> Result<NodeHandle, EngineError> {
        let handle = self.create_element(tag)?;
        self.set_native_display_default(handle, display)?;
        Ok(handle)
    }

    /// Create an application element of a native kind that keeps its own
    /// local name, such as `h1` or `blockquote` over the `Div` kind. Type
    /// selectors match the name; layout and paint follow the kind, with its
    /// display default as [`Engine::create_native_element`] gives it. The
    /// name must be non-empty and ASCII-lowercase, as an HTML document's
    /// `createElement` leaves it; debug builds assert this.
    pub fn create_native_element_named(
        &mut self,
        tag: ElementTag,
        name: &str,
    ) -> Result<NodeHandle, EngineError> {
        let handle = self.create_native_element(tag)?;
        self.set_created_name(handle, name)?;
        Ok(handle)
    }

    /// [`Engine::create_native_element_named`] with a constructor-owned
    /// display default, as `li` over the `Div` kind uses.
    #[doc(hidden)]
    pub fn create_native_element_named_with_display_default(
        &mut self,
        tag: ElementTag,
        name: &str,
        display: Display,
    ) -> Result<NodeHandle, EngineError> {
        let handle = self.create_native_element_with_display_default(tag, display)?;
        self.set_created_name(handle, name)?;
        Ok(handle)
    }

    fn set_created_name(&mut self, handle: NodeHandle, name: &str) -> Result<(), EngineError> {
        // An HTML document's names are ASCII-lowercase, as type selectors
        // are once parsed, and never empty.
        debug_assert!(
            !name.is_empty() && !name.bytes().any(|byte| byte.is_ascii_uppercase()),
            "element names are non-empty and ASCII-lowercase: {name:?}"
        );
        let node = self.resolve(handle)?;
        let data = self.document.node_mut(node);
        if data.tag.default_local_name() != Some(name) {
            data.created_name = Some(div_dom::LocalName::new(name));
        }
        if name == "dialog" {
            self.note_dialog_created()?;
        }
        Ok(())
    }

    /// Create a native SVG foreignObject viewport for retained UI children.
    /// Width and height describe the viewport, including the fragment bounds;
    /// border and padding do not enlarge it. Authored children, style, events,
    /// and lifecycle use the same engine as ordinary elements. Its native
    /// container kind is [`ElementTag::Div`].
    pub fn create_svg_foreign_object(&mut self) -> Result<NodeHandle, EngineError> {
        let handle = self.create_element(ElementTag::Div)?;
        let node = self.resolve(handle)?;
        self.document.node_mut(node).is_svg_foreign_object = true;
        self.document.update_computed_style(node, |style| {
            style.display = Display::Block;
            style.overflow_x = div_style::Overflow::Hidden;
            style.overflow_y = div_style::Overflow::Hidden;
        });
        self.slots[handle.index as usize].native_source =
            NativeStyleSource::Defaults(self.document.node(node).computed_style().clone());
        Ok(handle)
    }

    fn register_native_node(&mut self, node: NodeId) -> NodeHandle {
        let defaults =
            NativeStyleSource::Defaults(self.document.node(node).computed_style().clone());
        let (index, generation) = self
            .free_slots
            .pop()
            .unwrap_or((self.slots.len() as u32, 1));
        let slot = Slot {
            generation,
            node: Some(node),
            created_at_layout: self.stats.layouts,
            native_source: defaults,
            authored: Default::default(),
            css_visit: Default::default(),
            unrendered: true,
            style_attribute: None,
            extra: None,
        };
        let at = index as usize;
        if at < self.slots.len() {
            self.slots[at] = slot;
        } else {
            if at > self.slots.len() {
                // Popping free handles can skip lower vacant indices.
                // They have no node and get their own generation on reuse.
                self.slots.reserve(at + 1 - self.slots.len());
                self.slots.resize(
                    at,
                    Slot {
                        generation: 0,
                        node: None,
                        created_at_layout: 0,
                        native_source: NativeStyleSource::Defaults(ComputedStyle::initial()),
                        authored: Default::default(),
                        css_visit: Default::default(),
                        unrendered: false,
                        style_attribute: None,
                        extra: None,
                    },
                );
            }
            self.slots.push(slot);
        }
        self.rule_set.forget_state(index);
        self.node_slots.insert(node, index);
        let handle = self.handle_for_slot(index);
        self.css_animations.note_created(handle);
        handle
    }

    pub fn create_text(&mut self, text: impl Into<String>) -> Result<NodeHandle, EngineError> {
        let handle = self.create_element(ElementTag::Text)?;
        let node = self.resolve(handle)?;
        self.document.node_mut(node).text = Some(text.into());
        Ok(handle)
    }

    pub fn append_child(
        &mut self,
        parent: NodeHandle,
        child: NodeHandle,
    ) -> Result<(), EngineError> {
        self.append_child_impl(parent, child, true)
    }

    fn append_child_impl(
        &mut self,
        parent: NodeHandle,
        child: NodeHandle,
        restyle_parent: bool,
    ) -> Result<(), EngineError> {
        self.validate_owned_scroll_button_move(child)?;
        let parent_node = self.resolve(parent)?;
        let child_node = self.resolve(child)?;
        if !self.document.node(child_node).parent.is_none() {
            return Err(EngineError::AlreadyAttached);
        }
        self.validate_child_placement(parent, child)?;
        self.document.append_child(parent_node, child_node);
        self.settle_placed_option(parent)?;
        self.move_selection_for_insertion(child_node);
        self.note_css_subtree(child_node);
        self.relocate_owned_scroll_buttons()?;
        let restyles = restyle_parent && !self.rule_set.is_empty();
        if !restyles {
            self.refresh_inherited_styles(child_node)?;
        }
        self.reconcile_radio_subtree(child_node)?;
        if restyles {
            self.restyle_for_selectors(SelectorChange::Children {
                parent: parent_node,
                placed: Some(child_node),
                moved: None,
                left: None,
            })?;
        }
        if self.rules_read_tree_state() {
            self.note_selector_state_change();
        }
        self.text_children_changed(parent_node)?;
        self.mark_dirty(InvalidationClass::Subtree);
        Ok(())
    }

    /// Validate a move without changing the tree or focus.
    pub fn validate_append_or_move_child(
        &self,
        parent: NodeHandle,
        child: NodeHandle,
    ) -> Result<(), EngineError> {
        self.validate_owned_scroll_button_move(child)?;
        self.validate_child_placement(parent, child)
    }

    fn checked_physical_parent(&self, node: NodeId) -> Result<Option<NodeHandle>, EngineError> {
        let physical_parent = self.document.node(node).parent;
        if physical_parent.is_none() {
            return Ok(None);
        }
        let index = *self
            .node_slots
            .get(&physical_parent)
            .ok_or(EngineError::InvalidInput("ancestor node is not registered"))?;
        let slot = self
            .slots
            .get(index as usize)
            .ok_or(EngineError::StaleHandle)?;
        let parent_handle = NodeHandle {
            document: self.id,
            index,
            generation: slot.generation,
        };
        if self.resolve(parent_handle)? != physical_parent {
            return Err(EngineError::InvalidInput(
                "ancestor registration is inconsistent",
            ));
        }
        Ok(Some(parent_handle))
    }

    /// Validate both presentation and origin-owned ancestry before any mutation.
    /// A scroll button can be a sibling box, or be detached while its origin is
    /// hidden; it remains an owned semantic descendant of that origin. Moving
    /// the origin beneath that button would make subsequent relocation cyclic.
    fn validate_child_placement(
        &self,
        parent: NodeHandle,
        child: NodeHandle,
    ) -> Result<(), EngineError> {
        self.resolve(child)?;
        // Without a button there is only one path. Each valid step
        // consumes a distinct slot, so even a corrupt cycle terminates.
        if self.scroll_buttons.bindings.is_empty() {
            let mut ancestor = parent;
            for _ in 0..self.slots.len() {
                let node = self.resolve(ancestor)?;
                if ancestor == child {
                    return Err(EngineError::Cycle);
                }
                let Some(next) = self.checked_physical_parent(node)? else {
                    return Ok(());
                };
                ancestor = next;
            }
            return Err(EngineError::Cycle);
        }
        let mut pending = Vec::new();
        pending
            .try_reserve(1)
            .map_err(|_| EngineError::AllocationFailure)?;
        pending.push((parent, false));
        // True means the node is on the current DFS path; false means its two
        // ancestor routes have completed. Shared ancestry is a valid diamond.
        let mut visited: HashMap<NodeHandle, bool> = HashMap::new();
        while let Some((ancestor, leaving)) = pending.pop() {
            if leaving {
                *visited.get_mut(&ancestor).expect("entered ancestor") = false;
                continue;
            }
            let node = self.resolve(ancestor)?;
            if ancestor == child {
                return Err(EngineError::Cycle);
            }
            match visited.get(&ancestor) {
                Some(true) => return Err(EngineError::Cycle),
                Some(false) => continue,
                None => {}
            }
            visited
                .try_reserve(1)
                .map_err(|_| EngineError::AllocationFailure)?;
            pending
                .try_reserve(3)
                .map_err(|_| EngineError::AllocationFailure)?;
            visited.insert(ancestor, true);
            pending.push((ancestor, true));

            if let Some(parent) = self.checked_physical_parent(node)? {
                pending.push((parent, false));
            }
            if let Some(binding) = self.scroll_buttons.bindings.get(&ancestor) {
                if binding.button != ancestor {
                    return Err(EngineError::InvalidInput(
                        "scroll-button ownership is inconsistent",
                    ));
                }
                self.resolve(binding.origin)?;
                if self
                    .scroll_buttons
                    .directions
                    .get(&(binding.origin, binding.direction))
                    != Some(&ancestor)
                {
                    return Err(EngineError::InvalidInput(
                        "scroll-button direction owner is inconsistent",
                    ));
                }
                pending.push((binding.origin, false));
            }
        }
        Ok(())
    }

    /// Validate an insertion before callbacks can change its operands.
    pub fn validate_insert_before(
        &self,
        parent: NodeHandle,
        child: NodeHandle,
        before: NodeHandle,
    ) -> Result<(), EngineError> {
        self.validate_append_or_move_child(parent, child)?;
        let parent = self.resolve(parent)?;
        let before = self.resolve(before)?;
        if self.document.node(before).parent != parent {
            return Err(EngineError::InvalidSibling);
        }
        Ok(())
    }

    /// Validate a detach without clearing focus or presentation state.
    pub fn validate_detach(&self, handle: NodeHandle) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        if node == self.document.root() {
            return Err(EngineError::RootRemoval);
        }
        Ok(())
    }

    /// Append a node, moving it from its existing parent when necessary.
    pub fn append_or_move_child(
        &mut self,
        parent: NodeHandle,
        child: NodeHandle,
    ) -> Result<(), EngineError> {
        self.validate_append_or_move_child(parent, child)?;
        let parent_node = self.resolve(parent)?;
        let child_node = self.resolve(child)?;
        self.forget_moved_state(child, child_node);
        self.place_child(parent_node, child_node, NodeId::NONE, false)
    }

    /// Take removed elements out of the hover paths, without events for them.
    fn forget_hovered(&mut self, handles: &[NodeHandle]) {
        for (pointer_id, path) in &self.hover_paths {
            if path.first().is_some_and(|target| handles.contains(target)) {
                self.pointers.hover_target_removed.insert(*pointer_id);
            }
        }
        self.hover_paths.retain(|_, path| {
            path.retain(|node| !handles.contains(node));
            !path.is_empty()
        });
    }

    /// What removing a node and inserting it again loses in the browser.
    fn forget_moved_state(&mut self, child: NodeHandle, child_node: NodeId) {
        self.note_top_layer_move(child);
        self.note_popover_move(child);
        if !self.document.node(child_node).parent.is_none() {
            self.reset_subtree_scroll(child_node);
        }
    }

    /// Put a validated child before `before`, or last when that is
    /// [`NodeId::NONE`]. With `keeps_effects` its transitions and animations
    /// run on, as `moveBefore` leaves them (`moved-effects-v1`).
    fn place_child(
        &mut self,
        parent_node: NodeId,
        child_node: NodeId,
        before: NodeId,
        keeps_effects: bool,
    ) -> Result<(), EngineError> {
        let former_parent = self.document.node(child_node).parent;
        let mut canceled = false;
        if !former_parent.is_none() {
            let mut moved = Vec::new();
            self.collect_subtree(child_node, &mut moved);
            let moved: Vec<_> = moved
                .iter()
                .filter_map(|node| self.node_slots.get(node))
                .map(|index| self.handle_for_slot(*index))
                .collect();
            if !keeps_effects {
                canceled = self.forget_css_effects(&moved);
            }
            // A press and a hover don't survive the removal that a move is.
            self.active_pointers
                .retain(|_, active| !moved.contains(active));
            self.forget_hovered(&moved);
        }
        self.move_selection_for_removal(child_node);
        let left = self.sibling_gap(child_node);
        let bereft = if former_parent == parent_node {
            None
        } else {
            self.select_losing_its_choice(child_node)?
        };
        self.document.detach(child_node);
        self.settle_bereft_select(bereft)?;
        self.remove_radio_subtree(child_node)?;
        if before.is_none() {
            self.document.append_child(parent_node, child_node);
        } else {
            self.document.insert_before(before, child_node);
        }
        if let Some(parent) = self.node_slots.get(&parent_node) {
            self.settle_placed_option(self.handle_for_slot(*parent))?;
        }
        self.move_selection_for_insertion(child_node);
        self.note_css_subtree(child_node);
        self.relocate_owned_scroll_buttons()?;
        // Among its siblings a child inherits what it did, and matches what
        // it did unless a selector reads its place.
        let new_parent = former_parent != parent_node;
        if canceled || new_parent && self.rule_set.is_empty() {
            self.refresh_inherited_styles(child_node)?;
        }
        self.reconcile_radio_subtree(child_node)?;
        let (left_here, left_there) = if new_parent {
            (None, left)
        } else {
            (left, None)
        };
        self.restyle_for_selectors(SelectorChange::Children {
            parent: parent_node,
            placed: new_parent.then_some(child_node),
            moved: (!new_parent).then_some(child_node),
            left: left_here,
        })?;
        if !former_parent.is_none() && former_parent != parent_node {
            self.restyle_for_selectors(SelectorChange::Children {
                parent: former_parent,
                placed: None,
                moved: None,
                left: left_there,
            })?;
        }
        if !former_parent.is_none() || self.rules_read_tree_state() {
            // A moved node takes its state along, so the ancestors above
            // both parents can start or stop matching `:focus-within`. A new
            // one can make a form `:invalid`.
            self.note_selector_state_change();
        }
        self.text_children_changed(parent_node)?;
        if former_parent != parent_node {
            self.text_children_changed(former_parent)?;
        }
        self.mark_dirty(InvalidationClass::Subtree);
        Ok(())
    }

    /// Insert or move `child` immediately before `before` under `parent`.
    pub fn insert_before(
        &mut self,
        parent: NodeHandle,
        child: NodeHandle,
        before: NodeHandle,
    ) -> Result<(), EngineError> {
        self.validate_insert_before(parent, child, before)?;
        let parent_node = self.resolve(parent)?;
        let child_node = self.resolve(child)?;
        let before_node = self.resolve(before)?;
        // Inserting a node before itself still removes and reinserts it.
        // Its former next sibling determines the insertion position.
        let insertion_point = if child_node == before_node {
            self.document.node(child_node).next_sibling
        } else {
            before_node
        };
        self.forget_moved_state(child, child_node);
        self.place_child(parent_node, child_node, insertion_point, false)
    }

    pub fn parent(&self, handle: NodeHandle) -> Result<Option<NodeHandle>, EngineError> {
        let node = self.resolve(handle)?;
        let parent = self.document.node(node).parent;
        Ok(self
            .node_slots
            .get(&parent)
            .map(|index| self.handle_for_slot(*index)))
    }

    pub fn children(&self, handle: NodeHandle) -> Result<Vec<NodeHandle>, EngineError> {
        let node = self.resolve(handle)?;
        Ok(self
            .document
            .children(node)
            .filter_map(|child| self.node_slots.get(&child))
            .map(|index| self.handle_for_slot(*index))
            .filter(|handle| !self.scroll_buttons.bindings.contains_key(handle))
            .filter(|_| !self.document.node(node).image_fallback)
            .filter(|handle| {
                self.resolve(*handle)
                    .is_ok_and(|node| self.generated_box(node).is_none())
            })
            .collect())
    }

    /// Duplicate an authored node and its descendants as a detached tree.
    /// Runtime focus, scroll position, animations, and generated pseudo nodes
    /// belong to the original presentation and are not copied.
    pub fn clone_subtree(&mut self, source: NodeHandle) -> Result<NodeHandle, EngineError> {
        self.clone_authored(source, true)
    }

    fn clone_authored(
        &mut self,
        source: NodeHandle,
        deep: bool,
    ) -> Result<NodeHandle, EngineError> {
        let source_node = self.resolve(source)?;
        if self.document.node(source_node).pseudo_kind.is_some() {
            return Err(EngineError::InvalidInput("cannot clone a generated node"));
        }
        let mut pending = vec![(source, None)];
        let mut root = None;
        let mut clones = HashMap::new();
        while let Some((original, parent)) = pending.pop() {
            let node = self.resolve(original)?;
            let mut data = self.document.node(node).clone();
            let base = self.slots[original.index as usize]
                .animation_base_style
                .clone();
            if data.pseudo_kind.is_some() {
                continue;
            }
            let children = if deep {
                self.children(original)?
            } else {
                Vec::new()
            };
            let authored = self.slots[original.index as usize].authored.clone();
            let control = self.controls.get(&original.index).cloned();
            let semantics = self.semantics.get(&original.index).cloned();
            let duplicate = self.create_element(data.tag)?;
            clones.insert(original, duplicate);
            let duplicate_node = self.resolve(duplicate)?;
            data.parent = NodeId::NONE;
            data.first_child = NodeId::NONE;
            data.last_child = NodeId::NONE;
            data.next_sibling = NodeId::NONE;
            data.prev_sibling = NodeId::NONE;
            data.pseudo_origin = NodeId::NONE;
            data.image_fallback = false;
            data.scroll_left = 0.0;
            data.scroll_top = 0.0;
            // Snap mode follows the copied native authored style. Target IDs,
            // controls and offsets remain fresh on the cloned document nodes;
            // reverting to static child translation would lose native offsets.
            data.attributes.remove("data-divui-focused");
            data.attributes.remove("data-divui-composition-start");
            data.attributes.remove("data-divui-composition-end");
            let fresh_replaced = self.document.node(duplicate_node).replaced;
            self.document.install_copied_node(duplicate_node, data);
            if let Some(base) = base {
                self.document.install_computed_style(duplicate_node, base);
            }
            self.finish_canvas_clone(duplicate_node, fresh_replaced);
            self.finish_video_clone(duplicate_node);
            if let Some(reason) = self.missing_image(original) {
                self.show_missing_image(duplicate, reason)?;
            }
            self.slots[duplicate.index as usize].native_source =
                self.slots[original.index as usize].native_source.clone();
            self.slots[duplicate.index as usize].authored = authored;
            self.slots[duplicate.index as usize].style_attribute =
                self.slots[original.index as usize].style_attribute.clone();
            // Copy authored inputs. The duplicate has no animation owners.
            let source = &self.slots[original.index as usize];
            if source.authored_pseudo.is_some() || !source.presentational_hints.is_empty() {
                let hints = source.presentational_hints.clone();
                let pseudo = source.authored_pseudo.clone();
                let dest = &mut self.slots[duplicate.index as usize];
                dest.presentational_hints = hints;
                dest.authored_pseudo = pseudo;
            }
            if let Some(mut control) = control {
                control.clear_composition();
                self.controls.insert(duplicate.index, control);
            }
            if let Some(semantics) = semantics {
                self.semantics.insert(duplicate.index, semantics);
            }
            if let Some(parent) = parent {
                self.append_child(parent, duplicate)?;
            } else {
                root = Some(duplicate);
            }
            pending.extend(
                children
                    .into_iter()
                    .rev()
                    .map(|child| (child, Some(duplicate))),
            );
        }
        for duplicate in clones.values() {
            if let Some(semantics) = self.semantics.get_mut(&duplicate.index) {
                semantics.remap_cloned_relations(&clones);
            }
        }
        let root = root.expect("validated source produces a root clone");
        self.refresh_inherited_styles(self.resolve(root)?)?;
        self.reconcile_radio_subtree(self.resolve(root)?)?;
        Ok(root)
    }

    /// Find the first attached element with this ID in document order.
    pub fn element_by_id(&self, id: &str) -> Option<NodeHandle> {
        if id.is_empty() {
            return None;
        }
        let mut stack = vec![self.document.root()];
        while let Some(node) = stack.pop() {
            let data = self.document.node(node);
            if data.plain_attribute("id") == Some(id) {
                if let Some(index) = self.node_slots.get(&node) {
                    return Some(self.handle_for_slot(*index));
                }
            }
            let children: Vec<_> = self.document.children(node).collect();
            stack.extend(children.into_iter().rev());
        }
        None
    }

    pub fn remove_children(&mut self, handle: NodeHandle) -> Result<(), EngineError> {
        let children = self.children(handle)?;
        for child in children {
            self.remove(child)?;
        }
        Ok(())
    }

    /// Detach an authored subtree without invalidating its handles. The caller
    /// may edit and reattach it later. Attributes, styles and form state stay;
    /// focus, running animations and the scroll offsets inside it do not.
    pub fn detach(&mut self, handle: NodeHandle) -> Result<(), EngineError> {
        self.validate_owned_scroll_button_move(handle)?;
        let node = self.resolve(handle)?;
        if node == self.document.root() {
            return Err(EngineError::RootRemoval);
        }
        if self.document.node(node).parent.is_none() {
            return Ok(());
        }
        let mut descendants = Vec::new();
        self.collect_subtree(node, &mut descendants);
        let former_parent = self.document.node(node).parent;
        let former_place = focus_navigation::NavigationStart::in_place_of(self, node, &descendants);
        self.reset_subtree_scroll(node);
        self.move_selection_for_removal(node);
        let left = self.sibling_gap(node);
        let bereft = self.select_losing_its_choice(node)?;
        self.document.detach(node);
        self.settle_bereft_select(bereft)?;
        self.text_children_changed(former_parent)?;
        self.relocate_owned_scroll_buttons()?;
        let detached_handles: Vec<_> = descendants
            .iter()
            .filter_map(|node| self.node_slots.get(node))
            .map(|index| self.handle_for_slot(*index))
            .collect();
        self.clear_subtree_presentation_state(&detached_handles, former_parent, former_place);
        self.refresh_inherited_styles(node)?;
        self.remove_radio_subtree(node)?;
        self.restyle_for_selectors(SelectorChange::Children {
            parent: former_parent,
            placed: None,
            moved: None,
            left,
        })?;
        self.note_selector_state_change();
        self.mark_dirty(InvalidationClass::Subtree);
        Ok(())
    }

    fn clear_subtree_presentation_state(
        &mut self,
        handles: &[NodeHandle],
        former_parent: NodeId,
        former_place: Option<focus_navigation::NavigationStart>,
    ) {
        self.cancel_animations_for_handles(handles);
        self.navigation_start = self
            .navigation_start
            .and_then(|start| start.after_removal(handles, former_place));
        // Blink's `HandleRemoveSubtree` moves the press node to the
        // removed subtree's parent, which stays connected.
        if self
            .mouse_press_node
            .is_some_and(|pressed| handles.contains(&pressed))
        {
            self.mouse_press_node = self
                .node_slots
                .get(&former_parent)
                .map(|index| self.handle_for_slot(*index));
        }
        if self
            .focused
            .is_some_and(|focused| handles.contains(&focused))
        {
            if let Some(focused) = self.focused {
                if let Ok(node) = self.resolve(focused) {
                    self.write_engine_attribute(node, "data-divui-focused", None);
                }
            }
            self.focused = None;
        }
        // A removed captor loses capture: Chromium fires
        // `lostpointercapture` at the document when the pointer's pending
        // capture is next processed (`PointerEventManager::
        // ProcessPendingPointerCapture`).
        for (pointer_id, captured) in &self.pointer_capture {
            if handles.contains(captured) {
                self.pointers.lost_to_root.insert(*pointer_id);
            }
        }
        self.pointer_capture
            .retain(|_, captured| !handles.contains(captured));
        self.pointers
            .pending_capture
            .retain(|_, pending| !handles.contains(pending));
        self.active_pointers
            .retain(|_, active| !handles.contains(active));
        // A removed `:active` element hands the chain to the removed
        // subtree's former parent, which pinned Chromium 147 matches after
        // its next frame (`tests/fidelity/fixtures/active-chain-removal-v1`).
        // The chain stays there when the element is inserted again.
        let parent = self
            .node_slots
            .get(&former_parent)
            .map(|index| self.handle_for_slot(*index));
        self.active_chains.retain(|_, active| {
            if handles.contains(active) {
                match parent {
                    Some(parent) => *active = parent,
                    None => return false,
                }
            }
            true
        });
        self.forget_hovered(handles);
        if self
            .modal_root
            .is_some_and(|modal| handles.contains(&modal))
        {
            self.modal_root = None;
        }
        self.note_popover_removal(handles);
        self.note_top_layer_removal(handles);
        self.forget_leaving_elements(handles);
    }

    pub fn remove(&mut self, handle: NodeHandle) -> Result<(), EngineError> {
        self.remove_impl(handle, true)
    }

    fn remove_impl(&mut self, handle: NodeHandle, restyle_parent: bool) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        if node == self.document.root() {
            return Err(EngineError::RootRemoval);
        }
        let mut descendants = Vec::new();
        self.collect_subtree(node, &mut descendants);
        self.collect_marker_groups(&mut descendants);
        let former_parent = self.document.node(node).parent;
        let former_place = focus_navigation::NavigationStart::in_place_of(self, node, &descendants);
        self.move_selection_for_removal(node);
        let left = self.sibling_gap(node);
        let bereft = self.select_losing_its_choice(node)?;
        self.document.detach(node);
        self.settle_bereft_select(bereft)?;
        let removed_handles: Vec<_> = descendants
            .iter()
            .filter_map(|node| self.node_slots.get(node))
            .map(|index| self.handle_for_slot(*index))
            .collect();
        self.clear_subtree_presentation_state(&removed_handles, former_parent, former_place);
        self.forget_scroll_button_handles(&removed_handles);
        self.remove_radio_subtree(node)?;
        let laid_out: Vec<_> = descendants
            .iter()
            .map(|node| self.may_be_laid_out(*node))
            .collect();
        for node in &descendants {
            if let Some(index) = self.node_slots.remove(node) {
                self.release_canvas_slot(*node);
                self.controls.remove(&index);
                self.radio_associations.remove(&index);
                self.semantics.remove(&index);
                self.forget_dialog_state(index);
                self.release_css_state(self.handle_for_slot(index));
                let slot = &mut self.slots[index as usize];
                slot.node = None;
                slot.unrendered = false;
                slot.css_visit = Default::default();
                slot.native_source = NativeStyleSource::Defaults(ComputedStyle::initial());
                slot.authored = Default::default();
                slot.style_attribute = None;
                slot.extra = None;
                slot.generation = slot.generation.wrapping_add(1).max(1);
                self.free_slots.push((index, slot.generation));
            }
        }
        for (node, laid_out) in descendants.into_iter().zip(laid_out).rev() {
            if !self.document.node(node).parent.is_none() {
                self.document.detach(node);
            }
            self.release_removed_node(node, laid_out);
        }
        self.scene_registry.retire(&removed_handles);
        self.scroll_notifications.retire(&removed_handles);
        if !former_parent.is_none() {
            if restyle_parent {
                self.restyle_for_selectors(SelectorChange::Children {
                    parent: former_parent,
                    placed: None,
                    moved: None,
                    left,
                })?;
            }
            self.text_children_changed(former_parent)?;
        }
        self.note_selector_state_change();
        self.mark_dirty(InvalidationClass::Subtree);
        Ok(())
    }

    /// Update a node's own text data. Native element text replacement uses
    /// `set_text_content` so its text participates in ordinary child layout.
    pub fn set_text(
        &mut self,
        handle: NodeHandle,
        text: impl Into<String>,
    ) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        let text = text.into();
        if self.document.node(node).text.as_deref() == Some(text.as_str()) {
            return Ok(());
        }
        let was_empty = self
            .document
            .node(node)
            .text
            .as_deref()
            .is_none_or(str::is_empty);
        let is_empty = text.is_empty();
        self.document.node_mut(node).text = Some(text);
        self.reset_selection_in_text(handle);
        let parent = self.document.node(node).parent;
        if was_empty != is_empty && !parent.is_none() && self.rule_set.flags.empty {
            self.restyle_for_selectors(SelectorChange::Children {
                parent,
                placed: Some(node),
                moved: None,
                left: None,
            })?;
        }
        self.text_children_changed(parent)?;
        if self.rules_read_direction() {
            self.note_selector_state_change();
        }
        self.mark_dirty(InvalidationClass::Intrinsic);
        Ok(())
    }

    /// Replace native element children with one authored text node.
    ///
    /// Rust and C element setters use this operation. Replaced child handles
    /// become stale, as with `remove_children`; this does not detach and retain
    /// an old subtree. A text-node handle instead updates its existing data.
    /// Empty element text retains an empty text child, preserving the native
    /// Rust setter's existing behavior.
    pub fn set_text_content(
        &mut self,
        handle: NodeHandle,
        text: impl Into<String>,
    ) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        if self.document.node(node).tag == ElementTag::Text {
            return self.set_text(handle, text);
        }
        let text = text.into();
        let children = self.children(handle)?;
        // Replacing a leaf Text node does not change the element tree seen by
        // selectors. The only structural match it can change is :empty
        // (Selectors Level 3 §6.6.5.3). Do not restyle for the
        // intermediate empty parent. Still retire the old node and its handle.
        if let [old] = children.as_slice() {
            let old_node = self.resolve(*old)?;
            if !matches!(
                self.document.node(node).tag,
                ElementTag::TextArea | ElementTag::Option | ElementTag::Select
            ) && self.document.children(old_node).next().is_none()
                && self
                    .text_data(*old)
                    .is_ok_and(|old| old.is_empty() == text.is_empty())
            {
                let result = self.replace_text_child(handle, node, *old, text);
                // A failed replacement can leave a genuinely empty parent.
                if result.is_err() {
                    self.restyle_for_selectors(SelectorChange::Children {
                        parent: node,
                        placed: None,
                        moved: None,
                        left: None,
                    })?;
                }
                return result;
            }
        }
        for child in children {
            self.remove(child)?;
        }
        // Container-local text data is not laid out as an authored text child.
        // Remove any data previously supplied through the low-level operation.
        self.document.node_mut(node).text = None;
        let child = self.create_text(text)?;
        self.append_child(handle, child)
    }

    fn replace_text_child(
        &mut self,
        parent: NodeHandle,
        parent_node: NodeId,
        old: NodeHandle,
        text: String,
    ) -> Result<(), EngineError> {
        self.remove_impl(old, false)?;
        self.document.node_mut(parent_node).text = None;
        let child = self.create_text(text)?;
        self.append_child_impl(parent, child, false)
    }

    /// Return the data of an authored text node.
    pub fn text_data(&self, handle: NodeHandle) -> Result<&str, EngineError> {
        let node = self.document.node(self.resolve(handle)?);
        if node.tag != ElementTag::Text || node.pseudo_kind.is_some() {
            return Err(EngineError::InvalidInput("not an authored text node"));
        }
        Ok(node.text.as_deref().unwrap_or(""))
    }

    /// Concatenate authored text in tree order, excluding generated content.
    pub fn text_content(&self, handle: NodeHandle) -> Result<String, EngineError> {
        let mut content = String::new();
        let mut pending = vec![handle];
        while let Some(current) = pending.pop() {
            let node = self.document.node(self.resolve(current)?);
            if node.pseudo_kind.is_some() {
                continue;
            }
            if let Some(text) = node.text.as_deref() {
                content.push_str(text);
            }
            pending.extend(self.children(current)?.into_iter().rev());
        }
        Ok(content)
    }

    /// Set an attribute by its qualified name, as `setAttribute` does. The
    /// name is lowercased on an element in the HTML namespace and kept as
    /// written on any other. A new attribute has no namespace;
    /// [`Engine::set_attribute_ns`] gives one.
    pub fn set_attribute(
        &mut self,
        handle: NodeHandle,
        name: impl Into<String>,
        value: impl Into<String>,
    ) -> Result<(), EngineError> {
        let data = self.document.node(self.resolve(handle)?);
        let name = name.into();
        let name = data.attribute_name(&name);
        let (namespace, name) = match data.attributes.find(&name) {
            Some(existing) => (existing.namespace(), existing.local_name().to_owned()),
            None => (AttributeNamespace::None, name.into_owned()),
        };
        self.store_attribute(handle, namespace, None, &name, value.into())
    }

    /// Set the attribute with this namespace and local name. `prefix` is for
    /// a new attribute.
    fn store_attribute(
        &mut self,
        handle: NodeHandle,
        namespace: AttributeNamespace,
        prefix: Option<&str>,
        name: &str,
        value: String,
    ) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        let mut engine_value = None;
        if namespace == AttributeNamespace::None {
            let first_value = name == "value" && self.has_no_authored_value(handle);
            self.note_control_default(handle, name, Some(&value));
            // The engine keeps the live value in this attribute's place.
            if name == "value" && self.value_attribute_is_default(handle) {
                return Ok(());
            }
            if first_value {
                // The author's attribute comes after those set before it.
                let attributes = &mut self.document.node_mut(node).attributes;
                engine_value = attributes.remove(name);
            }
        }
        self.note_generated_attribute(node, name);
        let attributes = &mut self.document.node_mut(node).attributes;
        if attributes.get_ns(namespace, name) == Some(&value) {
            if namespace == AttributeNamespace::None {
                if name == "style" && self.style_attribute_is_rewritten(handle) {
                    self.sync_style_attribute(handle, node, Some(&value))?;
                }
                // Assigning a canvas's current size still resets its bitmap.
                self.canvas_size_attribute_assigned(node, name);
            }
            return Ok(());
        }
        let previous = attributes
            .insert_ns(namespace, prefix, name, value.clone())
            .or(engine_value);
        if namespace != AttributeNamespace::None {
            return self.namespaced_attribute_changed(handle, namespace, name);
        }
        let previous_id = (name == "id").then(|| previous.clone()).flatten();
        self.canvas_size_attribute_assigned(node, name);
        if name == "id" {
            self.radio_id_targets_changed(&[previous_id.as_deref().unwrap_or_default(), &value])?;
        }
        if name == "lang" {
            self.sync_language(handle)?;
        }
        if name == "style" {
            self.sync_style_attribute(handle, node, Some(&value))?;
        }
        self.svg_attribute_changed(handle, name, Some(&value))?;
        self.sync_control_attribute(handle, name, &value);
        if name == "type" {
            self.input_type_changed(node)?;
        }
        if name == "popover" {
            self.note_popover_attribute()?;
        }
        let table_span = self.sync_table_span_attribute(node, name, Some(&value));
        self.restyle_for_selectors(SelectorChange::Attribute {
            node,
            name: &name.to_ascii_lowercase(),
            old: previous.as_deref(),
            new: Some(&value),
        })?;
        self.note_selector_state_change();
        self.mark_dirty(
            if name == "open" && self.document.node(node).tag == ElementTag::Details {
                InvalidationClass::Subtree
            } else if name == "disabled" {
                InvalidationClass::Paint
            } else if table_span || self.control_attribute_changes_geometry(node, name) {
                InvalidationClass::Intrinsic
            } else {
                InvalidationClass::Accessibility
            },
        );
        Ok(())
    }

    /// The value of the first attribute with this qualified name, as
    /// `getAttribute` gives it. The name is lowercased on an element in the
    /// HTML namespace and compared as written on any other.
    pub fn attribute(&self, handle: NodeHandle, name: &str) -> Result<Option<&str>, EngineError> {
        let node = self.resolve(handle)?;
        Ok(self.document.attribute(node, name))
    }

    /// The element's attributes as `(name, value)` pairs, in the DOM
    /// Standard's attribute-list order: a changed value keeps its place, and
    /// an attribute removed and set again comes last. Names are qualified
    /// names. [`Engine::set_attribute`] lowercases a name on an HTML element;
    /// [`Engine::set_attribute_ns`] keeps its case on every element.
    ///
    /// Like [`Engine::attribute`], this needs no layout, reads a detached
    /// node's attributes, gives an empty list for a text node, and fails only
    /// for a handle that does not resolve.
    ///
    /// The engine's own marker attributes (`data-divui-focused`, the
    /// selection and the composition markers) are left out, since Chromium
    /// has none. Two differences from Chromium remain: those markers are still
    /// visible to [`Engine::attribute`] and to selectors, and a control's
    /// `value` and the `open` and `selected` the engine mirrors are listed as
    /// attributes.
    pub fn attributes(&self, handle: NodeHandle) -> Result<Vec<(String, String)>, EngineError> {
        let node = self.resolve(handle)?;
        Ok(self
            .document
            .node(node)
            .attributes
            .iter()
            .filter(|(name, _)| !Self::ENGINE_MARKER_ATTRIBUTES.contains(name))
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .collect())
    }

    /// Remove the first attribute with this qualified name, as
    /// `removeAttribute` does. Returns whether there was one. The name is
    /// read as [`Engine::attribute`] reads it.
    pub fn remove_attribute(
        &mut self,
        handle: NodeHandle,
        name: &str,
    ) -> Result<bool, EngineError> {
        let data = self.document.node(self.resolve(handle)?);
        let Some(attribute) = data.attributes.find(&data.attribute_name(name)) else {
            return Ok(false);
        };
        let (namespace, name) = (attribute.namespace(), attribute.local_name().to_owned());
        self.erase_attribute(handle, namespace, &name)
    }

    /// Remove the attribute with this namespace and local name.
    fn erase_attribute(
        &mut self,
        handle: NodeHandle,
        namespace: AttributeNamespace,
        name: &str,
    ) -> Result<bool, EngineError> {
        let node = self.resolve(handle)?;
        if namespace == AttributeNamespace::None {
            self.note_generated_attribute(node, name);
            self.note_control_default(handle, name, None);
            if name == "value" && self.value_attribute_is_default(handle) {
                return Ok(true);
            }
        }
        let previous = self
            .document
            .node_mut(node)
            .attributes
            .remove_ns(namespace, name);
        let removed = previous.is_some();
        if removed && namespace != AttributeNamespace::None {
            self.namespaced_attribute_changed(handle, namespace, name)?;
        } else if removed {
            self.canvas_size_attribute_assigned(node, name);
            if name == "id" {
                self.radio_id_targets_changed(&[previous.as_deref().unwrap_or_default()])?;
            }
            if name == "lang" {
                self.sync_language(handle)?;
            }
            if name == "style" {
                self.sync_style_attribute(handle, node, None)?;
            }
            self.svg_attribute_changed(handle, name, None)?;
            self.remove_control_attribute(handle, name);
            if name == "type" {
                self.input_type_changed(node)?;
            }
            let table_span = self.sync_table_span_attribute(node, name, None);
            self.restyle_for_selectors(SelectorChange::Attribute {
                node,
                name: &name.to_ascii_lowercase(),
                old: previous.as_deref(),
                new: None,
            })?;
            self.note_selector_state_change();
            self.mark_dirty(
                if name == "open" && self.document.node(node).tag == ElementTag::Details {
                    InvalidationClass::Subtree
                } else if name == "disabled" {
                    InvalidationClass::Paint
                } else if table_span || self.control_attribute_changes_geometry(node, name) {
                    InvalidationClass::Intrinsic
                } else {
                    InvalidationClass::Accessibility
                },
            );
        }
        Ok(removed)
    }

    pub fn set_property(
        &mut self,
        handle: NodeHandle,
        property: StyleProperty,
        value: StyleValue,
    ) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        let old_transform = (property == StyleProperty::Transform).then(|| {
            div_style::value_from_computed(self.document.node(node).computed_style(), property)
        });
        let staged = self.staged_authored_property(handle, property, value)?;
        let attribute = self.style_attribute_without(handle, &[property], &[]);
        if staged.is_none() && attribute.is_none() {
            return Ok(());
        }
        let candidate =
            staged.unwrap_or_else(|| self.slots[handle.index as usize].authored.editable());
        let previous = self.replace_inline_block(handle, candidate, attribute);
        if let Err(error) = self.refresh_inherited_styles(node) {
            self.restore_inline_block(handle, previous);
            return Err(error);
        }
        if old_transform.as_ref().is_some_and(|old| {
            div_style::value_from_computed(self.document.node(node).computed_style(), property)
                == *old
        }) {
            return Ok(());
        }
        self.mark_property_dirty(property, node);
        Ok(())
    }

    /// Remove the authored canonical longhands represented by `property`, the
    /// `style` attribute's included.
    /// Constructor defaults and explicit snapshot source inputs remain. A
    /// removed part of an older shorthand does not revive on recomposition.
    /// Returns false without work if no live declaration owns these fields.
    pub fn remove_property(
        &mut self,
        handle: NodeHandle,
        property: StyleProperty,
    ) -> Result<bool, EngineError> {
        let node = self.resolve(handle)?;
        let mut candidate = self.slots[handle.index as usize].authored.editable();
        let attribute = self.style_attribute_without(handle, &[property], &[]);
        if !candidate.remove(property) && attribute.is_none() {
            return Ok(false);
        }
        let old_transform = (property == StyleProperty::Transform).then(|| {
            div_style::value_from_computed(self.document.node(node).computed_style(), property)
        });
        let previous = self.replace_inline_block(handle, candidate, attribute);
        if let Err(error) = self.refresh_inherited_styles(node) {
            self.restore_inline_block(handle, previous);
            return Err(error);
        }
        if !old_transform.as_ref().is_some_and(|old| {
            div_style::value_from_computed(self.document.node(node).computed_style(), property)
                == *old
        }) {
            self.mark_property_dirty(property, node);
        }
        Ok(true)
    }

    /// Apply a schema-generated computed longhand to a resolved snapshot.
    /// Omitted fields retain their computed defaults; they must not inherit
    /// again. This input freezes the current author declarations into computed
    /// state. Scroll snapping still uses the retained Engine layout barrier,
    /// offsets and target identities. Native applications use `set_property` or
    /// framework setters to
    /// retain declarations that respond to parent and viewport changes.
    #[doc(hidden)]
    pub fn set_renderer_style(
        &mut self,
        handle: NodeHandle,
        value: RendererStyleValue,
    ) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        let property = value.property();
        // The old renderer affine setter shares the retained source route.
        // An identity legacy matrix means none; an authored identity operation
        // supplied through the native TransformList remains a specified box.
        let value = match value {
            RendererStyleValue::Transform(matrix) => StyleValue::Transform(
                div_style::TransformList(if matrix == div_style::Transform2D::IDENTITY {
                    Vec::new()
                } else {
                    vec![div_style::TransformOperation::Matrix(matrix)]
                }),
            ),
            value => StyleValue::Renderer(value),
        };
        let old_transform = (property == StyleProperty::Transform).then(|| {
            (
                self.document
                    .node(node)
                    .style
                    .has_transform_containing_block(),
                div_style::value_from_computed(self.document.node(node).computed_style(), property),
            )
        });
        let slot = &self.slots[handle.index as usize];
        if slot.native_source.is_snapshot()
            && slot.authored.contributions().is_empty()
            && slot.authored_pseudo.is_none()
            && !self.animations.has_target(handle)
            // Derived presentation can equal an explicit renderer input even
            // while its permanent source differs (for example text-area Auto
            // overflow adjusted from Visible). Retain that input before a later
            // metadata/context change removes the derived adjustment.
            && div_style::value_from_computed(slot.native_source.style(), property) == value
            && div_style::value_from_computed(self.document.node(node).computed_style(), property) == value
            && self.intrinsic_capture_width_matches(handle.index, &value)
        {
            return Ok(());
        }
        let viewport = self.css_viewport();
        let mut source = self.snapshot_base_style(node, handle.index)?;
        apply_to_computed(&mut source, property, &value, viewport)
            .map_err(|_| EngineError::PropertyType { property })?;
        let source = self.document.share_style(source);
        let slot = &mut self.slots[handle.index as usize];
        let previous_source =
            std::mem::replace(&mut slot.native_source, NativeStyleSource::Snapshot(source));
        let previous_authored = std::mem::take(&mut slot.authored);
        if let Err(error) = self.refresh_inherited_styles(node) {
            let slot = &mut self.slots[handle.index as usize];
            slot.native_source = previous_source;
            slot.authored = previous_authored;
            return Err(error);
        }
        self.commit_intrinsic_capture_width(handle.index, &value);
        if let Some((old_policy, old_value)) = old_transform {
            let style = self.document.node(node).computed_style().clone();
            self.invalidate_transform_containing_block_change(node, old_policy, &style);
            if div_style::value_from_computed(&style, property) == old_value {
                return Ok(());
            }
        }
        self.mark_property_dirty(property, node);
        Ok(())
    }

    /// Apply engine-owned derived style state. These values are explicitly
    /// excluded from the author-property inventory.
    #[doc(hidden)]
    pub fn set_internal_style(
        &mut self,
        handle: NodeHandle,
        value: RendererInternalStyleValue,
    ) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        value
            .clone()
            .apply_to(self.slots[handle.index as usize].native_source.style_mut());
        if let Some(base) = &mut self.slots[handle.index as usize].animation_base_style {
            value.clone().apply_to(base);
        }
        self.document.apply_internal_style(node, value);
        self.dirty.hit_test = true;
        self.mark_dirty(InvalidationClass::Subtree);
        Ok(())
    }

    /// Install a detached style produced for an anonymous or pseudo box.
    #[doc(hidden)]
    pub fn install_derived_style(
        &mut self,
        handle: NodeHandle,
        style: ComputedStyle,
    ) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        let source_scrollbar_width = style.scrollbar_width;
        let style = self.document.share_style(style);
        let slot = &mut self.slots[handle.index as usize];
        let previous_source =
            std::mem::replace(&mut slot.native_source, NativeStyleSource::Snapshot(style));
        let previous_authored = std::mem::take(&mut slot.authored);
        let previous_pseudo = slot
            .extra
            .as_deref_mut()
            .and_then(|extra| extra.authored_pseudo.take());
        if let Err(error) = self.refresh_inherited_styles(node) {
            let slot = &mut self.slots[handle.index as usize];
            slot.native_source = previous_source;
            slot.authored = previous_authored;
            if let Some(extra) = &mut slot.extra {
                extra.authored_pseudo = previous_pseudo;
            }
            return Err(error);
        }
        self.commit_intrinsic_capture_width(
            handle.index,
            &StyleValue::Renderer(RendererStyleValue::ScrollbarWidth(source_scrollbar_width)),
        );
        self.dirty.hit_test = true;
        self.mark_dirty(InvalidationClass::Subtree);
        Ok(())
    }

    /// Resolve inheritance before owned queries, layout and paint. Anonymous
    /// and pseudo snapshots are already resolved and retain their values.
    fn refresh_inherited_styles(&mut self, root: NodeId) -> Result<(), EngineError> {
        self.publish_native_cascade(root)
    }

    /// A specified identity transform owns positioned descendants just like
    /// a nonidentity matrix. Replacing that policy requires layout only when
    /// a real retained descendant can change its geometric containing block.
    /// Borrowed helper style IDs do not create independent element ownership.
    fn invalidate_transform_containing_block_change(
        &mut self,
        owner: NodeId,
        previous_policy: bool,
        style: &ComputedStyle,
    ) {
        if self.dirty.layout
            || previous_policy == style.has_transform_containing_block()
            || owner == self.document.root()
        {
            return;
        }
        fn collect_owned(fragment: &Fragment, nodes: &mut std::collections::HashSet<NodeId>) {
            if fragment.owns_element_box() {
                nodes.insert(fragment.node_id);
            }
            for child in &fragment.children {
                collect_owned(child, nodes);
            }
        }
        let mut owned = std::collections::HashSet::new();
        if let Some(fragment) = &self.latest_fragment {
            collect_owned(fragment, &mut owned);
        } else {
            // There is no retained layout before the first frame. The first
            // layout is normally already dirty; keep this fallback explicit.
            owned.extend(self.node_slots.keys().copied());
        }
        if !owned.contains(&owner) {
            return;
        }
        let affects = owned.iter().copied().any(|descendant| {
            if descendant == owner {
                return false;
            }
            let position = self.document.node(descendant).style.position;
            let fixed = position == div_style::Position::Fixed;
            if !fixed && position != div_style::Position::Absolute {
                return false;
            }
            // An existing position/containment owner keeps absolute geometry
            // stable. Fixed geometry is independent of position:relative.
            if style.has_layout_containment() || (!fixed && style.position.is_positioned()) {
                return false;
            }
            let mut current = self.document.node(descendant).parent;
            while !current.is_none() {
                if current == owner {
                    return true;
                }
                if owned.contains(&current) {
                    let ancestor = &self.document.node(current).style;
                    if ancestor.has_transform_containing_block()
                        || ancestor.has_layout_containment()
                        || (!fixed && ancestor.position.is_positioned())
                    {
                        return false;
                    }
                }
                current = self.document.node(current).parent;
            }
            false
        });
        if affects {
            self.mark_dirty(InvalidationClass::Layout);
        }
    }

    /// Compute native declarations once for ordinary and pseudo styles.
    fn resolve_native_declarations(
        &self,
        style: ComputedStyle,
        declarations: &AuthoredStyleDeclarations,
        parent: &ComputedStyle,
        root_font: f32,
        viewport: (f32, f32),
        is_root: bool,
    ) -> Result<ComputedStyle, EngineError> {
        let context = |style: &ComputedStyle, root_font_size, metrics| {
            let metrics: div_style::FontRelativeLengthMetrics = metrics;
            div_style::math::MathResolver {
                font_size: style.em_size(),
                root_font_size,
                viewport,
                ch: metrics.ch,
                ex: metrics.ex,
                lh: metrics.lh,
            }
        };
        let mut lengths = context(
            parent,
            root_font,
            div_style::FontRelativeLengthMetrics {
                ch: 0.0,
                ex: 0.0,
                lh: 0.0,
            },
        );
        if custom_properties::reads_font(declarations, &self.rule_set.registered) {
            // Lengths in a registered custom property are relative to the
            // element's own font, which its other declarations give.
            lengths = context(parent, root_font, self.native_font_length_metrics(parent));
            let font = self.resolve_native_declarations_with(
                style.clone(),
                declarations,
                parent,
                root_font,
                viewport,
                is_root,
                &lengths,
            )?;
            let root_font = if is_root { font.em_size() } else { root_font };
            lengths = context(&font, root_font, self.native_font_length_metrics(&font));
        }
        self.resolve_native_declarations_with(
            style,
            declarations,
            parent,
            root_font,
            viewport,
            is_root,
            &lengths,
        )
    }

    /// `lengths` is what lengths in registered custom properties are
    /// relative to.
    #[allow(clippy::too_many_arguments)]
    fn resolve_native_declarations_with(
        &self,
        mut style: ComputedStyle,
        declarations: &AuthoredStyleDeclarations,
        parent: &ComputedStyle,
        root_font: f32,
        viewport: (f32, f32),
        is_root: bool,
        lengths: &div_style::math::MathResolver,
    ) -> Result<ComputedStyle, EngineError> {
        let declarations = self.declarations_in_use(declarations, &style);
        // Custom properties and `var()` first (RFC 0014 step 4), then the
        // CSS-wide keywords, whose fields no other live declaration owns.
        let (custom, substituted) = custom_properties::substitute(
            declarations,
            &parent.custom_properties,
            &self.rule_set.registered,
            lengths,
        );
        let (substituted, font_rule) = self.font_defaults(substituted, parent);
        // Resolving an already computed snapshot often has nothing to
        // write. Even assigning the same values detaches all the fields.
        // Check for empty maps so a large inherited map costs no comparison.
        if style.font_size_basis != font_rule.basis
            || custom != div_style::CustomProperties::NONE
            || style.custom_properties != div_style::CustomProperties::NONE
        {
            style.update_derived(|fields| {
                fields.custom_properties = custom;
                fields.font_size_basis = font_rule.basis;
            });
        }
        // Flow-relative properties become physical ones, in their order.
        let substituted = match div_style::settle_virtual_properties(&substituted, &style, parent) {
            Some(settled) => std::borrow::Cow::Owned(settled),
            None => substituted,
        };
        let initial_color = substituted.iter().any(initial_color::resets_color);
        let substituted = if substituted
            .iter()
            .any(|contribution| matches!(contribution.value(), StyleValue::Wide(_)))
        {
            let mut typed = Vec::with_capacity(substituted.len());
            for contribution in substituted.iter() {
                match contribution.value() {
                    StyleValue::Wide(keyword) => {
                        contribution.project_wide(&mut style, *keyword, parent)
                    }
                    _ => typed.push(contribution.clone()),
                }
            }
            if initial_color && self.declares_dark(&typed, style.color_scheme) {
                style.update_derived(|fields| fields.color = div_style::Color::WHITE);
            }
            std::borrow::Cow::Owned(typed)
        } else {
            substituted
        };
        let user_agent = declarations.user_agent();
        let substituted =
            self.force_colors(substituted, user_agent, &mut style, parent, initial_color);
        let bound = self.bind_contextual_values(&substituted, &style, parent, root_font, is_root);
        let declarations: &[AuthoredStyleContribution] = bound.as_deref().unwrap_or(&substituted);
        let parent_font = parent.em_size();
        let parent_metrics = declarations
            .iter()
            .any(|contribution| {
                (contribution
                    .fields()
                    .contains(CanonicalStyleField::FontSize)
                    || contribution
                        .fields()
                        .contains(CanonicalStyleField::LineHeight))
                    && contribution.value().depends_on_font_metrics()
            })
            .then(|| self.native_font_length_metrics(parent));
        // Font size is computed against the parent, and all other
        // em lengths use the final cascaded size of this element.
        let mut font_style = None;
        for contribution in declarations {
            let property = &contribution.property();
            let value = contribution.value();
            if contribution
                .fields()
                .contains(CanonicalStyleField::FontSize)
            {
                let value = Self::resolve_native_lengths(
                    *property,
                    value,
                    parent_font,
                    root_font,
                    viewport,
                    parent_metrics,
                );
                contribution
                    .project_resolved(
                        font_style.get_or_insert_with(|| style.clone()),
                        &value,
                        viewport,
                    )
                    .map_err(|_| EngineError::PropertyType {
                        property: *property,
                    })?;
            }
        }
        let em = font_rule.em_size(font_style.as_ref().unwrap_or(&style).em_size());
        let (font_size, basis) = font_rule.computed(em);
        if style.font_size.to_bits() != font_size.to_bits() || style.font_size_basis != basis {
            style.update_derived(|fields| {
                fields.font_size = font_size;
                fields.font_size_basis = basis;
            });
        }
        // Metric-dependent lengths see every final font/line-height property,
        // even when width or padding was declared before the font family.
        // Ordinary declarations retain their existing font-free path.
        let metrics = if declarations
            .iter()
            .any(|contribution| contribution.value().depends_on_font_metrics())
        {
            let mut metric_style = font_style.unwrap_or_else(|| style.clone());
            metric_style.update_derived(|fields| fields.font_size = font_size);
            let mut authored_line_height = false;
            for contribution in declarations {
                let property = &contribution.property();
                let value = contribution.value();
                if value.depends_on_font_metrics() {
                    continue;
                }
                let value = value.capture_own_current_color(*property, parent.color);
                let value = Self::resolve_native_lengths(
                    *property,
                    &value,
                    if *property == StyleProperty::FontSize {
                        parent_font
                    } else {
                        em
                    },
                    if is_root && *property != StyleProperty::FontSize {
                        em
                    } else {
                        root_font
                    },
                    viewport,
                    None,
                );
                contribution
                    .project_resolved(&mut metric_style, &value, viewport)
                    .map_err(|_| EngineError::PropertyType {
                        property: *property,
                    })?;
                metric_style.update_derived(|fields| fields.font_size = font_size);
                authored_line_height |= contribution
                    .fields()
                    .contains(CanonicalStyleField::LineHeight);
            }
            if authored_line_height {
                metric_style.update_derived(|fields| {
                    if let div_style::LineHeight::Percentage(percent) = fields.line_height {
                        fields.line_height = div_style::LineHeight::Length(
                            font_size * (percent as i32) as f32 / 100.0,
                        );
                    }
                });
            }
            // A font shorthand can override a preceding line-height. Resolve
            // only the winning metric-dependent line-height after all font
            // longhands, then capture the lh basis for other declarations.
            if let Some(contribution) = declarations.iter().rev().find(|contribution| {
                contribution
                    .fields()
                    .contains(CanonicalStyleField::LineHeight)
            }) {
                let value = contribution.value();
                if contribution.property() == StyleProperty::LineHeight
                    && value.depends_on_font_metrics()
                {
                    let mut line_metrics = self.native_font_length_metrics(&metric_style);
                    line_metrics.lh = parent_metrics.expect("line-height parent metrics").lh;
                    let resolved = Self::resolve_native_lengths(
                        StyleProperty::LineHeight,
                        value,
                        em,
                        if is_root { em } else { root_font },
                        viewport,
                        Some(line_metrics),
                    );
                    contribution
                        .project_resolved(&mut metric_style, &resolved, viewport)
                        .map_err(|_| EngineError::PropertyType {
                            property: StyleProperty::LineHeight,
                        })?;
                }
            }
            Some(self.native_font_length_metrics(&metric_style))
        } else {
            None
        };
        let mut authored_line_height = false;
        let mut functions: Vec<(StyleProperty, Arc<str>)> = Vec::new();
        for contribution in declarations {
            let property = &contribution.property();
            let value = contribution.value();
            functions.retain(|(other, _)| {
                !contribution
                    .fields()
                    .intersects(div_style::CanonicalStyleFields::for_property(*other))
            });
            if let StyleValue::Contextual(value) = value {
                if value.depends_on_anchors() {
                    let mut context =
                        div_style::LengthContext::without_font(em, root_font, viewport);
                    context.metrics = metrics.unwrap_or(context.metrics);
                    functions.push((*property, value.with_pixel_lengths(&context)));
                }
            }
            // Only color captures currentColor from the parent. Keep
            // other inputs borrowed, including lists and shared strings.
            let color;
            let value = if *property == StyleProperty::Color {
                color = value.capture_own_current_color(*property, parent.color);
                &color
            } else {
                value
            };
            let value = Self::resolve_native_lengths(
                *property,
                value,
                if *property == StyleProperty::FontSize {
                    parent_font
                } else {
                    em
                },
                if is_root && *property != StyleProperty::FontSize {
                    em
                } else {
                    root_font
                },
                viewport,
                if *property == StyleProperty::FontSize {
                    parent_metrics
                } else if *property == StyleProperty::LineHeight {
                    metrics.map(|mut metrics| {
                        if let Some(parent) = parent_metrics {
                            metrics.lh = parent.lh;
                        }
                        metrics
                    })
                } else {
                    metrics
                },
            );
            contribution
                .project_resolved(&mut style, &value, viewport)
                .map_err(|_| EngineError::PropertyType {
                    property: *property,
                })?;
            style.update_derived(|fields| fields.font_size = font_size);
            if contribution
                .fields()
                .contains(CanonicalStyleField::LineHeight)
            {
                authored_line_height = true;
            }
        }
        if authored_line_height {
            style.update_derived(|fields| {
                if let div_style::LineHeight::Percentage(percent) = fields.line_height {
                    fields.line_height =
                        div_style::LineHeight::Length(font_size * (percent as i32) as f32 / 100.0);
                }
            });
        }
        style.compose_authored_boxes();
        style.resolve_current_color_dependencies();
        if !functions.is_empty() || style.anchored.is_some() {
            style.update_derived(|fields| {
                fields.anchored = (!functions.is_empty()).then(|| {
                    Arc::new(div_style::AnchoredBox {
                        functions,
                        ..Default::default()
                    })
                });
            });
        }
        self.want_css_images(&style);
        Ok(style)
    }

    fn resolve_authored_pseudo_styles(
        &self,
        index: u32,
        mut origin: ComputedStyle,
        root_font: f32,
        viewport: (f32, f32),
    ) -> Result<ComputedStyle, EngineError> {
        let authored = self.slots[index as usize].authored_pseudo.as_deref();
        for target in 0..generated_boxes::CARRIED.len() {
            let declarations = authored.and_then(|values| values[target].as_ref());
            if let Some(canonical) =
                self.carried_pseudo_declarations(index, target, declarations)?
            {
                let mut pseudo = ComputedStyle::for_pseudo(&origin);
                pseudo.inherit_properties_from(&origin);
                let pseudo = self.resolve_native_declarations(
                    pseudo, &canonical, &origin, root_font, viewport, false,
                )?;
                origin.update_derived(|fields| {
                    let destination = match target {
                        0 => &mut fields.first_line_style,
                        1 => &mut fields.first_letter_style,
                        2 => &mut fields.marker_style,
                        3 => &mut fields.placeholder_style,
                        _ => unreachable!("native pseudo target"),
                    };
                    *destination = Some(Box::new(pseudo));
                });
            }
        }
        Ok(origin)
    }

    fn resolve_native_lengths(
        property: StyleProperty,
        value: &StyleValue,
        font: f32,
        root_font: f32,
        viewport: (f32, f32),
        metrics: Option<div_style::FontRelativeLengthMetrics>,
    ) -> std::borrow::Cow<'_, StyleValue> {
        use div_style::{Edges, Gap, LengthValue};
        use std::borrow::Cow;
        let resolve = |value: LengthValue| {
            let length = if let Some(metrics) = metrics {
                value.resolve_with_font_metrics(viewport, font, root_font, metrics)
            } else {
                value.resolve(viewport, font, root_font)
            };
            LengthValue::Computed(
                if property == StyleProperty::FontSize
                    && (length.is_percent() || length.is_calculated())
                {
                    div_geometry::Length::px(
                        (font * length.value() / 100.0 + length.calc_offset()).max(0.0),
                    )
                } else {
                    length
                },
            )
        };
        Cow::Owned(match value {
            StyleValue::Contextual(value) => {
                contextual_values::resolve(property, value, font, root_font, viewport, metrics)
            }
            StyleValue::Length(value)
                if property == StyleProperty::LineHeight && !value.is_valid_for_line_height() =>
            {
                StyleValue::Length(*value)
            }
            StyleValue::Length(value) => StyleValue::Length(resolve(*value)),
            StyleValue::Edges(value) => StyleValue::Edges(Edges {
                top: resolve(value.top),
                right: resolve(value.right),
                bottom: resolve(value.bottom),
                left: resolve(value.left),
            }),
            StyleValue::Gap(value) => StyleValue::Gap(Gap {
                row: resolve(value.row),
                column: resolve(value.column),
            }),
            StyleValue::CornerRadii(value) => {
                StyleValue::CornerRadii(div_style::CornerRadii(Edges {
                    top: resolve(value.0.top),
                    right: resolve(value.0.right),
                    bottom: resolve(value.0.bottom),
                    left: resolve(value.0.left),
                }))
            }
            StyleValue::Transform(value) => {
                StyleValue::Transform(div_style::map_transform_lengths(value, &resolve))
            }
            StyleValue::Renderer(RendererStyleValue::StrokeDasharray(value)) => {
                StyleValue::Renderer(RendererStyleValue::StrokeDasharray(value.map(resolve)))
            }
            // A `calc()` line height or size computes once the font, the
            // root font and the viewport are known.
            StyleValue::Math(function)
                if property == StyleProperty::LineHeight
                    || Self::is_sizing_property(property)
                    || property.is_svg_length() =>
            {
                let metrics = metrics.unwrap_or(div_style::FontRelativeLengthMetrics {
                    ch: font * 0.5,
                    ex: font * 0.5,
                    lh: font * 1.2,
                });
                let resolver = div_style::math::MathResolver {
                    font_size: font,
                    root_font_size: root_font,
                    viewport,
                    ch: metrics.ch,
                    ex: metrics.ex,
                    lh: metrics.lh,
                };
                if Self::is_sizing_property(property) || property.is_svg_length() {
                    return match function.length_for(property, &resolver) {
                        Some(length) => {
                            Cow::Owned(StyleValue::Length(LengthValue::Computed(length)))
                        }
                        None => Cow::Borrowed(value),
                    };
                }
                match function.line_height(&resolver) {
                    Some(line_height) => {
                        StyleValue::Typography(div_style::TypographyValue::LineHeight(line_height))
                    }
                    None => return Cow::Borrowed(value),
                }
            }
            _ => return Cow::Borrowed(value),
        })
    }

    /// `width`, `height`, and their minimums and maximums: the properties
    /// whose `calc()` computes to a non-negative length-percentage.
    fn is_sizing_property(property: StyleProperty) -> bool {
        matches!(
            property,
            StyleProperty::Width
                | StyleProperty::Height
                | StyleProperty::MinWidth
                | StyleProperty::MinHeight
                | StyleProperty::MaxWidth
                | StyleProperty::MaxHeight
        )
    }

    fn native_font_length_metrics(
        &self,
        style: &ComputedStyle,
    ) -> div_style::FontRelativeLengthMetrics {
        use div_text::{FontRelativeLengthResolver, FontRelativeUnit};
        // Measured with the font the text is laid out with, in device pixels.
        let mut style = style.clone();
        style.set_raster_context(self.raster_configuration, 1.0);
        let units = FontRelativeLengthResolver::from_style_in_collection(
            &style.zoomed(self.document.zoom()),
            self.font_collection().clone(),
        );
        let unit = |unit| self.css_px(f64::from(units.resolve(1.0, unit))) as f32;
        div_style::FontRelativeLengthMetrics {
            ch: unit(FontRelativeUnit::Ch),
            ex: unit(FontRelativeUnit::Ex),
            lh: unit(FontRelativeUnit::Lh),
        }
    }

    /// Mutate validated non-style state needed by static renderer fixtures.
    #[doc(hidden)]
    pub fn set_renderer_node_state(
        &mut self,
        handle: NodeHandle,
        state: RendererNodeState,
    ) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        match state {
            RendererNodeState::Text(value) => self.document.node_mut(node).text = value,
            RendererNodeState::Replaced(value) => {
                if let Some(content) = value {
                    let resource = match content.resource {
                        ReplacedResourceKind::Image(id)
                        | ReplacedResourceKind::StaticSvg(id)
                        | ReplacedResourceKind::MediaPoster(id)
                        | ReplacedResourceKind::PackagedDocument(id) => Some(id),
                        ReplacedResourceKind::TransparentCanvas
                        | ReplacedResourceKind::MissingImage
                        | ReplacedResourceKind::BrokenImageIcon
                        | ReplacedResourceKind::InlineSvg => None,
                        // A canvas slot is only ever the node's own: a forged
                        // or stale id would alias another canvas.
                        ReplacedResourceKind::Canvas(slot) => {
                            if self.canvas_slot(node) != Some(slot) {
                                return Err(EngineError::UnknownResource);
                            }
                            None
                        }
                        ReplacedResourceKind::VideoFrame => {
                            if self.document.video_frame(node).is_none() {
                                return Err(EngineError::UnknownResource);
                            }
                            None
                        }
                    };
                    if resource.is_some_and(|id| self.document.image_resource(id).is_none()) {
                        return Err(EngineError::UnknownResource);
                    }
                }
                self.end_image_fallback(handle)?;
                self.release_overwritten_canvas_slot(node, value);
                if let Some(control) = self.controls.get_mut(&handle.index) {
                    control.native_intrinsic_sizing = false;
                    control.intrinsic_capture_scrollbar_width = None;
                }
                self.document.set_replaced_content(node, value);
            }
            RendererNodeState::TableColumnSpan(value) => {
                if value == 0 {
                    return Err(EngineError::Render(
                        "table column span must be positive".into(),
                    ));
                }
                self.document.node_mut(node).table_col_span = value;
            }
            RendererNodeState::TableRowSpan(value) => {
                self.document.node_mut(node).table_row_span = value;
            }
            RendererNodeState::FormControl(value) => {
                if let Some(control) = self.controls.get_mut(&handle.index) {
                    if value != Some(control.role) {
                        control.intrinsic_capture_scrollbar_width = None;
                    }
                }
                self.document.node_mut(node).form_control = value;
            }
            RendererNodeState::FormControlDisabled(value) => {
                self.document.node_mut(node).form_control_disabled = value;
            }
            RendererNodeState::FormControlNativeAppearance(value) => {
                self.document.node_mut(node).form_control_native_appearance = value;
            }
            RendererNodeState::EmbeddedDocument(value) => {
                if value.is_some_and(|id| self.document.image_resource(id).is_none()) {
                    return Err(EngineError::UnknownResource);
                }
                self.document.node_mut(node).embedded_document = value;
            }
            RendererNodeState::EmbeddedCanvasColor(value) => {
                self.document.node_mut(node).embedded_canvas_color = value;
            }
            RendererNodeState::ScrollLeft(value) => {
                if !value.is_finite() {
                    return Err(EngineError::Render("scroll offset must be finite".into()));
                }
                let value = self.device_px(f64::from(value)) as f32;
                let data = self.document.node(node);
                let before = (data.scroll_left, data.scroll_top);
                if data.scroll_left != value {
                    self.queue_snap_end_axis(handle, 0);
                    self.enqueue_scroll_notification(node);
                    self.end_scroll(handle);
                }
                self.document.node_mut(node).scroll_left = value;
                self.show_overlay_bars(node, before);
            }
            RendererNodeState::ScrollTop(value) => {
                if !value.is_finite() {
                    return Err(EngineError::Render("scroll offset must be finite".into()));
                }
                let value = self.device_px(f64::from(value)) as f32;
                let data = self.document.node(node);
                let before = (data.scroll_left, data.scroll_top);
                if data.scroll_top != value {
                    self.queue_snap_end_axis(handle, 1);
                    self.enqueue_scroll_notification(node);
                    self.end_scroll(handle);
                }
                self.document.node_mut(node).scroll_top = value;
                self.show_overlay_bars(node, before);
            }
            RendererNodeState::ScrollMarkerInactiveBackground(value) => {
                self.document
                    .node_mut(node)
                    .scroll_marker_inactive_background = value;
            }
            RendererNodeState::SvgForeignObject(value) => {
                self.document.node_mut(node).is_svg_foreign_object = value;
            }
        }
        self.dirty.hit_test = true;
        self.mark_dirty(InvalidationClass::Subtree);
        Ok(())
    }

    #[doc(hidden)]
    pub fn insert_renderer_pseudo(
        &mut self,
        origin: NodeHandle,
        kind: PseudoElementKind,
    ) -> Result<NodeHandle, EngineError> {
        let origin = self.resolve(origin)?;
        let node = self.document.insert_pseudo_element(origin, kind);
        let handle = self.register_native_node(node);
        if kind == PseudoElementKind::ScrollMarkerGroup {
            self.note_marker_group(origin, node);
        }
        self.mark_dirty(InvalidationClass::Subtree);
        Ok(handle)
    }

    #[doc(hidden)]
    pub fn materialize_generated_content(&mut self) -> Result<(), EngineError> {
        for node in self.document.materialize_generated_content() {
            self.register_native_node(node);
        }
        self.mark_dirty(InvalidationClass::Subtree);
        Ok(())
    }

    #[doc(hidden)]
    pub fn set_legacy_canvas_body(&mut self, body: NodeHandle) -> Result<(), EngineError> {
        let body = self.resolve(body)?;
        self.document.set_legacy_canvas_body(body);
        self.mark_dirty(InvalidationClass::Paint);
        Ok(())
    }

    /// Atomically replace the declarations for a supported pseudo-element.
    pub fn set_pseudo_style(
        &mut self,
        handle: NodeHandle,
        target: PseudoStyleTarget,
        declarations: &Style,
    ) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        let origin = self.document.node(node).computed_style().clone();
        let mut pseudo = ComputedStyle::for_pseudo(&origin);
        pseudo.inherit_properties_from(&origin);
        let viewport = self.css_viewport();
        let declarations_to_resolve = Self::canonical_declarations(declarations)?;
        let pseudo = self.resolve_native_declarations(
            pseudo,
            &declarations_to_resolve,
            &origin,
            self.document
                .node(self.rem_root())
                .computed_style()
                .em_size(),
            viewport,
            false,
        )?;
        let resolved = origin.derive(|style| {
            let destination = match target {
                PseudoStyleTarget::FirstLine => &mut style.first_line_style,
                PseudoStyleTarget::FirstLetter => &mut style.first_letter_style,
                PseudoStyleTarget::Marker => &mut style.marker_style,
                PseudoStyleTarget::Placeholder => &mut style.placeholder_style,
            };
            *destination = Some(Box::new(pseudo));
        });
        let authored = self.slots[handle.index as usize]
            .authored_pseudo
            .get_or_insert_default();
        Arc::make_mut(authored)[target as usize] = Some(declarations.clone());
        self.document.install_computed_style(node, resolved);
        self.dirty.hit_test = true;
        self.mark_dirty(InvalidationClass::Subtree);
        Ok(())
    }

    pub fn register_image_resource(
        &mut self,
        source: impl Into<String>,
        mime_type: impl Into<String>,
        sha256: impl Into<String>,
        bytes: impl Into<Vec<u8>>,
    ) -> ImageResourceId {
        self.document
            .register_image_resource(source, mime_type, sha256, bytes)
    }

    pub fn set_image_resource(
        &mut self,
        handle: NodeHandle,
        resource: ImageResourceId,
        intrinsic_size: Option<(f32, f32)>,
    ) -> Result<(), EngineError> {
        if self.document.image_resource(resource).is_none() {
            return Err(EngineError::UnknownResource);
        }
        let node = self.resolve(handle)?;
        let (intrinsic_width, intrinsic_height) = intrinsic_size
            .map(|(width, height)| (Some(width), Some(height)))
            .unwrap_or((None, None));
        let intrinsic_ratio = intrinsic_size
            .and_then(|(width, height)| (width > 0.0 && height > 0.0).then_some((width, height)));
        if let Some(control) = self.controls.get_mut(&handle.index) {
            control.native_intrinsic_sizing = false;
            control.intrinsic_capture_scrollbar_width = None;
        }
        self.end_image_fallback(handle)?;
        self.release_canvas_slot(node);
        self.document.set_replaced_content(
            node,
            Some(ReplacedContent {
                resource: ReplacedResourceKind::Image(resource),
                intrinsic_width,
                intrinsic_height,
                intrinsic_ratio,
            }),
        );
        self.mark_dirty(InvalidationClass::Intrinsic);
        Ok(())
    }

    /// Reflect one independent native radius axis from the current computed
    /// source. This does not reduce overlaps or substitute a layout-box size.
    pub fn radius_axis_length(
        &self,
        handle: NodeHandle,
        property: StyleProperty,
    ) -> Result<div_style::LengthValue, EngineError> {
        let node = self.resolve(handle)?;
        self.document
            .node(node)
            .computed_style()
            .border_radius_axis_length(property)
            .ok_or(EngineError::InvalidInput(
                "property is not a native radius axis",
            ))
    }

    pub fn computed_style(
        &self,
        handle: NodeHandle,
    ) -> Result<&div_style::ComputedStyle, EngineError> {
        Ok(self.document.node(self.resolve(handle)?).computed_style())
    }

    pub fn cursor(&self, handle: NodeHandle) -> Result<div_style::Cursor, EngineError> {
        let mut current = Some(handle);
        while let Some(node) = current {
            self.resolve(node)?;
            if let Some(cursor) = self
                .cascaded_declarations(node.index)?
                .declarations
                .contributions()
                .iter()
                .find_map(|contribution| {
                    if contribution
                        .fields()
                        .contains(div_style::CanonicalStyleField::Cursor)
                    {
                        if let StyleValue::Cursor(cursor) = contribution.value() {
                            return Some(*cursor);
                        }
                    }
                    None
                })
            {
                return Ok(cursor);
            }
            current = self.parent(node)?;
        }
        Ok(div_style::Cursor::Auto)
    }

    pub fn element_tag(&self, handle: NodeHandle) -> Result<ElementTag, EngineError> {
        Ok(self.document.node(self.resolve(handle)?).tag)
    }

    /// An authored element's local name, as DOM `Element.localName` reports
    /// it: the name it was created with, else its kind's default. Text, the
    /// viewport root and generated pseudo-elements have none.
    pub fn local_name(&self, handle: NodeHandle) -> Result<Option<&str>, EngineError> {
        let node = self.document.node(self.resolve(handle)?);
        if node.pseudo_kind.is_some() {
            return Ok(None);
        }
        Ok(node.local_name())
    }

    /// Whether this handle identifies an authored element rather than text or
    /// a generated pseudo-element.
    pub fn is_authored_element(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        let node = self.document.node(self.resolve(handle)?);
        Ok(node.tag != ElementTag::Text && node.pseudo_kind.is_none())
    }

    pub fn scroll_offset(&self, handle: NodeHandle) -> Result<(f64, f64), EngineError> {
        let (x, y) = self.device_scroll_offset(handle)?;
        let zoom = self.document.element_zoom(self.resolve(handle)?);
        Ok((self.css_scroll(x / zoom), self.css_scroll(y / zoom)))
    }

    /// The retained scroll offset, in the layout's device pixels.
    fn device_scroll_offset(&self, handle: NodeHandle) -> Result<(f64, f64), EngineError> {
        let node = self.resolve(handle)?;
        let node = self.document.node(node);
        Ok((node.scroll_left as f64, node.scroll_top as f64))
    }

    /// Resolve pending layout and return an owned scroll-area snapshot.
    /// Elements without a layout box have no metrics.
    pub fn scroll_metrics(
        &mut self,
        handle: NodeHandle,
    ) -> Result<Option<ScrollMetrics>, EngineError> {
        let node = self.resolve(handle)?;
        if !self.node_is_connected(node) {
            return Ok(None);
        }
        self.update()?;
        let Some(area) = self.layout_scroll_area(node) else {
            return Ok(None);
        };
        let client = area.client_rect.size;
        let content = area.content_rect.size;
        let zoom = self.document.element_zoom(node);
        let css = |value: div_geometry::LayoutUnit| self.css_px(value.to_f64() / zoom);
        Ok(Some(ScrollMetrics {
            client_width: css(client.width),
            client_height: css(client.height),
            scroll_width: css(content.width),
            scroll_height: css(content.height),
        }))
    }

    pub fn scroll_to(&mut self, handle: NodeHandle, x: f64, y: f64) -> Result<(), EngineError> {
        if !x.is_finite() || !y.is_finite() {
            return Err(EngineError::Render("scroll offsets must be finite".into()));
        }
        let zoom = self.document.element_zoom(self.resolve(handle)?);
        self.scroll_to_device(handle, self.device_px(x * zoom), self.device_px(y * zoom))
    }

    /// [`Self::scroll_to`] with an offset in device pixels.
    fn scroll_to_device(&mut self, handle: NodeHandle, x: f64, y: f64) -> Result<(), EngineError> {
        self.resolve(handle)?;
        let (x, y) = self.clamp_scroll_offset(handle, x, y)?;
        let (x, y) = self.resolve_native_scroll_endpoint(handle, x, y)?;
        self.scroll_to_resolved(handle, x, y)
    }

    /// Publish a legal offset, in device pixels.
    pub(crate) fn scroll_to_resolved(
        &mut self,
        handle: NodeHandle,
        x: f32,
        y: f32,
    ) -> Result<(), EngineError> {
        // An animated scroll that is stopped reports its end before the new
        // scroll reports its offset.
        if self.stop_scroll_animation(handle) {
            self.end_scroll(handle);
        }
        if self.move_scroller(handle, x, y)? {
            self.end_scroll(handle);
        }
        Ok(())
    }

    /// Publish a legal offset, in device pixels, of a scroll that goes on.
    /// Whether it moved anything.
    pub(crate) fn move_scroller(
        &mut self,
        handle: NodeHandle,
        x: f32,
        y: f32,
    ) -> Result<bool, EngineError> {
        let node = self.resolve(handle)?;
        self.scroll_buttons.pending_end_axes.remove(&handle);
        self.stop_scroll_animation(handle);
        let data = self.document.node(node);
        let before = (data.scroll_left, data.scroll_top);
        if before == (x, y) {
            return Ok(false);
        }
        let data = self.document.node_mut(node);
        data.scroll_left = x;
        data.scroll_top = y;
        self.invalidate_scroll(node);
        self.show_overlay_bars(node, before);
        // Programmatic scrolling samples the same retained timeline without
        // advancing the document clock or calling application callbacks.
        self.sample_progress_animations_after_layout()?;
        Ok(true)
    }

    fn invalidate_scroll(&mut self, node: NodeId) {
        self.enqueue_scroll_notification(node);
        self.scroll_motion.moved += 1;
        let (sticky, holds_viewport_fixed) = self.scroll_dependencies(node);
        self.dirty.hit_test = true;
        let class = if sticky {
            InvalidationClass::Layout
        } else if holds_viewport_fixed
            || matches!(
                self.document.node(node).form_control,
                Some(FormControlRole::TextInput | FormControlRole::TextArea)
            )
        {
            // A text control paints its own text at the scroll offset.
            InvalidationClass::Paint
        } else {
            InvalidationClass::Composite
        };
        let before = self.dirty;
        self.mark_dirty_node(class, node);
        if class != InvalidationClass::Layout {
            self.dirty.paint = before.paint;
            self.dirty.compositing = before.compositing;
            self.dirty.scrolled = true;
        }
    }

    pub fn scroll_by(&mut self, handle: NodeHandle, dx: f64, dy: f64) -> Result<(), EngineError> {
        if !dx.is_finite() || !dy.is_finite() {
            return Err(EngineError::InvalidInput("scroll deltas must be finite"));
        }
        self.resolve(handle)?;
        self.update()?;
        let (dx, dy) = (self.device_px(dx), self.device_px(dy));
        let (x, y) = self.resolve_native_scroll_displacement(handle, dx, dy)?;
        self.scroll_to_resolved(handle, x, y)
    }

    /// The legal offset nearest to one in device pixels.
    pub(crate) fn clamp_scroll_offset(
        &mut self,
        handle: NodeHandle,
        x: f64,
        y: f64,
    ) -> Result<(f32, f32), EngineError> {
        let node = self.resolve(handle)?;
        self.update()?;
        if let Some((left, right)) = self.text_line_scroll_range(node) {
            return Ok(((x as f32).clamp(left, right), 0.0));
        }
        Ok(self
            .layout_scroll_area(node)
            .map_or((0.0, 0.0), |area| area.clamp_offset(x, y)))
    }

    /// Style of the real retained formatting/scroll box. Anonymous content
    /// inherits only the source-defined properties, rather than every authored
    /// effect or scroll property of its semantic owner.
    fn retained_scroll_style(&self, node: NodeId) -> &ComputedStyle {
        let authored = &self.document.node(node).style;
        self.layout_of(node)
            .and_then(|root| root.find_scroll_box(node))
            .map_or(authored, |box_| box_.layout_style(authored))
    }

    fn layout_scroll_area(&self, node: NodeId) -> Option<div_layout::ScrollArea> {
        self.layout_of(node)?.find_scroll_box(node)?.scroll_area
    }

    /// The size of a node's scrollport in whole device pixels, at its position
    /// in the layout.
    pub(crate) fn scrollport_size(&self, node: NodeId) -> Option<(f64, f64)> {
        let (origin, area) = self.layout_of(node).and_then(|root| {
            scroll_box_with_origin(root, node, div_geometry::PhysicalOffset::zero())
        })?;
        // Chromium 147's `ToPixelSnappedRect`: whole device pixels from the
        // rounded start to the rounded end.
        let snapped = |start: f64, size: f64| {
            let round = |value: f64| (value + 0.5).floor();
            round(start + size) - round(start)
        };
        Some((
            snapped(
                (origin.left + area.client_rect.x()).to_f64(),
                area.client_rect.width().to_f64(),
            ),
            snapped(
                (origin.top + area.client_rect.y()).to_f64(),
                area.client_rect.height().to_f64(),
            ),
        ))
    }

    /// Apply user wheel input through the document-owned viewport geometry.
    /// A hidden viewport remains available to programmatic scrolling only.
    /// Deltas are CSS pixels; see [`Self::scroll_wheel_by`].
    pub fn scroll_wheel(
        &mut self,
        handle: NodeHandle,
        delta_x: f64,
        delta_y: f64,
    ) -> Result<bool, EngineError> {
        self.scroll_wheel_by(handle, delta_x, delta_y, WheelGranularity::Pixel)
    }

    /// Apply user wheel input in `granularity`'s unit to one scroller, as
    /// Chromium 147's compositor does for each scroller it tries
    /// (`cc::InputHandler`, `cc/input/input_handler.cc`):
    /// - `ResolveScrollGranularityToPixels`: a line is `kPixelsPerLineStep`
    ///   (40) pixels; a page is `kMinFractionToStepWhenPaging` (0.875) of
    ///   the smaller of the scroller's client size and the viewport, at
    ///   least one pixel (`ScrollUtils::ResolveScrollPercentageToPixels`,
    ///   `cc/input/scroll_utils.cc`).
    /// - `LimitDeltaToScrollerSize` (`kLimitScrollDeltaToScrollerSize`,
    ///   enabled by default): a pixel or line scroll moves at most the
    ///   scroller's client size on each axis. Pages are not limited.
    ///
    /// Both read the scroll node's `container_bounds`, a whole number of
    /// device pixels: the client rect pixel-snapped at its position in the
    /// layout, with scroll offsets left out, at the device scale. A client
    /// box from 160.3 to 260.7 CSS px is 101 px at 1x, and one from 226.6 to
    /// 327 is 126 device px, so 100.8 CSS px, at 1.25x (pinned Chromium 147,
    /// `tests/fidelity/fixtures/wheel-limit-v1`).
    pub fn scroll_wheel_by(
        &mut self,
        handle: NodeHandle,
        delta_x: f64,
        delta_y: f64,
        granularity: WheelGranularity,
    ) -> Result<bool, EngineError> {
        if !delta_x.is_finite() || !delta_y.is_finite() {
            return Err(EngineError::InvalidInput("wheel deltas must be finite"));
        }
        let node = self.resolve(handle)?;
        self.update()?;
        if self.scrolls_by_script(handle) {
            // A scripted animation goes on to its own end (`smooth.json`,
            // `wheel_during`).
            return Ok(true);
        }
        let (Some(area), Some(client)) =
            (self.layout_scroll_area(node), self.scrollport_size(node))
        else {
            return Ok(false);
        };
        let user_x = area.overflow_x.is_scrollable();
        let user_y = area.overflow_y.is_scrollable();
        let viewport = self.device_viewport().logical_size();
        let line = self.device_px(40.0);
        let resolve = |delta: f64, client: f64, viewport: f64| match granularity {
            WheelGranularity::Pixel => self.device_px(delta).clamp(-client, client),
            WheelGranularity::Line => (delta * line).clamp(-client, client),
            WheelGranularity::Page if delta == 0.0 => 0.0,
            WheelGranularity::Page => {
                (delta.abs() * 0.875 * client.min(viewport)).max(1.0) * delta.signum()
            }
        };
        let delta_x = resolve(delta_x, client.0, viewport.0);
        let delta_y = resolve(delta_y, client.1, viewport.1);
        let before = self.device_scroll_offset(handle)?;
        self.scroll_to_device(
            handle,
            before.0 + if user_x { delta_x } else { 0.0 },
            before.1 + if user_y { delta_y } else { 0.0 },
        )?;
        Ok(self.device_scroll_offset(handle)? != before)
    }

    /// Default wheel scrolling from a hit element through its retained box
    /// ancestry. Direct `scroll_wheel` remains an explicit operation on one
    /// element; this operation respects anonymous content membership.
    /// Deltas are CSS pixels; see [`Self::scroll_wheel_from_target_by`].
    pub fn scroll_wheel_from_target(
        &mut self,
        target: NodeHandle,
        delta_x: f64,
        delta_y: f64,
    ) -> Result<bool, EngineError> {
        self.scroll_wheel_from_target_by(target, delta_x, delta_y, WheelGranularity::Pixel)
    }

    /// [`Self::scroll_wheel_from_target`] in `granularity`'s unit. Each
    /// scroller in the chain resolves and limits the deltas against its own
    /// size, as [`Self::scroll_wheel_by`] describes.
    pub fn scroll_wheel_from_target_by(
        &mut self,
        target: NodeHandle,
        delta_x: f64,
        delta_y: f64,
        granularity: WheelGranularity,
    ) -> Result<bool, EngineError> {
        if !delta_x.is_finite() || !delta_y.is_finite() {
            return Err(EngineError::InvalidInput("wheel deltas must be finite"));
        }
        let target_node = self.resolve(target)?;
        self.update()?;
        let (mut delta_x, mut delta_y) = (delta_x, delta_y);
        let mut current = Some(target);
        while let Some(handle) = current {
            let owner = self.resolve(handle)?;
            let in_scroll_box = self.scrolls_with(owner, target_node);
            if in_scroll_box && self.scroll_wheel_by(handle, delta_x, delta_y, granularity)? {
                return Ok(true);
            }
            // `overscroll-behavior` other than `auto` keeps what this scroll
            // container did not use from its ancestors.
            if in_scroll_box {
                self.keep_overscroll(owner, &mut delta_x, &mut delta_y);
                if delta_x == 0.0 && delta_y == 0.0 {
                    return Ok(false);
                }
            }
            current = self.parent(handle)?;
        }
        Ok(false)
    }

    pub fn focus(&mut self, handle: NodeHandle) -> Result<(), EngineError> {
        self.focus_with_origin(handle, FocusOrigin::Script)
            .map(|_| ())
    }

    pub fn blur(&mut self, handle: NodeHandle) -> Result<(), EngineError> {
        self.resolve(handle)?;
        if self.focused == Some(handle) {
            self.focused = None;
            self.note_selector_state_change();
            if let Ok(node) = self.resolve(handle) {
                self.write_engine_attribute(node, "data-divui-focused", None);
            }
            self.dirty.paint = true;
            self.dirty_generations.paint += 1;
            self.paint_changes.unattributed = true;
            self.mark_dirty(InvalidationClass::Accessibility);
        }
        Ok(())
    }

    pub fn focused(&self) -> Option<NodeHandle> {
        self.focused
    }

    /// Request capture of `pointer_id` by `handle`, as `setPointerCapture`.
    /// The request is pending until the pointer's next event, which first
    /// reports [`interaction::CaptureChange::Got`]. It fails for a pointer
    /// the engine has not seen and for a disconnected node, and does nothing
    /// while the pointer has no button pressed (`PointerEventManager::
    /// SetPointerCapture` in Chromium 147).
    pub fn set_pointer_capture(
        &mut self,
        pointer_id: u64,
        handle: NodeHandle,
    ) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        if !self.pointers.buttons.contains_key(&pointer_id) {
            return Err(EngineError::PointerNotFound);
        }
        if !self.node_is_connected(node) {
            return Err(EngineError::PointerCaptureDisconnected);
        }
        if self.pointers.buttons.get(&pointer_id) != Some(&0) {
            self.pointers.pending_capture.insert(pointer_id, handle);
        }
        Ok(())
    }

    /// Cancel `handle`'s pending capture of `pointer_id`, as
    /// `releasePointerCapture`. Another node's capture is kept.
    pub fn release_pointer_capture(
        &mut self,
        pointer_id: u64,
        handle: NodeHandle,
    ) -> Result<(), EngineError> {
        self.resolve(handle)?;
        if !self.pointers.buttons.contains_key(&pointer_id) {
            return Err(EngineError::PointerNotFound);
        }
        if self.pointers.pending_capture.get(&pointer_id) == Some(&handle) {
            self.pointers.pending_capture.remove(&pointer_id);
        }
        Ok(())
    }

    /// Whether `handle` holds `pointer_id`'s pending capture, as
    /// `hasPointerCapture`: true from `set_pointer_capture` on, before the
    /// capture takes effect.
    pub fn has_pointer_capture(&self, pointer_id: u64, handle: NodeHandle) -> bool {
        self.pointers.pending_capture.get(&pointer_id) == Some(&handle)
            && !self.thumb_has_capture(pointer_id, handle)
    }

    /// The node `pointer_id`'s events currently go to, if captured.
    pub fn pointer_capture(&self, pointer_id: u64) -> Option<NodeHandle> {
        self.pointer_capture.get(&pointer_id).copied()
    }

    pub fn set_animation_time(&mut self, time_ms: f64) -> Result<(), EngineError> {
        if !time_ms.is_finite() || time_ms < 0.0 {
            return Err(EngineError::Render(
                "animation time must be finite and non-negative".into(),
            ));
        }
        self.animation_time_ms = time_ms;
        self.advance_image_playback();
        self.start_awaiting_css_effects();
        self.sample_animations()?;
        self.sample_scroll_animations()?;
        self.sample_fling()?;
        self.sample_scroll_bar()?;
        self.sample_overlay_bars();
        if self.animations.has_progress_timelines() {
            self.update_once()?;
            self.sample_progress_animations_after_layout()?;
        }
        Ok(())
    }

    pub fn animation_time(&self) -> f64 {
        self.animation_time_ms
    }

    pub fn update(&mut self) -> Result<&SceneSnapshot, EngineError> {
        if !self.phase_timing {
            self.update_timed()?;
            return Ok(self.latest_scene.as_ref().expect("scene assigned"));
        }
        let started = std::time::Instant::now();
        let before = self.phase_times;
        let result = self.update_timed();
        let measured = self.phase_times;
        let phases = (measured.style + measured.layout + measured.paint_recording + measured.scene)
            .saturating_sub(before.style + before.layout + before.paint_recording + before.scene);
        self.phase_times.other += started.elapsed().saturating_sub(phases);
        result?;
        Ok(self.latest_scene.as_ref().expect("scene assigned"))
    }

    fn update_timed(&mut self) -> Result<(), EngineError> {
        // Freeze one post-layout progress-timeline snapshot per native barrier.
        // A layout-affecting sample gets a second layout without recursively
        // re-snapshotting a feedback-dependent view timeline in this barrier.
        let snapshot_needed =
            self.dirty.visual() || self.restyle_pending() || self.latest_fragment.is_none();
        self.update_once()?;
        if snapshot_needed {
            self.sample_progress_animations_after_layout()?;
        }
        if self.dirty.visual() {
            self.update_once()?;
        }
        Ok(())
    }

    fn update_once(&mut self) -> Result<&SceneSnapshot, EngineError> {
        let phase = self.phase_timing.then(std::time::Instant::now);
        self.synchronize_font_collection()?;
        self.apply_pending_selector_restyle()?;
        self.sync_generated_boxes()?;
        self.settle_styles()?;
        self.update_image_fallbacks()?;
        self.load_css_images();
        if let Some(phase) = phase {
            self.phase_times.style += phase.elapsed();
        }
        // Where layout makes text a style of its own, only layout can renew
        // it. The geometry stays, so the layout generation does too.
        if !self.dirty.layout && self.dirty.restyled() && self.document.layout_copies_text_paint() {
            self.dirty.layout = true;
        }
        if !self.dirty.layout && self.dirty.may_move_ink() {
            fn source_policy_changed(document: &NativeDocument, fragment: &Fragment) -> bool {
                fragment
                    .authored_projection
                    .as_ref()
                    .is_some_and(|record| record.source_eligibility_changed(document, fragment))
                    || fragment
                        .children
                        .iter()
                        .any(|child| source_policy_changed(document, child))
            }
            if self
                .latest_fragment
                .as_ref()
                .filter(|fragment| div_layout::has_projections(fragment))
                .is_some_and(|fragment| source_policy_changed(&self.document, fragment))
            {
                // A source-policy transition returns to the actual producer.
                // This check does not run for idle scenes or geometry reads.
                self.mark_dirty(InvalidationClass::Layout);
            } else {
                self.refresh_retained_scroll_overflow();
            }
        }
        if !self.dirty.layout && self.latest_fragment.is_some() {
            self.refresh_scroll_button_states();
        }
        let mut synced_top_layer = false;
        if self.dirty.hit_test && !self.dirty.layout {
            if let Some(fragment) = self.latest_fragment.clone() {
                // The list holds the backdrops' boxes.
                self.sync_top_layer_to_document()?;
                synced_top_layer = true;
                self.invalidate_hit_map(&fragment, false);
            }
            self.dirty.hit_test = false;
        }
        self.sync_browser_controls()?;
        self.sync_canvas_scheme();
        if !self.dirty.visual() {
            return self
                .latest_scene
                .as_ref()
                .ok_or_else(|| EngineError::Render("missing initial scene".into()));
        }
        if !synced_top_layer {
            self.sync_top_layer_to_document()?;
        }
        let hidden_details_content = self.hide_closed_details_content();
        let unboxed_svg_content = self.hide_unboxed_svg_content();
        let svg_html_styles = self.use_svg_html_styles();
        let image_styles = self.use_image_fallback_styles();
        let viewport = self.device_viewport();
        let (width, height) = viewport.logical_size();
        let phase = self.phase_timing.then(std::time::Instant::now);
        if self.dirty.layout || self.latest_fragment.is_none() {
            self.relocate_owned_scroll_buttons()?;
            self.refresh_native_control_geometry();
            let root_style = &self.document.node(self.document.root()).style;
            let direction = root_style
                .direction
                .writing_direction(root_style.writing_mode);
            let space = div_layout::ConstraintSpace::for_root_with_writing_direction(
                div_geometry::LayoutUnit::from_f64(width),
                div_geometry::LayoutUnit::from_f64(height),
                direction,
            );
            let mut fragment = self.layout_cache.layout(&mut self.document, &space);
            // The same tree again: its hit map is the current one.
            let looked = std::mem::take(&mut self.looked_at_layout);
            let mut unchanged = self.layout_cache.is_unchanged() && !looked;
            fn collect_clamped_offsets(
                fragment: &Fragment,
                document: &NativeDocument,
                seen: &mut [bool],
                changes: &mut Vec<(NodeId, f32, f32)>,
            ) {
                if let Some(area) = fragment.scroll_area.filter(|_| fragment.owns_scroll_box()) {
                    if !std::mem::replace(&mut seen[fragment.node_id.index()], true) {
                        let node = document.node(fragment.node_id);
                        let line = (node.scroll_left != 0.0)
                            .then(|| {
                                div_layout::text_control::line_scroll_range(document, fragment)
                            })
                            .flatten();
                        let (x, y) = match line {
                            Some((left, right)) => (node.scroll_left.clamp(left, right), 0.0),
                            None => {
                                area.clamp_offset(node.scroll_left as f64, node.scroll_top as f64)
                            }
                        };
                        if (node.scroll_left, node.scroll_top) != (x, y) {
                            changes.push((fragment.node_id, x, y));
                        }
                    }
                }
                for child in &fragment.children {
                    collect_clamped_offsets(child, document, seen, changes);
                }
            }
            let mut changes = Vec::new();
            collect_clamped_offsets(
                &fragment,
                &self.document,
                &mut vec![false; self.document.node_count()],
                &mut changes,
            );
            if !changes.is_empty() {
                for (node, x, y) in changes {
                    let data = self.document.node_mut(node);
                    data.scroll_left = x;
                    data.scroll_top = y;
                    self.enqueue_scroll_notification(node);
                }
                // Sticky descendants also consume the retained offsets.
                fragment = self.layout_cache.layout(&mut self.document, &space);
                unchanged = false;
            }
            if self.settle_native_snap_after_layout(&fragment) {
                // Retained snap offsets and sticky descendants are recorded
                // from the same final-state layout, without shifting fixtures.
                fragment = self.layout_cache.layout(&mut self.document, &space);
                unchanged = false;
            }
            let fragment = Arc::new(fragment);
            let had_svg_html = !self.svg_html_boxes().is_empty();
            self.lay_out_svg_html(&fragment);
            unchanged &= !had_svg_html && self.svg_html_boxes().is_empty();
            self.stats.layouts += 1;
            // The map is made of the tree, of styles and scroll offsets that
            // layout would have seen change, and of the top layer's order
            // and backdrops.
            if !unchanged || !self.document.top_layer().is_empty() {
                self.invalidate_hit_map(
                    &fragment,
                    !hidden_details_content.is_empty()
                        || !unboxed_svg_content.is_empty()
                        || !image_styles.is_empty(),
                );
            }
            self.latest_fragment = Some(fragment);
            self.release_nodes_of_replaced_layout();
            self.scroll_buttons.dirty = true;
        }
        if let Some(phase) = phase {
            self.phase_times.layout += phase.elapsed();
        }
        self.refresh_scroll_button_states();
        let fragment = self
            .latest_fragment
            .as_ref()
            .expect("visual dirtiness always establishes a fragment")
            .clone();
        self.sync_selected_text()?;
        let mut changes = self.paint_changes.take();
        if matches!(&changes, div_paint::RecordingChanges::Nodes(nodes) if nodes.is_empty()) {
            // Something asked for a frame without naming what changed.
            changes =
                div_paint::RecordingChanges::Unknown(div_paint::FullRecordReason::Unattributed);
        }
        let phase = self.phase_timing.then(std::time::Instant::now);
        div_paint::set_svg_html(self.svg_html_boxes());
        let recording = if self.layered_paint_capture_enabled {
            self.recording_reuse.forget();
            record_fragment_with_program(&self.document, &fragment, viewport)
                .map(|capture| (capture.canonical.clone(), Some(capture)))
        } else {
            div_paint::record_fragment_with_reuse(
                &self.document,
                &fragment,
                viewport,
                &mut self.recording_reuse,
                self.stats.layouts,
                changes,
            )
            .map(|recording| (recording, None))
        };
        div_paint::set_svg_html(Default::default());
        self.restore_image_styles(image_styles);
        self.restore_svg_html_styles(svg_html_styles);
        self.restore_unboxed_svg_content(unboxed_svg_content);
        self.restore_closed_details_content(hidden_details_content);
        self.note_painted_images();
        let (recording, capture) = recording.map_err(EngineError::Render)?;
        if let Some(phase) = phase {
            self.phase_times.paint_recording += phase.elapsed();
        }
        let phase = self.phase_timing.then(std::time::Instant::now);
        self.stats.paints += 1;
        let generation = SceneGeneration(self.stats.scenes + 1);
        let damage = vec![SceneRect {
            x: 0.0,
            y: 0.0,
            width: width as f32,
            height: height as f32,
        }];
        // Presenting a frame reads none of the retained scene's identities.
        let retained = (self.retained_scene_enabled || capture.is_some())
            .then(|| self.retained_scene_plan(&fragment, &recording))
            .transpose()?;
        let scene = if let Some((capture, retained)) = capture.zip(retained.as_ref()) {
            let capture = self.bind_layered_paint_capture(capture, retained)?;
            SceneSnapshot::new_with_layered_capture(generation, capture, fragment, damage)
        } else {
            SceneSnapshot::new(generation, recording, fragment, damage)
        }
        .with_presentation(self.viewport, self.raster_configuration);
        self.latest_scene = Some(match retained {
            None => scene,
            Some(retained) => scene
                .with_retained_scene(retained)
                .map_err(|error| match error {
                    div_compositor::RetainedSceneError::AllocationFailure => {
                        EngineError::AllocationFailure
                    }
                    other => EngineError::Render(other.to_string()),
                })?,
        });
        if let Some(phase) = phase {
            self.phase_times.scene += phase.elapsed();
        }
        self.stats.scenes += 1;
        self.discard_changed_scroll_dependencies();
        let accessibility = self.dirty.accessibility;
        self.dirty = DirtyState {
            accessibility,
            ..DirtyState::default()
        };
        Ok(self.latest_scene.as_ref().expect("scene assigned"))
    }

    /// Give each scene from the next visual update on the identities of its
    /// layers, effects, clips and scroll boxes
    /// ([`SceneSnapshot::retained_scene`]). They name every box of the page,
    /// and nothing that shows a frame reads them, so they are off by default.
    pub fn set_retained_scene_enabled(&mut self, enabled: bool) {
        if self.retained_scene_enabled == enabled {
            return;
        }
        self.retained_scene_enabled = enabled;
        self.mark_dirty(InvalidationClass::Paint);
    }

    /// Opt in to owned diagnostic paint partitions on the next visual update.
    /// This leaves ordinary canonical presentation selected. Layered replay and
    /// independent animation admission still require their exact runtime gates.
    pub fn set_layered_paint_capture_enabled(&mut self, enabled: bool) {
        if self.layered_paint_capture_enabled == enabled {
            return;
        }
        self.layered_paint_capture_enabled = enabled;
        self.mark_dirty(InvalidationClass::Paint);
    }

    pub fn layered_paint_capture_enabled(&self) -> bool {
        self.layered_paint_capture_enabled
    }

    /// Selects how recordings use the previous frame's recording (RFC 0006
    /// A4). [`RecordingReuseMode::DryRun`](div_paint::RecordingReuseMode)
    /// records every frame fresh and checks which fragment recordings could
    /// have been reused. Not stable API: it exists for the reuse gate and may
    /// change in any release.
    #[doc(hidden)]
    pub fn set_recording_reuse_mode(&mut self, mode: div_paint::RecordingReuseMode) {
        self.recording_reuse.set_mode(mode);
    }

    /// What recording reuse decided and found since the last
    /// [`Engine::take_recording_reuse_report`]. Not stable API.
    #[doc(hidden)]
    pub fn recording_reuse_report(&self) -> &div_paint::RecordingReuseReport {
        self.recording_reuse.report()
    }

    /// Returns and resets the recording reuse report. Not stable API.
    #[doc(hidden)]
    pub fn take_recording_reuse_report(&mut self) -> div_paint::RecordingReuseReport {
        self.recording_reuse.take_report()
    }

    pub fn scene(&mut self) -> Result<SceneSnapshot, EngineError> {
        self.commit_drawn_canvas_frames();
        Ok(self.update()?.clone())
    }

    pub fn hit_test(&mut self, x: f32, y: f32) -> Result<Option<NodeHandle>, EngineError> {
        if !x.is_finite() || !y.is_finite() {
            return Err(EngineError::InvalidInput("hit coordinates must be finite"));
        }
        self.update()?;
        let (x, y) = self.device_point(x, y);
        let map = self.hit_map();
        Ok(
            if let Some(indices) = map.candidates(x, y, &self.viewport) {
                self.hit_from(map, x, y, indices.iter().map(|&i| &map.entries[i]))
            } else {
                self.hit_from(map, x, y, map.entries.iter().rev())
            },
        )
    }

    fn hit_from<'a>(
        &self,
        map: &hit_map::Map,
        x: f32,
        y: f32,
        entries: impl Iterator<Item = &'a HitEntry>,
    ) -> Option<NodeHandle> {
        for entry in entries {
            let (local_x, local_y) = map.worlds.project(entry.world_to_local, x, y);
            let hits_box = entry.takes_hits
                && rounded_rect_contains(
                    local_x,
                    local_y,
                    entry.width,
                    entry.height,
                    [(0.0, 0.0); 4],
                );
            if (hits_box || entry.outer_svg) && map.worlds.contains(entry.clips, x, y) {
                let shape = if entry.outer_svg {
                    self.svg_descendant_at(entry.node, local_x, local_y)
                } else {
                    None
                };
                if !hits_box && shape.is_none() {
                    continue;
                }
                if entry
                    .svg_html
                    .is_some_and(|(svg, html)| self.svg_covers_html(svg, html, x, y))
                {
                    continue;
                }
                let Some(&index) = self.node_slots.get(&self.authored_owner(entry.node)) else {
                    continue;
                };
                let handle = self.handle_for_slot(index);
                // Below the root element's box the canvas is still the root
                // element's: a press there, or one that only inert content
                // is under, targets `<html>`. The dialog-v1 capture records
                // it (`remove_open_attribute`).
                let bar = self.overlay_bar_over(entry.node, x, y);
                if let Some(scroller) = bar.filter(|node| *node != self.document.root()) {
                    return self.node_handle(scroller);
                }
                if entry.node == self.document.root() || bar.is_some() {
                    let html = self
                        .document
                        .document_element()
                        .and_then(|html| self.node_slots.get(&html))
                        .map(|&html| self.handle_for_slot(html));
                    return Some(html.unwrap_or(handle));
                }
                // Inert content is not hit: the press goes to what is under
                // it (RFC 0015, Proposal 4).
                if self.is_inert(handle) {
                    continue;
                }
                let handle = self.closed_select_hit(handle);
                return Some(shape.unwrap_or(handle));
            }
        }
        None
    }

    /// Owned border-box rectangles in layout order, in logical viewport
    /// coordinates after scrolling and transforms. Input eligibility,
    /// visibility, and clipping do not remove layout boxes from this query.
    pub fn client_rects(&mut self, handle: NodeHandle) -> Result<Vec<SceneRect>, EngineError> {
        let node = self.resolve(handle)?;
        if !self.node_is_connected(node) {
            return Ok(Vec::new());
        }
        self.update()?;
        let rects = self.hit_map().rects.get(&node).into_iter().flatten();
        let shape = self.svg_descendant_rect(node);
        Ok(rects
            .copied()
            .chain(shape)
            .map(|rect| self.css_rect(rect))
            .collect())
    }

    /// Bounds of all nonempty border-box fragments. If every fragment is
    /// empty, return the final rectangle, matching Chromium's ordered union;
    /// if there is no layout box, return `None`.
    pub fn bounds(&mut self, handle: NodeHandle) -> Result<Option<SceneRect>, EngineError> {
        let node = self.resolve(handle)?;
        if !self.node_is_connected(node) {
            return Ok(None);
        }
        self.update()?;
        Ok(self.node_bounds(node).map(|rect| self.css_rect(rect)))
    }

    /// Test connectivity without layout work or focus side effects.
    pub fn is_connected(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        Ok(self.node_is_connected(self.resolve(handle)?))
    }

    fn node_is_connected(&self, mut node: NodeId) -> bool {
        // Origin-owned buttons can be absent from the presentation tree while
        // hidden. Their logical connection follows the live origin, so the
        // first geometry read after showing it still reaches the layout barrier.
        // Ordinary detached subtrees continue to skip unrelated layout work.
        let mut remaining = self.node_slots.len();
        while !node.is_none() {
            // Ownership and parent links must not turn malformed retained
            // state into an unbounded walk. No allocation is needed here.
            if remaining == 0 {
                return false;
            }
            remaining -= 1;
            let Some(index) = self.node_slots.get(&node).copied() else {
                return false;
            };
            if self.slots.get(index as usize).and_then(|slot| slot.node) != Some(node) {
                return false;
            }
            let handle = self.handle_for_slot(index);
            if let Some(binding) = self.scroll_buttons.bindings.get(&handle) {
                if binding.button != handle {
                    return false;
                }
                let Ok(origin) = self.resolve(binding.origin) else {
                    return false;
                };
                node = origin;
                continue;
            }
            if node == self.document.root() {
                return true;
            }
            node = self.document.node(node).parent;
        }
        false
    }

    /// [`Self::bounds`] in the layout's device pixels.
    fn node_bounds(&self, node: NodeId) -> Option<SceneRect> {
        let Some(rects) = self.hit_map().rects.get(&node) else {
            return self.svg_descendant_rect(node);
        };
        let bounds = rects
            .iter()
            .copied()
            .filter(|rect| rect.width > 0.0 && rect.height > 0.0)
            .reduce(|a, b| {
                let x = a.x.min(b.x);
                let y = a.y.min(b.y);
                SceneRect {
                    x,
                    y,
                    width: (a.x + a.width).max(b.x + b.width) - x,
                    height: (a.y + a.height).max(b.y + b.height) - y,
                }
            });
        // Chromium unions rectangles in layout order. An empty accumulator
        // is replaced even by an empty next rectangle, so an entirely empty
        // list retains its final rectangle. Once nonempty, empty boxes do
        // not enlarge the bounds.
        bounds.or_else(|| rects.last().copied())
    }

    fn handle_for_slot(&self, index: u32) -> NodeHandle {
        NodeHandle {
            document: self.id,
            index,
            generation: self.slots[index as usize].generation,
        }
    }
    fn resolve(&self, handle: NodeHandle) -> Result<NodeId, EngineError> {
        if handle.document != self.id {
            return Err(EngineError::WrongDocument);
        }
        let Some(slot) = self.slots.get(handle.index as usize) else {
            return Err(EngineError::StaleHandle);
        };
        if slot.generation != handle.generation {
            return Err(EngineError::StaleHandle);
        }
        slot.node.ok_or(EngineError::StaleHandle)
    }
    /// Marks a change that is not attributed to a node: the next recording
    /// reuses nothing.
    fn mark_dirty(&mut self, class: InvalidationClass) {
        self.paint_changes.note(class, None);
        self.mark_dirty_flags(class);
    }

    /// Marks a change of `node` only (its subtree may follow from it).
    fn mark_dirty_node(&mut self, class: InvalidationClass, node: NodeId) {
        // Another element may draw an SVG element through a reference, so its
        // change is not attributed to it alone.
        let referable = self.document.node(node).namespace == div_dom::Namespace::Svg;
        self.paint_changes.note(class, (!referable).then_some(node));
        self.mark_dirty_flags(class);
    }

    fn mark_dirty_flags(&mut self, class: InvalidationClass) {
        self.scroll_buttons.dirty = true;
        match class {
            InvalidationClass::Composite => {
                self.dirty.compositing = true;
                self.dirty_generations.compositing += 1;
            }
            InvalidationClass::Paint => {
                self.dirty.paint = true;
                self.dirty_generations.paint += 1;
            }
            InvalidationClass::Layout => {
                self.dirty.layout = true;
                self.dirty_generations.layout += 1;
            }
            InvalidationClass::Intrinsic => {
                self.dirty.layout = true;
                self.dirty_generations.intrinsic += 1;
            }
            InvalidationClass::Subtree => {
                self.dirty.layout = true;
                self.dirty_generations.tree += 1;
            }
            InvalidationClass::Accessibility => {
                self.dirty.accessibility = true;
                self.dirty_generations.accessibility += 1;
            }
        }
        if class != InvalidationClass::Accessibility {
            self.dirty.accessibility = true;
            self.dirty_generations.accessibility += 1;
        }
    }
    fn collect_hit_map(&self, fragment: &Fragment, map: hit_map::Map) -> hit_map::Map {
        // Entries and client geometry come from element boxes and forced
        // breaks. A line of plain text has neither. Keep its place among
        // its siblings, but skip the matrix, layer and clip work for it.
        fn has_geometry(doc: &NativeDocument, f: &Fragment) -> bool {
            f.forced_break.is_some()
                || f.owns_authored_projection_box() && doc.node(f.node_id).tag != ElementTag::Text
        }
        fn has_output(doc: &NativeDocument, f: &Fragment) -> bool {
            has_geometry(doc, f)
                || f.children
                    .iter()
                    .any(|child| !child.children.is_empty() || has_geometry(doc, child))
        }

        fn walk(
            document: &NativeDocument,
            html: &div_paint::SvgHtml,
            svg_html: Option<(NodeId, NodeId)>,
            fragment: &Fragment,
            parent_world: WorldTransform,
            parent_paint_offset: div_geometry::PhysicalOffset,
            inherited_hittable: bool,
            inherited_clips: hit_geometry::ClipList,
            parent_layer: &hit_order::Layer,
            ranks: &hit_order::SourceRanks,
            out: &mut Vec<HitEntry>,
            rects: &mut NodeTable<BoxRects>,
            box_worlds: &mut hit_geometry::Worlds,
        ) {
            // CSS paint placement is snapped before authored matrix/scroll
            // application. It must not be derived from transformed world bounds.
            let paint_offset = div_geometry::PhysicalOffset::new(
                parent_paint_offset.left + fragment.offset.left,
                parent_paint_offset.top + fragment.offset.top,
            );
            let started = fragment
                .owns_element_box()
                .then(|| parent_layer.of_box(fragment.node_id, document, ranks))
                .flatten();
            let starts_layer = started.is_some();
            let layer = started.as_ref().unwrap_or(parent_layer);
            let width = fragment.size.width.to_f32();
            let height = fragment.size.height.to_f32();
            let border_box = fragment.border_box_rect();
            let box_width = border_box.size.width.to_f32();
            let box_height = border_box.size.height.to_f32();
            // Out-of-flow continuation records retain transforms whose real
            // ancestors are absent from this physical fragment subtree. Use
            // the same owned reference-box operation as painting.
            let mut promoted_world = parent_world;
            let mut ancestry_hittable = inherited_hittable;
            for ancestor in &fragment.promoted_transform_ancestors {
                promoted_world = promoted_world.then(WorldTransform(
                    div_layout::promoted_ancestor_applied_transform(document, ancestor),
                ));
                ancestry_hittable &= promoted_world.is_invertible();
                // These are actual removed element boundaries. The current
                // flat style ends their inherited depth before the next box;
                // the inverse eligibility latch survives that flattening.
                promoted_world = promoted_world.flattened();
            }
            let translated = promoted_world.then(WorldTransform::translate(
                fragment.offset.left.to_f64(),
                fragment.offset.top.to_f64(),
            ));
            // Helpers retain a style source for decoration and structural
            // clips, but authored effects belong to the element's own box.
            let node_style =
                (!fragment.node_id.is_none()).then(|| &document.node(fragment.node_id).style);
            let owns_box = fragment.owns_authored_projection_box()
                && document.node(fragment.node_id).tag != ElementTag::Text;
            let world =
                if let Some(style) = node_style.filter(|style| owns_box && style.has_transform()) {
                    let resolved = div_layout::used_fragment_transform(fragment, style);
                    translated.then(WorldTransform(resolved.local_applied))
                } else {
                    translated
                };
            let box_world = world.then(WorldTransform::translate(
                border_box.offset.left.to_f64(),
                border_box.offset.top.to_f64(),
            ));
            if owns_box {
                BoxRects::add(
                    rects.place(fragment.node_id),
                    box_world.map_rect(box_width, box_height),
                );
                box_worlds.keep_first(fragment.node_id, box_world);
            }
            if let Some((node, place)) = fragment.forced_break.as_deref() {
                let world = world.then(WorldTransform::translate(
                    place.offset.left.to_f64(),
                    place.offset.top.to_f64(),
                ));
                let (width, height) = (place.size.width, place.size.height);
                BoxRects::add(
                    rects.place(*node),
                    world.map_rect(width.to_f32(), height.to_f32()),
                );
            }
            // Blink rejects the complete CSS transform before plane
            // projection. A flat child must not revive a singular ancestor.
            // Geometry queries still retain all of the layout rectangles.
            let turned_away = owns_box
                && node_style.is_some_and(|style| {
                    style.backface_visibility == div_style::BackfaceVisibility::Hidden
                })
                && world.0.matrix.shows_back();
            let subtree_hittable = ancestry_hittable && world.is_invertible() && !turned_away;
            let world_to_local = subtree_hittable.then(|| box_world.inverse()).flatten();
            let mut own_clips = inherited_clips;
            if let Some(projection) = fragment
                .authored_projection
                .as_ref()
                .filter(|_| owns_box && node_style.is_some_and(|style| style.has_transform()))
            {
                own_clips = box_worlds.without(own_clips, |clip| {
                    clip.structural_projection
                        .as_ref()
                        .is_some_and(|boundary| projection.crosses_structural_boundary(boundary))
                });
            }
            if let Some(style) = node_style {
                if let Some(inset) = style.clip_path_inset.filter(|_| owns_box) {
                    let resolve = |length: &div_geometry::Length, size: f32| {
                        if length.is_fixed() || length.is_percent() || length.is_calculated() {
                            // BasicShapeInset uses FloatValueForLength. Its
                            // calculated-length arithmetic retains the source
                            // kind and differs from a pure percent operation.
                            div_style::transform_length_for_reference_box(*length, size)
                        } else {
                            0.0
                        }
                    };
                    let top = resolve(&inset[0], box_height);
                    let right = resolve(&inset[1], box_width);
                    let bottom = resolve(&inset[2], box_height);
                    let left = resolve(&inset[3], box_width);
                    let clipped_world =
                        box_world.then(WorldTransform::translate(left as f64, top as f64));
                    if let Some(inverse) = clipped_world.inverse() {
                        box_worlds.push_clip(
                            &mut own_clips,
                            inverse,
                            HitClip {
                                width: (box_width - left - right).max(0.0),
                                height: (box_height - top - bottom).max(0.0),
                                clip_x: true,
                                clip_y: true,
                                radii: [(0.0, 0.0); 4],
                                structural_projection: None,
                                region: None,
                            },
                        );
                    }
                }
                if let Some(rect) = style.clip_rect().filter(|_| owns_box) {
                    // Every pixel the rectangle touches takes the pointer
                    // (`visual-effects-v1`, `clips.fraction`).
                    let [left, top, right, bottom] = rect.used(box_width, box_height);
                    let (left, top) = (left.floor(), top.floor());
                    let (right, bottom) = (right.ceil(), bottom.ceil());
                    let clipped_world =
                        box_world.then(WorldTransform::translate(left as f64, top as f64));
                    if let Some(inverse) = clipped_world.inverse() {
                        box_worlds.push_clip(
                            &mut own_clips,
                            inverse,
                            HitClip {
                                width: right - left,
                                height: bottom - top,
                                clip_x: true,
                                clip_y: true,
                                radii: [(0.0, 0.0); 4],
                                structural_projection: None,
                                region: None,
                            },
                        );
                    }
                }
                let region = (owns_box && style.clip_path != div_style::SvgReference::None)
                    .then(|| {
                        div_paint::BoxClipRegion::of(document, fragment, box_width, box_height)
                    })
                    .flatten();
                if let Some((region, inverse)) = region.zip(world_to_local) {
                    box_worlds.push_clip(
                        &mut own_clips,
                        inverse,
                        HitClip {
                            width: box_width,
                            height: box_height,
                            clip_x: true,
                            clip_y: true,
                            radii: [(0.0, 0.0); 4],
                            structural_projection: None,
                            region: Some(Box::new(region)),
                        },
                    );
                }
                let outer_svg = owns_box
                    && document
                        .node(fragment.node_id)
                        .replaced
                        .as_ref()
                        .is_some_and(|content| content.resource == ReplacedResourceKind::InlineSvg);
                let takes_hits = owns_box
                    && style.visibility == div_style::Visibility::Visible
                    && style.pointer_events == div_style::PointerEvents::Auto;
                let pointer_eligible = subtree_hittable && (takes_hits || outer_svg);
                if let Some(world_to_local) = world_to_local
                    .filter(|_| pointer_eligible && box_width > 0.0 && box_height > 0.0)
                {
                    out.push(HitEntry {
                        node: Engine::image_of_fallback(document, fragment.node_id),
                        world_to_local: box_worlds.keep(world_to_local),
                        width: box_width,
                        height: box_height,
                        clips: own_clips,
                        takes_hits,
                        outer_svg,
                        svg_html,
                        key: layer.key(starts_layer),
                    });
                }
                // CSS overflow uses the final layout policy, including table,
                // replaced and viewport-propagated boxes. A visible axis must
                // continue accepting the descendant ink painted on that axis.
                let effective = fragment.layout_style(style);
                if div_paint::clips_overflow(fragment, effective, document) {
                    // Nothing below this box can read an overflow clip
                    // if the rest of the walk would skip every child.
                    if html.is_empty() && !fragment.children.iter().any(|f| has_output(document, f))
                    {
                        return;
                    }
                    let geometry = div_paint::compute_overflow_clip_geometry(
                        fragment,
                        effective,
                        document,
                        paint_offset,
                        div_paint::OverflowClipContourPurpose::DirectFragmentHit,
                    );
                    let structural_projection = fragment
                        .authored_projection
                        .as_ref()
                        .filter(|projection| {
                            projection.is_structural_boundary()
                                && fragment.owns_element_box()
                                && div_layout::used_overflow_pair(document, fragment.node_id)
                                    == (div_style::Overflow::Visible, div_style::Overflow::Visible)
                                && !effective.has_paint_containment()
                        })
                        .cloned()
                        .map(Arc::new);
                    let mut push_contour =
                        |rect: (f32, f32, f32, f32),
                         axes: (bool, bool),
                         radii: [(f32, f32); 4],
                         clips: &mut hit_geometry::ClipList| {
                            let clip_world = world.then(WorldTransform::translate(
                                rect.0 as f64 - paint_offset.left.to_f64(),
                                rect.1 as f64 - paint_offset.top.to_f64(),
                            ));
                            if let Some(world_to_local) =
                                clip_world.inverse().filter(|_| axes.0 || axes.1)
                            {
                                box_worlds.push_clip(
                                    clips,
                                    world_to_local,
                                    HitClip {
                                        width: rect.2,
                                        height: rect.3,
                                        clip_x: axes.0,
                                        clip_y: axes.1,
                                        radii,
                                        structural_projection: structural_projection.clone(),
                                        region: None,
                                    },
                                );
                            }
                        };
                    // The rectangular overflow bound includes its real axes/margin.
                    // The pinned direct rounded inner check is a separate operation
                    // with physical fragment size and all computed border sides.
                    push_contour(
                        geometry.rect,
                        (geometry.clips_x, geometry.clips_y),
                        [(0.0, 0.0); 4],
                        &mut own_clips,
                    );
                    if let Some(rounded) = geometry.rounded {
                        push_contour(rounded.rect, (true, true), rounded.radii, &mut own_clips);
                    }
                }
            }
            if !html.is_empty() && owns_box {
                for (node, inner, place) in svg_html::boxes_in(document, html, fragment) {
                    walk(
                        document,
                        html,
                        Some((fragment.node_id, node)),
                        inner,
                        box_world.then(place),
                        div_geometry::PhysicalOffset::zero(),
                        subtree_hittable,
                        own_clips,
                        layer,
                        ranks,
                        out,
                        rects,
                        box_worlds,
                    );
                }
            }
            // Authored effects keep their ordinary flattening boundary even
            // when scroll state belongs to an anonymous content descendant.
            let keeps_depth = node_style.is_some_and(|style| style.preserves_3d());
            let child_world = if owns_box && !keeps_depth {
                world.flattened()
            } else {
                world
            };
            let unscrolled_child_world = child_world;
            let child_world = if fragment.owns_scroll_box() {
                let node = document.node(fragment.node_id);
                child_world.then(WorldTransform::translate(
                    -node.scroll_left as f64,
                    -node.scroll_top as f64,
                ))
            } else {
                child_world
            };
            let visit = |child: &Fragment,
                         out: &mut Vec<HitEntry>,
                         rects: &mut NodeTable<BoxRects>,
                         box_worlds: &mut hit_geometry::Worlds| {
                if !has_output(document, child) {
                    return;
                }
                let scene_layer = keeps_depth.then(|| layer.in_scene(out.len()));
                walk(
                    document,
                    html,
                    svg_html,
                    child,
                    if child.ignores_root_scroll(document) {
                        unscrolled_child_world
                    } else {
                        child_world
                    },
                    paint_offset,
                    subtree_hittable,
                    own_clips,
                    scene_layer.as_ref().unwrap_or(layer),
                    ranks,
                    out,
                    rects,
                    box_worlds,
                );
            };
            // Where a child is painted among the others.
            let place = |child: &Fragment| {
                if keeps_depth || !child.owns_element_box() {
                    (0, div_paint::paint_order::InFlowPaintPhase::BlockBackground)
                } else {
                    (
                        document.node(child.node_id).style.z_index.unwrap_or(0),
                        div_paint::paint_order::in_flow_paint_phase(child.node_id, document),
                    )
                }
            };
            let mut places = fragment.children.iter().map(place);
            let first = places.next();
            if fragment.children.len() < 2
                || !keeps_depth && places.all(|place| Some(place) == first)
            {
                // Nothing to put in order.
                for child in &fragment.children {
                    visit(child, out, rects, box_worlds);
                }
                return;
            }
            let mut children: Vec<_> = fragment.children.iter().enumerate().collect();
            children.sort_by_key(|(order, child)| {
                let z = if !child.owns_element_box() {
                    0
                } else {
                    document.node(child.node_id).style.z_index.unwrap_or(0)
                };
                (z, *order)
            });
            if keeps_depth {
                children.sort_by_key(|(_, child)| {
                    let around = div_geometry::PhysicalOffset::zero();
                    div_paint::paint_order::scene_depth(child_world.0, child, around)
                });
            }
            let child_entries_start = out.len();
            let mut paint_ranges = Vec::with_capacity(children.len());
            for (order, child) in children {
                let (z, phase) = place(child);
                let start = out.len();
                visit(child, out, rects, box_worlds);
                // A scene's children come by their depth already.
                let order = if keeps_depth { start } else { order };
                paint_ranges.push(((z, phase, order), start, out.len()));
            }
            if paint_ranges.windows(2).any(|pair| pair[0].0 > pair[1].0) {
                // Layout rectangle collection retains its original order.
                // Only input entries move into their shared paint phases.
                // Atomic flex/grid content is above later ordinary block
                // backgrounds, while positioned/effect groups remain above it.
                let mut entries: Vec<_> = out
                    .split_off(child_entries_start)
                    .into_iter()
                    .map(Some)
                    .collect();
                paint_ranges.sort_by_key(|range| range.0);
                for (_, start, end) in paint_ranges {
                    out.extend(
                        entries[start - child_entries_start..end - child_entries_start]
                            .iter_mut()
                            .filter_map(Option::take),
                    );
                }
            }
        }
        let mut entries = map.entries;
        let mut rects = map.rects;
        let mut box_worlds = map.worlds;
        walk(
            &self.document,
            &self.svg_html_boxes(),
            None,
            fragment,
            WorldTransform::IDENTITY,
            div_geometry::PhysicalOffset::zero(),
            true,
            hit_geometry::ClipList::default(),
            &hit_order::Layer::root(),
            &hit_order::SourceRanks::new(&self.document),
            &mut entries,
            &mut rects,
            &mut box_worlds,
        );
        // Boxes in one layer have the same key, and most pages are in order.
        let is_above = |a: &HitEntry, b: &HitEntry| !Arc::ptr_eq(&a.key, &b.key) && a.key > b.key;
        if entries.windows(2).any(|pair| is_above(&pair[0], &pair[1])) {
            entries.sort_by(|a, b| a.key.cmp(&b.key));
        }
        hit_map::Map {
            queries: Default::default(),
            entries,
            rects,
            worlds: box_worlds,
        }
    }
}

fn rounded_rect_contains(x: f32, y: f32, width: f32, height: f32, radii: [(f32, f32); 4]) -> bool {
    if x < 0.0 || y < 0.0 || x >= width || y >= height {
        return false;
    }
    let corners = [
        (radii[0], radii[0].0, radii[0].1),
        (radii[1], width - radii[1].0, radii[1].1),
        (radii[2], width - radii[2].0, height - radii[2].1),
        (radii[3], radii[3].0, height - radii[3].1),
    ];
    for (index, ((radius_x, radius_y), center_x, center_y)) in corners.into_iter().enumerate() {
        let in_corner = match index {
            0 => x < center_x && y < center_y,
            1 => x > center_x && y < center_y,
            2 => x > center_x && y > center_y,
            _ => x < center_x && y > center_y,
        };
        if in_corner && radius_x > 0.0 && radius_y > 0.0 {
            let dx = (x - center_x) / radius_x;
            let dy = (y - center_y) / radius_y;
            return dx * dx + dy * dy <= 1.0;
        }
    }
    true
}

#[cfg(test)]
mod semantic_insertion_tests;

/// The fragment that owns `node`'s retained scroll box, as
/// [`Fragment::find_scroll_box`] finds it, with its offset from the root
/// fragment: layout offsets only, so no scroll offset moves it.
fn scroll_box_with_origin(
    fragment: &Fragment,
    node: NodeId,
    parent: div_geometry::PhysicalOffset,
) -> Option<(div_geometry::PhysicalOffset, div_layout::ScrollArea)> {
    let origin = parent + fragment.offset;
    if fragment.node_id == node && fragment.owns_scroll_box() {
        if let Some(area) = fragment.scroll_area {
            return Some((origin, area));
        }
    }
    fragment
        .children
        .iter()
        .find_map(|child| scroll_box_with_origin(child, node, origin))
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_compositor::SoftwareCompositor;
    use div_style::{
        Color, CornerRadii, Display, Edges, LengthValue, Overflow, TransformList,
        TransformOperation,
    };

    #[test]
    fn an_ordinary_slot_has_no_extras_and_recycling_drops_them() {
        use div_style::{FontWeight, PseudoStyleTarget};
        let mut engine = font_unit_engine();
        let root = engine.root();
        let node = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(root, node).unwrap();
        engine
            .install_derived_style(node, ComputedStyle::initial())
            .unwrap();
        let first = node.index as usize;
        let ordinary = engine.clone_subtree(node).unwrap();
        assert!(engine.slots[first].extra.is_none());
        assert!(engine.slots[ordinary.index as usize].extra.is_none());
        let style = Style::default().font_weight(FontWeight::BOLD);
        engine
            .set_pseudo_style(node, PseudoStyleTarget::FirstLine, &style)
            .unwrap();
        let copy = engine.clone_subtree(node).unwrap();
        assert!(engine.slots[first].authored_pseudo.is_some());
        engine.remove(node).unwrap();
        assert!(engine.slots[first].extra.is_none());
        assert!(engine.slots[copy.index as usize].authored_pseudo.is_some());
        let next = engine.create_element(ElementTag::Div).unwrap();
        assert_eq!(next.index, node.index);
        assert!(engine.slots[first].extra.is_none());
        assert!(engine.slots[first].authored_pseudo.is_none());
    }

    #[test]
    fn style_visits_belong_to_one_element_and_one_change_event() {
        let mut engine = font_unit_engine();
        let root = engine.root();
        let node = engine.create_element(ElementTag::Div).unwrap();
        let at = node.index as usize;
        assert!(engine.slots[at].unrendered);
        engine.append_child(root, node).unwrap();
        engine.flush_style().unwrap();
        assert!(!engine.slots[at].unrendered);
        assert!(engine.slots[at].css_visit == css_animations::Visit::Idle);
        engine.remove(node).unwrap();
        assert!(!engine.slots[at].unrendered);
        let next = engine.create_element(ElementTag::Div).unwrap();
        assert_eq!(next.index, node.index);
        assert_ne!(next, node);
        assert!(engine.slots[at].unrendered);
        engine.append_child(root, next).unwrap();
        engine.flush_style().unwrap();
        assert!(!engine.slots[at].unrendered);
        engine.forget_css_effects(&[node]);
        assert!(!engine.slots[at].unrendered);
        assert!(engine.slots[at].css_visit == css_animations::Visit::Idle);
    }

    fn font_unit_engine() -> Engine {
        let mut engine = Engine::new_with_font_collection_and_options(
            ViewportMetrics::from_logical_size(640.0, 480.0, 1.0).unwrap(),
            FontCollection::deterministic_test(),
            EngineOptions {
                raster_configuration: RasterConfiguration::deterministic_aliased(false),
            },
        )
        .unwrap();
        engine
            .set_property(
                engine.root(),
                StyleProperty::FontFamily,
                div_style::FontFamilyList {
                    families: vec![div_style::FontFamily::Named("Ahem".into())],
                }
                .into(),
            )
            .unwrap();
        engine
            .set_property(
                engine.root(),
                StyleProperty::FontSize,
                LengthValue::px(20.0).into(),
            )
            .unwrap();
        engine
    }

    #[test]
    fn resolving_an_unchanged_snapshot_keeps_its_shared_fields() {
        let mut engine = font_unit_engine();
        let child = engine.create_native_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), child).unwrap();
        engine
            .set_renderer_style(
                child,
                RendererStyleValue::Width(div_geometry::Length::px(35.0)),
            )
            .unwrap();
        let id = engine.resolve(child).unwrap();
        let resolved = engine.snapshot_base_style(id, child.index).unwrap();
        let original = engine.slots[child.index as usize].native_source.style();
        assert_eq!(&resolved, original);
        assert!(div_dom::one_allocation(&resolved, original));
    }

    #[test]
    fn native_font_units_retain_nested_lengths_and_final_font_context() {
        use div_style::{FontFamily, FontFamilyList, Gap, LineHeight};
        let mut engine = font_unit_engine();
        let node = engine.create_native_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), node).unwrap();
        engine
            .set_property(node, StyleProperty::Width, LengthValue::Ch(2.0).into())
            .unwrap();
        engine
            .set_property(node, StyleProperty::Height, LengthValue::Lh(2.0).into())
            .unwrap();
        engine
            .set_property(
                node,
                StyleProperty::Padding,
                Edges::all(LengthValue::Ex(1.0)).into(),
            )
            .unwrap();
        engine
            .set_property(
                node,
                StyleProperty::Gap,
                Gap {
                    row: LengthValue::Lh(1.0),
                    column: LengthValue::Ch(1.0),
                }
                .into(),
            )
            .unwrap();
        engine
            .set_property(
                node,
                StyleProperty::BorderRadius,
                CornerRadii(Edges::all(LengthValue::Ch(0.5))).into(),
            )
            .unwrap();
        engine
            .set_property(
                node,
                StyleProperty::Transform,
                TransformList(vec![TransformOperation::Translate(
                    LengthValue::Ch(1.0),
                    LengthValue::Ex(1.0),
                )])
                .into(),
            )
            .unwrap();
        engine
            .set_property(
                node,
                StyleProperty::FontFamily,
                FontFamilyList {
                    families: vec![FontFamily::Named("Ahem".into())],
                }
                .into(),
            )
            .unwrap();
        engine
            .set_property(
                node,
                StyleProperty::LineHeight,
                LineHeight::Number(1.5).into(),
            )
            .unwrap();
        engine
            .set_property(node, StyleProperty::FontSize, LengthValue::px(30.0).into())
            .unwrap();
        let style = engine.computed_style(node).unwrap();
        assert_eq!(style.width.value(), 60.0);
        assert_eq!(style.height.value(), 90.0);
        assert_eq!(style.padding_top.value(), 24.0);
        assert_eq!(style.row_gap.unwrap().value(), 45.0);
        assert_eq!(style.column_gap.unwrap().value(), 30.0);
        assert_eq!(style.border_top_left_radius, (15.0, 15.0));
        assert_eq!(style.transform.e, 30.0);
        assert_eq!(style.transform.f, 24.0);
    }

    #[test]
    fn native_font_units_font_size_and_pseudos_use_parent_metrics() {
        let mut engine = font_unit_engine();
        let node = engine.create_native_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), node).unwrap();
        engine
            .set_property(node, StyleProperty::FontSize, LengthValue::Ex(2.0).into())
            .unwrap();
        engine
            .set_property(node, StyleProperty::Width, LengthValue::Ch(2.0).into())
            .unwrap();
        engine
            .set_pseudo_style(
                node,
                PseudoStyleTarget::FirstLine,
                &Style::default()
                    .font_size(LengthValue::Ch(2.0))
                    .width(LengthValue::Ch(3.0)),
            )
            .unwrap();
        assert_eq!(engine.computed_style(node).unwrap().font_size, 32.0);
        assert_eq!(engine.computed_style(node).unwrap().width.value(), 64.0);
        assert_eq!(
            engine
                .computed_style(node)
                .unwrap()
                .first_line_style
                .as_ref()
                .unwrap()
                .font_size,
            64.0
        );
        engine
            .set_property(
                engine.root(),
                StyleProperty::FontSize,
                LengthValue::px(30.0).into(),
            )
            .unwrap();
        let style = engine.computed_style(node).unwrap();
        assert_eq!(style.font_size, 48.0);
        assert_eq!(style.width.value(), 96.0);
        assert_eq!(style.first_line_style.as_ref().unwrap().font_size, 96.0);
        assert_eq!(
            style.first_line_style.as_ref().unwrap().width.value(),
            288.0
        );
    }

    #[test]
    fn animations_on_equal_bases_keep_their_own_effects_and_underlying_values() {
        use div_style::{AnimationOptions, FillMode, Keyframes, PropertyKeyframes};
        let mut engine = font_unit_engine();
        let mut start = |end| {
            let node = engine.create_native_element(ElementTag::Div).unwrap();
            engine.append_child(engine.root(), node).unwrap();
            engine
                .set_property(node, StyleProperty::Width, LengthValue::px(40.).into())
                .unwrap();
            let animation = engine
                .animate(
                    node,
                    PropertyKeyframes::typed(
                        StyleProperty::Width,
                        Keyframes::from_values(LengthValue::px(10.), LengthValue::px(end)),
                    )
                    .unwrap(),
                    AnimationOptions {
                        duration_ms: 100.,
                        fill: FillMode::Both,
                        ..Default::default()
                    },
                    AnimationTimeline::Document,
                )
                .unwrap();
            (node, animation)
        };
        let (a, first) = start(20.);
        let (b, second) = start(60.);
        engine.set_animation_time(50.).unwrap();
        assert_eq!(engine.computed_style(a).unwrap().width.value(), 15.);
        assert_eq!(engine.computed_style(b).unwrap().width.value(), 35.);
        engine
            .set_property(a, StyleProperty::Width, LengthValue::px(80.).into())
            .unwrap();
        engine.set_animation_time(75.).unwrap();
        engine.cancel_animation(first).unwrap();
        assert_eq!(engine.computed_style(a).unwrap().width.value(), 80.);
        assert_eq!(engine.computed_style(b).unwrap().width.value(), 47.5);
        engine.cancel_animation(second).unwrap();
        assert_eq!(engine.computed_style(b).unwrap().width.value(), 40.);
    }

    #[test]
    fn native_font_unit_animation_reacts_to_ancestor_font_changes() {
        use div_style::{AnimationOptions, FillMode, Keyframes, PropertyKeyframes};
        let mut engine = font_unit_engine();
        let node = engine.create_native_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), node).unwrap();
        engine
            .set_property(node, StyleProperty::Width, LengthValue::Ch(1.0).into())
            .unwrap();
        let animation = engine
            .animate(
                node,
                PropertyKeyframes::typed(
                    StyleProperty::Width,
                    Keyframes::from_values(LengthValue::Ch(2.0), LengthValue::Ch(4.0)),
                )
                .unwrap(),
                AnimationOptions {
                    duration_ms: 100.0,
                    fill: FillMode::Both,
                    ..AnimationOptions::default()
                },
                AnimationTimeline::Document,
            )
            .unwrap();
        engine.set_animation_time(50.0).unwrap();
        assert_eq!(engine.computed_style(node).unwrap().width.value(), 60.0);
        engine
            .set_property(
                engine.root(),
                StyleProperty::FontSize,
                LengthValue::px(30.0).into(),
            )
            .unwrap();
        assert_eq!(engine.computed_style(node).unwrap().width.value(), 90.0);
        engine.cancel_animation(animation).unwrap();
        assert_eq!(engine.computed_style(node).unwrap().width.value(), 30.0);
    }

    #[test]
    fn native_font_unit_repeated_setter_preserves_unchanged_frame_work() {
        let mut engine = font_unit_engine();
        let node = engine.create_native_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), node).unwrap();
        engine
            .set_property(node, StyleProperty::Height, LengthValue::Lh(2.0).into())
            .unwrap();
        engine.scene().unwrap();
        let stats = engine.stats();
        let generations = engine.dirty_generations();
        engine
            .set_property(node, StyleProperty::Height, LengthValue::Lh(2.0).into())
            .unwrap();
        engine.scene().unwrap();
        assert_eq!(engine.stats(), stats);
        assert_eq!(engine.dirty_generations(), generations);
    }

    #[test]
    fn native_resolved_computed_defaults_preserve_snapshots_and_native_inheritance() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(320.0, 240.0, 1.0).unwrap()).unwrap();
        let parent = engine.root();
        engine
            .set_property(
                parent,
                StyleProperty::TextIndent,
                LengthValue::px(20.0).into(),
            )
            .unwrap();
        engine
            .set_property(parent, StyleProperty::Color, Color::RED.into())
            .unwrap();
        let computed = engine.create_native_element(ElementTag::Span).unwrap();
        engine
            .set_renderer_style(computed, RendererStyleValue::FontSize(16.0))
            .unwrap();
        engine.append_child(parent, computed).unwrap();
        let initial = engine.computed_style(computed).unwrap().clone();
        assert_eq!(initial.text_indent.value(), 0.0);
        assert_eq!(initial.color, Color::BLACK);
        let native = engine.create_native_element(ElementTag::Span).unwrap();
        engine
            .set_property(native, StyleProperty::Display, Display::Inline.into())
            .unwrap();
        engine.append_child(parent, native).unwrap();
        assert_eq!(
            engine.computed_style(native).unwrap().text_indent.value(),
            20.0
        );
        assert_eq!(engine.computed_style(native).unwrap().color, Color::RED);
        let descendant = engine.create_native_element(ElementTag::Span).unwrap();
        engine.append_child(computed, descendant).unwrap();
        engine
            .set_renderer_style(computed, RendererStyleValue::Color(Color::GREEN))
            .unwrap();
        assert_eq!(
            engine.computed_style(descendant).unwrap().color,
            Color::GREEN
        );
        engine
            .set_property(
                parent,
                StyleProperty::TextIndent,
                LengthValue::px(28.0).into(),
            )
            .unwrap();
        assert_eq!(
            engine.computed_style(native).unwrap().text_indent.value(),
            28.0
        );
        assert_eq!(
            engine.computed_style(computed).unwrap().text_indent.value(),
            0.0
        );
        let clone = engine.clone_subtree(computed).unwrap();
        engine.append_child(parent, clone).unwrap();
        assert_eq!(
            engine.computed_style(clone).unwrap().text_indent.value(),
            0.0
        );
        assert_eq!(engine.computed_style(clone).unwrap().color, Color::GREEN);
        assert_eq!(initial.color, Color::BLACK);
        assert_eq!(initial.text_indent.value(), 0.0);
    }

    #[test]
    fn native_resolved_style_animation_refreshes_target_and_native_dependents() {
        use div_style::{AnimationOptions, FillMode, Keyframes, PropertyKeyframes};
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(320.0, 240.0, 1.0).unwrap()).unwrap();
        let target = engine.create_native_element(ElementTag::Div).unwrap();
        let mut style = ComputedStyle::initial();
        style.update_derived(|fields| fields.font_size = 20.0);
        engine.install_derived_style(target, style).unwrap();
        engine.append_child(engine.root(), target).unwrap();
        engine
            .set_property(target, StyleProperty::Width, LengthValue::Em(3.0).into())
            .unwrap();
        let child = engine.create_native_element(ElementTag::Div).unwrap();
        engine.append_child(target, child).unwrap();
        engine
            .set_property(child, StyleProperty::Width, LengthValue::Em(2.0).into())
            .unwrap();
        let before = engine.computed_style(target).unwrap().clone();
        let animation = engine
            .animate(
                target,
                PropertyKeyframes::typed(
                    StyleProperty::FontSize,
                    Keyframes::from_values(LengthValue::Em(1.0), LengthValue::Em(2.0)),
                )
                .unwrap(),
                AnimationOptions {
                    duration_ms: 100.0,
                    fill: FillMode::Both,
                    ..AnimationOptions::default()
                },
                AnimationTimeline::Document,
            )
            .unwrap();
        assert_eq!(engine.computed_style(target).unwrap().font_size, 16.0);
        assert_eq!(engine.computed_style(target).unwrap().width.value(), 48.0);
        assert_eq!(engine.computed_style(child).unwrap().width.value(), 32.0);
        engine.set_animation_time(50.0).unwrap();
        assert_eq!(engine.computed_style(target).unwrap().font_size, 24.0);
        assert_eq!(engine.computed_style(target).unwrap().width.value(), 72.0);
        assert_eq!(engine.computed_style(child).unwrap().width.value(), 48.0);
        engine.cancel_animation(animation).unwrap();
        assert_eq!(engine.computed_style(target).unwrap().font_size, 20.0);
        assert_eq!(engine.computed_style(target).unwrap().width.value(), 60.0);
        assert_eq!(engine.computed_style(child).unwrap().width.value(), 40.0);
        assert_eq!(before.font_size, 20.0);
        assert_eq!(before.width.value(), 60.0);
    }

    #[test]
    fn native_resolved_style_replacement_drops_previous_native_declarations() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(320.0, 240.0, 1.0).unwrap()).unwrap();
        let target = engine.create_native_element(ElementTag::Div).unwrap();
        engine
            .set_property(target, StyleProperty::Color, Color::RED.into())
            .unwrap();
        let mut style = ComputedStyle::initial();
        style.update_derived(|fields| fields.color = Color::BLUE);
        engine.install_derived_style(target, style).unwrap();
        assert_eq!(engine.computed_style(target).unwrap().color, Color::BLUE);
        engine
            .set_property(target, StyleProperty::Color, Color::RED.into())
            .unwrap();
        assert_eq!(engine.computed_style(target).unwrap().color, Color::RED);
    }

    #[test]
    fn native_resolved_repeated_computed_value_preserves_unchanged_work() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(320.0, 240.0, 1.0).unwrap()).unwrap();
        let target = engine.create_native_element(ElementTag::Div).unwrap();
        engine
            .set_renderer_style(target, RendererStyleValue::Color(Color::GREEN))
            .unwrap();
        engine.append_child(engine.root(), target).unwrap();
        engine.scene().unwrap();
        let before = engine.dirty_generations();
        engine
            .set_renderer_style(target, RendererStyleValue::Color(Color::GREEN))
            .unwrap();
        assert_eq!(engine.dirty_generations(), before);
        engine.scene().unwrap();
        assert_eq!(engine.dirty_generations(), before);
    }

    #[test]
    fn native_inheritance_computes_renderer_line_height_percentages() {
        use div_style::LineHeight;
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(320.0, 240.0, 1.0).unwrap()).unwrap();
        let root = engine.root();
        engine
            .set_property(root, StyleProperty::FontSize, LengthValue::px(24.0).into())
            .unwrap();
        engine
            .set_property(
                root,
                StyleProperty::LineHeight,
                LineHeight::Percentage(150.0).into(),
            )
            .unwrap();
        let child = engine.create_native_element(ElementTag::Span).unwrap();
        engine
            .set_property(child, StyleProperty::FontSize, LengthValue::px(40.0).into())
            .unwrap();
        engine.append_child(root, child).unwrap();
        assert_eq!(
            engine.computed_style(root).unwrap().line_height,
            LineHeight::Length(36.0)
        );
        assert_eq!(
            engine.computed_style(child).unwrap().line_height,
            LineHeight::Length(36.0)
        );
        engine
            .set_property(root, StyleProperty::FontSize, LengthValue::px(20.0).into())
            .unwrap();
        assert_eq!(
            engine.computed_style(child).unwrap().line_height,
            LineHeight::Length(30.0)
        );
        engine
            .set_property(
                root,
                StyleProperty::LineHeight,
                StyleValue::Renderer(RendererStyleValue::LineHeight(LineHeight::Percentage(
                    150.0,
                ))),
            )
            .unwrap();
        assert_eq!(
            engine.computed_style(root).unwrap().line_height,
            LineHeight::Length(30.0)
        );
        assert_eq!(
            engine.computed_style(child).unwrap().line_height,
            LineHeight::Length(30.0)
        );
    }

    #[test]
    fn native_inherited_styles_follow_parent_mutations_and_tree_changes() {
        use div_style::{Direction, LengthValue, Visibility};
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(320.0, 240.0, 1.0).unwrap()).unwrap();
        let parent = engine.create_native_element(ElementTag::Div).unwrap();
        let child = engine.create_native_element(ElementTag::Div).unwrap();
        let text = engine.create_text("native text").unwrap();
        engine.append_child(child, text).unwrap();
        engine.append_child(engine.root(), parent).unwrap();
        for (property, value) in [
            (StyleProperty::Color, Color::RED.into()),
            (StyleProperty::FontSize, LengthValue::px(20.0).into()),
            (StyleProperty::Direction, Direction::Rtl.into()),
            (
                StyleProperty::Visibility,
                StyleValue::Renderer(RendererStyleValue::Visibility(Visibility::Hidden)),
            ),
        ] {
            engine.set_property(parent, property, value).unwrap();
        }
        engine.append_child(parent, child).unwrap();
        let initial = engine.computed_style(text).unwrap().clone();
        assert_eq!(initial.color, Color::RED);
        assert_eq!(initial.font_size, 20.0);
        assert_eq!(initial.direction, Direction::Rtl);
        assert_eq!(initial.visibility, Visibility::Hidden);
        engine
            .set_property(child, StyleProperty::Color, Color::BLACK.into())
            .unwrap();
        engine
            .set_property(parent, StyleProperty::Color, Color::BLUE.into())
            .unwrap();
        engine
            .set_property(
                parent,
                StyleProperty::FontSize,
                LengthValue::px(24.0).into(),
            )
            .unwrap();
        assert_eq!(engine.computed_style(text).unwrap().color, Color::BLACK);
        assert_eq!(engine.computed_style(text).unwrap().font_size, 24.0);
        engine.detach(child).unwrap();
        assert_eq!(engine.computed_style(text).unwrap().font_size, 16.0);
        assert_eq!(
            engine.computed_style(text).unwrap().direction,
            Direction::Ltr
        );
        assert_eq!(
            engine.computed_style(text).unwrap().visibility,
            Visibility::Visible
        );
        engine.append_child(parent, child).unwrap();
        let duplicate = engine.clone_subtree(child).unwrap();
        assert_eq!(engine.computed_style(duplicate).unwrap().font_size, 16.0);
        assert_eq!(
            engine.computed_style(duplicate).unwrap().color,
            Color::BLACK
        );
        engine.append_child(parent, duplicate).unwrap();
        assert_eq!(engine.computed_style(duplicate).unwrap().font_size, 24.0);
        let resolved = engine.create_native_element(ElementTag::Div).unwrap();
        engine
            .install_derived_style(resolved, ComputedStyle::initial())
            .unwrap();
        engine.append_child(parent, resolved).unwrap();
        assert_eq!(engine.computed_style(resolved).unwrap().color, Color::BLACK);
        assert_eq!(engine.computed_style(resolved).unwrap().font_size, 16.0);
        engine.remove(parent).unwrap();
        assert_eq!(initial.color, Color::RED);
        assert_eq!(initial.font_size, 20.0);
    }

    #[test]
    fn native_inheritance_recomputes_relative_lengths_and_preserves_declaration_order() {
        use div_style::{
            LengthValue, TextWrapMode, WhiteSpace, WhiteSpaceCollapse, WhiteSpaceShorthand,
        };
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(320.0, 240.0, 1.0).unwrap()).unwrap();
        let parent = engine.create_native_element(ElementTag::Div).unwrap();
        let child = engine.create_native_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), parent).unwrap();
        engine
            .set_property(
                parent,
                StyleProperty::FontSize,
                LengthValue::px(20.0).into(),
            )
            .unwrap();
        engine
            .set_property(child, StyleProperty::FontSize, LengthValue::Em(2.0).into())
            .unwrap();
        engine
            .set_property(child, StyleProperty::Width, LengthValue::Em(3.0).into())
            .unwrap();
        engine
            .set_property(
                child,
                StyleProperty::WhiteSpace,
                WhiteSpaceShorthand {
                    collapse: WhiteSpaceCollapse::Preserve,
                    wrap: TextWrapMode::Nowrap,
                }
                .into(),
            )
            .unwrap();
        engine
            .set_property(
                child,
                StyleProperty::TextWrapMode,
                TextWrapMode::Wrap.into(),
            )
            .unwrap();
        engine.append_child(parent, child).unwrap();
        assert_eq!(engine.computed_style(child).unwrap().font_size, 40.0);
        assert_eq!(engine.computed_style(child).unwrap().width.value(), 120.0);
        assert_eq!(
            engine.computed_style(child).unwrap().white_space,
            WhiteSpace::PreWrap
        );
        engine
            .set_property(
                parent,
                StyleProperty::FontSize,
                LengthValue::px(24.0).into(),
            )
            .unwrap();
        assert_eq!(engine.computed_style(child).unwrap().font_size, 48.0);
        assert_eq!(engine.computed_style(child).unwrap().width.value(), 144.0);
        assert_eq!(
            engine.computed_style(child).unwrap().white_space,
            WhiteSpace::PreWrap
        );
        engine
            .set_property(
                child,
                StyleProperty::WhiteSpace,
                WhiteSpaceShorthand {
                    collapse: WhiteSpaceCollapse::Preserve,
                    wrap: TextWrapMode::Nowrap,
                }
                .into(),
            )
            .unwrap();
        engine
            .set_property(parent, StyleProperty::Color, Color::BLUE.into())
            .unwrap();
        assert_eq!(
            engine.computed_style(child).unwrap().white_space,
            WhiteSpace::Pre
        );
    }

    #[test]
    fn native_inheritance_computes_calculated_font_sizes_against_parent() {
        use div_geometry::Length;
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(320.0, 240.0, 1.0).unwrap()).unwrap();
        let root = engine.root();
        let child = engine.create_native_element(ElementTag::Div).unwrap();
        engine.append_child(root, child).unwrap();
        engine
            .set_property(root, StyleProperty::FontSize, LengthValue::px(20.0).into())
            .unwrap();
        engine
            .set_property(
                child,
                StyleProperty::FontSize,
                LengthValue::Computed(Length::calc_percent_px(150.0, -2.0)).into(),
            )
            .unwrap();
        engine
            .set_property(child, StyleProperty::Width, LengthValue::Em(3.0).into())
            .unwrap();
        let before = engine.computed_style(child).unwrap().clone();
        assert_eq!(before.font_size, 28.0);
        assert_eq!(before.width.value(), 84.0);
        engine
            .set_property(root, StyleProperty::FontSize, LengthValue::px(24.0).into())
            .unwrap();
        assert_eq!(engine.computed_style(child).unwrap().font_size, 34.0);
        assert_eq!(engine.computed_style(child).unwrap().width.value(), 102.0);
        assert_eq!(before.font_size, 28.0);
    }

    #[test]
    fn native_inheritance_distinguishes_percentage_and_unitless_line_heights() {
        use div_style::LineHeight;
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(320.0, 240.0, 1.0).unwrap()).unwrap();
        let root = engine.root();
        let child = engine.create_native_element(ElementTag::Div).unwrap();
        engine.append_child(root, child).unwrap();
        engine
            .set_property(root, StyleProperty::FontSize, LengthValue::px(24.0).into())
            .unwrap();
        engine
            .set_property(child, StyleProperty::FontSize, LengthValue::px(40.0).into())
            .unwrap();
        engine
            .set_property(
                root,
                StyleProperty::LineHeight,
                LineHeight::Percentage(150.0).into(),
            )
            .unwrap();
        let before = engine.computed_style(child).unwrap().clone();
        assert_eq!(before.line_height, LineHeight::Length(36.0));
        engine
            .set_property(
                root,
                StyleProperty::LineHeight,
                LineHeight::Number(1.5).into(),
            )
            .unwrap();
        assert_eq!(
            engine.computed_style(child).unwrap().line_height,
            LineHeight::Number(1.5)
        );
        assert_eq!(before.line_height, LineHeight::Length(36.0));
    }

    #[test]
    fn native_inheritance_refreshes_authored_pseudo_styles_after_origin_mutation() {
        use div_style::{FontWeight, PseudoStyleTarget};
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(320.0, 240.0, 1.0).unwrap()).unwrap();
        let root = engine.root();
        let child = engine.create_native_element(ElementTag::Div).unwrap();
        engine.append_child(root, child).unwrap();
        engine
            .set_property(root, StyleProperty::FontSize, LengthValue::px(20.0).into())
            .unwrap();
        engine
            .set_property(root, StyleProperty::Color, Color::RED.into())
            .unwrap();
        engine
            .set_pseudo_style(
                child,
                PseudoStyleTarget::FirstLine,
                &Style::default()
                    .font_size(LengthValue::Em(2.0))
                    .font_weight(FontWeight::BOLD),
            )
            .unwrap();
        let before = engine
            .computed_style(child)
            .unwrap()
            .first_line_style
            .as_ref()
            .unwrap()
            .as_ref()
            .clone();
        assert_eq!(before.font_size, 40.0);
        assert_eq!(before.color, Color::RED);
        engine
            .set_property(root, StyleProperty::FontSize, LengthValue::px(24.0).into())
            .unwrap();
        engine
            .set_property(root, StyleProperty::Color, Color::BLUE.into())
            .unwrap();
        let after = engine
            .computed_style(child)
            .unwrap()
            .first_line_style
            .as_ref()
            .unwrap();
        assert_eq!(after.font_size, 48.0);
        assert_eq!(after.color, Color::BLUE);
        assert_eq!(after.font_weight, FontWeight::BOLD);
        let clone = engine.clone_subtree(child).unwrap();
        engine.append_child(root, clone).unwrap();
        let cloned = engine
            .computed_style(clone)
            .unwrap()
            .first_line_style
            .as_ref()
            .unwrap();
        assert_eq!(cloned.font_size, 48.0);
        assert_eq!(cloned.color, Color::BLUE);
        engine.detach(child).unwrap();
        let detached = engine
            .computed_style(child)
            .unwrap()
            .first_line_style
            .as_ref()
            .unwrap();
        assert_eq!(detached.font_size, 32.0);
        assert_eq!(detached.color, Color::BLACK);
        assert_eq!(before.font_size, 40.0);
        assert_eq!(before.color, Color::RED);
    }

    #[test]
    fn native_inheritance_animated_font_resolves_relative_to_parent() {
        use div_style::{AnimationOptions, FillMode, Keyframes, PropertyKeyframes};
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(320.0, 240.0, 1.0).unwrap()).unwrap();
        let root = engine.root();
        let child = engine.create_native_element(ElementTag::Div).unwrap();
        engine.append_child(root, child).unwrap();
        engine
            .set_property(root, StyleProperty::FontSize, LengthValue::px(20.0).into())
            .unwrap();
        engine
            .set_property(child, StyleProperty::Width, LengthValue::Em(3.0).into())
            .unwrap();
        let animation = engine
            .animate(
                root,
                PropertyKeyframes::typed(
                    StyleProperty::FontSize,
                    Keyframes::from_values(LengthValue::Em(1.0), LengthValue::Em(2.0)),
                )
                .unwrap(),
                AnimationOptions {
                    duration_ms: 100.0,
                    fill: FillMode::Both,
                    ..AnimationOptions::default()
                },
                AnimationTimeline::Document,
            )
            .unwrap();
        assert_eq!(engine.computed_style(root).unwrap().font_size, 16.0);
        assert_eq!(engine.computed_style(child).unwrap().width.value(), 48.0);
        engine.set_animation_time(50.0).unwrap();
        assert_eq!(engine.computed_style(root).unwrap().font_size, 24.0);
        assert_eq!(engine.computed_style(child).unwrap().width.value(), 72.0);
        engine.cancel_animation(animation).unwrap();
        assert_eq!(engine.computed_style(root).unwrap().font_size, 20.0);
        assert_eq!(engine.computed_style(child).unwrap().width.value(), 60.0);
    }

    #[test]
    fn native_inheritance_transition_retains_a_previously_unauthored_target() {
        use div_style::{AnimationOptions, FillMode};
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(320.0, 240.0, 1.0).unwrap()).unwrap();
        let root = engine.root();
        let child = engine.create_native_element(ElementTag::Div).unwrap();
        engine.append_child(root, child).unwrap();
        engine
            .set_property(root, StyleProperty::FontSize, LengthValue::px(20.0).into())
            .unwrap();
        engine
            .set_property(child, StyleProperty::Width, LengthValue::Em(3.0).into())
            .unwrap();
        let animation = engine
            .transition(
                child,
                StyleProperty::FontSize,
                LengthValue::px(40.0),
                AnimationOptions {
                    duration_ms: 100.0,
                    fill: FillMode::Both,
                    ..AnimationOptions::default()
                },
            )
            .unwrap();
        engine.cancel_animation(animation).unwrap();
        assert_eq!(engine.computed_style(child).unwrap().font_size, 40.0);
        engine
            .set_property(root, StyleProperty::Color, Color::BLUE.into())
            .unwrap();
        assert_eq!(engine.computed_style(child).unwrap().font_size, 40.0);
        assert_eq!(engine.computed_style(child).unwrap().width.value(), 120.0);
        engine
            .set_viewport(ViewportMetrics::from_logical_size(640.0, 240.0, 1.0).unwrap())
            .unwrap();
        assert_eq!(engine.computed_style(child).unwrap().font_size, 40.0);
        assert_eq!(engine.computed_style(child).unwrap().width.value(), 120.0);
    }

    #[test]
    fn stale_and_cross_document_handles_are_rejected() {
        let mut a =
            Engine::new(ViewportMetrics::from_logical_size(100.0, 100.0, 1.0).unwrap()).unwrap();
        let mut b =
            Engine::new(ViewportMetrics::from_logical_size(100.0, 100.0, 1.0).unwrap()).unwrap();
        let child = a.create_element(ElementTag::Div).unwrap();
        a.append_child(a.root(), child).unwrap();
        a.remove(child).unwrap();
        assert_eq!(a.set_text(child, "stale"), Err(EngineError::StaleHandle));
        assert_eq!(
            b.set_text(a.root(), "foreign"),
            Err(EngineError::WrongDocument)
        );
    }

    #[test]
    fn retained_tree_supports_safe_reordering() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(100.0, 100.0, 1.0).unwrap()).unwrap();
        let root = engine.root();
        let a = engine.create_element(ElementTag::Div).unwrap();
        let b = engine.create_element(ElementTag::Div).unwrap();
        let c = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(root, a).unwrap();
        engine.append_child(root, b).unwrap();
        engine.append_child(root, c).unwrap();
        engine.insert_before(root, c, a).unwrap();
        assert_eq!(engine.children(root).unwrap(), vec![c, a, b]);
        engine.append_or_move_child(root, a).unwrap();
        assert_eq!(engine.children(root).unwrap(), vec![c, b, a]);
        assert_eq!(engine.parent(a).unwrap(), Some(root));
    }

    #[test]
    fn a_scene_is_current_until_something_waits_to_be_drawn() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap()).unwrap();
        let node = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), node).unwrap();
        let first = engine.scene().unwrap().generation();
        assert!(engine.is_scene_current(first));
        assert!(!engine.is_scene_current(SceneGeneration(first.0 + 1)));

        engine
            .set_property(node, StyleProperty::BackgroundColor, Color::RED.into())
            .unwrap();
        assert!(!engine.is_scene_current(first));
        let second = engine.scene().unwrap().generation();
        assert!(engine.is_scene_current(second));
        assert!(!engine.is_scene_current(first));
    }

    #[test]
    fn paint_changes_name_each_node_once_until_they_name_none() {
        use div_paint::{FullRecordReason, RecordingChanges};
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap()).unwrap();
        let [a, b, c, d] = [(); 4].map(|()| {
            let handle = engine.create_element(ElementTag::Div).unwrap();
            engine.resolve(handle).unwrap()
        });
        let mut changes = PaintChanges::default();
        for node in [c, a, c, b, a] {
            changes.note(InvalidationClass::Paint, Some(node));
        }
        // An accessible name draws nothing.
        changes.note(InvalidationClass::Accessibility, Some(d));
        let RecordingChanges::Nodes(named) = changes.take() else {
            panic!("the nodes are known");
        };
        assert_eq!(named, [c, a, b]);

        changes.note(InvalidationClass::Subtree, Some(a));
        changes.note(InvalidationClass::Paint, Some(b));
        assert!(changes.nodes.is_empty());
        assert!(matches!(
            changes.take(),
            RecordingChanges::Unknown(FullRecordReason::Structure)
        ));
        changes.note(InvalidationClass::Paint, None);
        assert!(matches!(
            changes.take(),
            RecordingChanges::Unknown(FullRecordReason::Unattributed)
        ));
        changes.note(InvalidationClass::Paint, Some(d));
        assert!(matches!(changes.take(), RecordingChanges::Nodes(nodes) if nodes == [d]));
    }

    #[test]
    fn unchanged_scene_performs_no_lifecycle_work() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap()).unwrap();
        let first = engine.scene().unwrap();
        let stats = engine.stats();
        let second = engine.scene().unwrap();
        assert_eq!(first.generation(), second.generation());
        assert_eq!(stats, engine.stats());
    }

    #[test]
    fn native_control_attribute_no_op_does_no_work_and_explicit_metadata_survives() {
        let mut engine = Engine::new_with_font_collection(
            ViewportMetrics::from_logical_size(640.0, 360.0, 1.0).unwrap(),
            FontCollection::deterministic_test(),
        )
        .unwrap();
        let input = engine.create_native_element(ElementTag::Input).unwrap();
        engine.append_child(engine.root(), input).unwrap();
        engine.set_attribute(input, "size", "7").unwrap();
        engine.scene().unwrap();
        let stats = engine.stats();
        engine.set_attribute(input, "size", "7").unwrap();
        engine.scene().unwrap();
        assert_eq!(stats, engine.stats());

        engine
            .set_renderer_node_state(
                input,
                RendererNodeState::Replaced(Some(ReplacedContent {
                    resource: ReplacedResourceKind::TransparentCanvas,
                    intrinsic_width: Some(80.0),
                    intrinsic_height: Some(30.0),
                    intrinsic_ratio: None,
                })),
            )
            .unwrap();
        engine.set_attribute(input, "size", "3").unwrap();
        let bounds = engine.bounds(input).unwrap().unwrap();
        assert_eq!((bounds.width, bounds.height), (80.0, 30.0));
        let clone = engine.clone_subtree(input).unwrap();
        engine.append_child(engine.root(), clone).unwrap();
        engine.set_attribute(clone, "size", "9").unwrap();
        let bounds = engine.bounds(clone).unwrap().unwrap();
        assert_eq!((bounds.width, bounds.height), (80.0, 30.0));
    }

    #[test]
    fn invalidation_runs_only_the_required_visual_stages() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap()).unwrap();
        let div = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), div).unwrap();
        engine.scene().unwrap();

        let before_paint = engine.stats();
        engine
            .set_property(div, StyleProperty::BackgroundColor, Color::RED.into())
            .unwrap();
        engine.scene().unwrap();
        assert_eq!(engine.stats().layouts, before_paint.layouts);
        assert_eq!(engine.stats().paints, before_paint.paints + 1);

        let before_accessibility = engine.stats();
        engine.set_attribute(div, "aria-label", "sample").unwrap();
        let generation = engine.scene().unwrap().generation();
        assert_eq!(engine.stats(), before_accessibility);
        assert_eq!(generation.0, before_accessibility.scenes);
    }

    #[test]
    fn compositor_distinguishes_owned_recordings_with_equal_document_generations() {
        for scale in [1.0, 1.25, 1.5, 2.0, 3.0] {
            let mut scenes = Vec::new();
            for color in [Color::RED, Color::BLUE] {
                let mut engine =
                    Engine::new(ViewportMetrics::from_logical_size(64.0, 48.0, scale).unwrap())
                        .unwrap();
                let element = engine.create_element(ElementTag::Div).unwrap();
                engine.append_child(engine.root(), element).unwrap();
                engine
                    .set_property(element, StyleProperty::Display, Display::Block.into())
                    .unwrap();
                engine
                    .set_property(element, StyleProperty::Width, LengthValue::px(32.0).into())
                    .unwrap();
                engine
                    .set_property(element, StyleProperty::Height, LengthValue::px(24.0).into())
                    .unwrap();
                engine
                    .set_property(element, StyleProperty::BackgroundColor, color.into())
                    .unwrap();
                scenes.push(engine.scene().unwrap());
                // Rendering below uses owned scenes after both documents die.
            }
            assert_eq!(scenes[0].generation(), scenes[1].generation());
            let first = SoftwareCompositor::default().render(&scenes[0]).unwrap();
            let second = SoftwareCompositor::default().render(&scenes[1]).unwrap();
            assert_ne!(first.pixels, second.pixels);

            let mut compositor = SoftwareCompositor::default();
            assert_eq!(compositor.render(&scenes[0]).unwrap(), first);
            assert_eq!(compositor.render(&scenes[0].clone()).unwrap(), first);
            assert_eq!(compositor.stats().rasterized, 1);
            assert_eq!(compositor.stats().reused, 1);
            assert_eq!(
                compositor.render(&scenes[1]).unwrap(),
                second,
                "scale={scale}"
            );
            assert_eq!(compositor.stats().rasterized, 2);
            assert_eq!(compositor.stats().reused, 1);
            assert_eq!(compositor.render(&scenes[1].clone()).unwrap(), second);
            assert_eq!(compositor.stats().rasterized, 2);
            assert_eq!(compositor.stats().reused, 2);
            assert_eq!(compositor.render(&scenes[0]).unwrap(), first);
            assert_eq!(compositor.stats().rasterized, 3);
        }
    }

    #[test]
    fn typed_tree_renders_through_scene_compositor() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap()).unwrap();
        let div = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), div).unwrap();
        engine
            .set_property(div, StyleProperty::Display, Display::Block.into())
            .unwrap();
        engine
            .set_property(div, StyleProperty::Width, LengthValue::px(32.0).into())
            .unwrap();
        engine
            .set_property(div, StyleProperty::Height, LengthValue::px(32.0).into())
            .unwrap();
        engine
            .set_property(div, StyleProperty::BackgroundColor, Color::RED.into())
            .unwrap();
        let scene = engine.scene().unwrap();
        let frame = SoftwareCompositor::default().render(&scene).unwrap();
        assert_eq!((frame.width, frame.height), (64, 64));
        assert!(frame.pixels.iter().any(|v| *v != 255));
    }

    #[test]
    fn logical_layout_rasterizes_at_the_authoritative_physical_size() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(64.0, 48.0, 2.0).unwrap()).unwrap();
        let scene = engine.scene().unwrap();
        assert_eq!(scene.viewport().logical_size(), (64.0, 48.0));
        assert_eq!(scene.viewport().physical_size(), (128, 96));
        assert_eq!(
            scene.physical_damage(),
            &[div_compositor::PhysicalSceneRect {
                x: 0,
                y: 0,
                width: 128,
                height: 96,
            }]
        );

        let frame = SoftwareCompositor::default().render(&scene).unwrap();
        assert_eq!((frame.width, frame.height), (128, 96));
        assert_eq!(frame.viewport, scene.viewport());
        assert_eq!(frame.raster_configuration, scene.raster_configuration());
    }

    #[test]
    fn viewport_units_recompute_and_scale_invalidates_all_visual_stages() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(100.0, 80.0, 1.0).unwrap()).unwrap();
        let div = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), div).unwrap();
        engine
            .set_property(div, StyleProperty::Display, Display::Block.into())
            .unwrap();
        engine
            .set_property(
                div,
                StyleProperty::Width,
                LengthValue::ViewportWidth(50.0).into(),
            )
            .unwrap();
        engine
            .set_property(div, StyleProperty::Height, LengthValue::px(10.0).into())
            .unwrap();
        assert_eq!(engine.bounds(div).unwrap().unwrap().width, 50.0);

        engine
            .set_viewport(ViewportMetrics::from_logical_size(200.0, 80.0, 1.0).unwrap())
            .unwrap();
        assert_eq!(engine.bounds(div).unwrap().unwrap().width, 100.0);

        let before = engine.dirty_generations();
        engine
            .set_viewport(ViewportMetrics::from_logical_size(200.0, 80.0, 2.0).unwrap())
            .unwrap();
        let after = engine.dirty_generations();
        assert_eq!(after.intrinsic, before.intrinsic + 1);
        assert_eq!(after.layout, before.layout + 1);
        assert_eq!(after.paint, before.paint + 1);
        assert_eq!(after.compositing, before.compositing + 1);
        assert_eq!(engine.computed_style(div).unwrap().device_scale_factor, 2.0);
        assert_eq!(engine.bounds(div).unwrap().unwrap().width, 100.0);
        assert_eq!(
            engine.scene().unwrap().viewport().physical_size(),
            (400, 160)
        );
    }

    #[test]
    fn hit_testing_respects_transforms_pointer_eligibility_and_rounded_clips() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(100.0, 100.0, 1.0).unwrap()).unwrap();
        let root = engine.root();
        let transformed = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(root, transformed).unwrap();
        for (property, value) in [
            (StyleProperty::Display, Display::Block.into()),
            (StyleProperty::Width, LengthValue::px(20.0).into()),
            (StyleProperty::Height, LengthValue::px(20.0).into()),
        ] {
            engine.set_property(transformed, property, value).unwrap();
        }
        engine
            .set_property(
                transformed,
                StyleProperty::Transform,
                TransformList(vec![TransformOperation::Translate(
                    LengthValue::px(40.0),
                    LengthValue::px(0.0),
                )])
                .into(),
            )
            .unwrap();
        assert_eq!(engine.hit_test(45.0, 5.0).unwrap(), Some(transformed));

        engine
            .set_property(
                transformed,
                StyleProperty::PointerEvents,
                div_style::PointerEvents::None.into(),
            )
            .unwrap();
        assert_ne!(engine.hit_test(45.0, 5.0).unwrap(), Some(transformed));

        let clip = engine.create_element(ElementTag::Div).unwrap();
        let child = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(root, clip).unwrap();
        engine.append_child(clip, child).unwrap();
        for node in [clip, child] {
            engine
                .set_property(node, StyleProperty::Display, Display::Block.into())
                .unwrap();
            engine
                .set_property(node, StyleProperty::Width, LengthValue::px(40.0).into())
                .unwrap();
            engine
                .set_property(node, StyleProperty::Height, LengthValue::px(40.0).into())
                .unwrap();
        }
        engine
            .set_property(clip, StyleProperty::Overflow, Overflow::Hidden.into())
            .unwrap();
        engine
            .set_property(
                clip,
                StyleProperty::BorderRadius,
                CornerRadii(Edges::all(LengthValue::px(20.0))).into(),
            )
            .unwrap();
        let bounds = engine.bounds(clip).unwrap().unwrap();
        assert_eq!(
            engine.hit_test(bounds.x + 1.0, bounds.y + 1.0).unwrap(),
            Some(clip)
        );
    }

    #[test]
    fn resources_are_document_owned() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap()).unwrap();
        let image = engine.create_element(ElementTag::Image).unwrap();
        let resource = engine.register_image_resource(
            "memory:pixel",
            "image/png",
            "known-hash",
            Vec::<u8>::new(),
        );
        engine
            .set_image_resource(image, resource, Some((1.0, 1.0)))
            .unwrap();
        assert_eq!(
            engine.set_image_resource(image, ImageResourceId::new(99), None),
            Err(EngineError::UnknownResource)
        );
    }

    #[test]
    fn application_fonts_are_document_owned_invalidate_and_survive_in_scenes() {
        let viewport = ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap();
        let mut first = Engine::new(viewport).unwrap();
        let second = Engine::new(viewport).unwrap();
        let before = first.dirty_generations();
        let handle = first
            .register_font_face(
                Arc::from(include_bytes!("../../div-text/fonts/Ahem.ttf").as_slice()),
                FontFaceDescriptor::new("Engine-owned Ahem"),
            )
            .unwrap();
        assert_eq!(first.object_counts().font_faces, 1);
        assert_eq!(second.object_counts().font_faces, 0);
        assert!(first.dirty_generations().intrinsic > before.intrinsic);

        let scene = first.scene().unwrap();
        assert_eq!(scene.retained_font_face_count(), 1);
        first.unregister_font_face(handle).unwrap();
        assert_eq!(first.object_counts().font_faces, 0);
        assert_eq!(scene.retained_font_face_count(), 1);
        assert!(matches!(
            first.font_face_info(handle),
            Err(EngineError::Font(FontCollectionError::UnknownFace))
        ));
    }

    #[test]
    fn native_text_content_replaces_children_and_reuses_owned_storage() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap()).unwrap();
        let root = engine.root();
        let parent = engine.create_native_element(ElementTag::Div).unwrap();
        engine.append_child(root, parent).unwrap();
        let replaced = engine.create_text("old").unwrap();
        engine.append_child(parent, replaced).unwrap();
        let old_weak = replaced.downgrade();
        engine.set_text_content(parent, "new").unwrap();
        assert!(old_weak.upgrade(&engine).is_err());
        assert_eq!(engine.text_content(parent).unwrap(), "new");
        let text = engine.children(parent).unwrap()[0];
        engine.set_text_content(text, "data").unwrap();
        assert_eq!(engine.text_data(text).unwrap(), "data");
        assert_eq!(engine.parent(text).unwrap(), Some(parent));
        for iteration in 0..10_000 {
            engine
                .set_text_content(parent, iteration.to_string())
                .unwrap();
        }
        let counts = engine.object_counts();
        assert_eq!(counts.live_nodes, 3);
        assert_eq!(counts.handle_slots, 3);
        assert_eq!(counts.vacant_handle_slots, 0);
        assert_eq!(counts.arena_nodes, 3);
        assert_eq!(counts.reusable_arena_nodes, 0);
        engine.set_text_content(parent, "").unwrap();
        assert_eq!(engine.text_content(parent).unwrap(), "");
        assert_eq!(engine.children(parent).unwrap().len(), 1);
    }

    #[test]
    fn long_running_mutations_reuse_owned_storage() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap()).unwrap();
        let root = engine.root();
        for iteration in 0..10_000 {
            let node = engine.create_element(ElementTag::Div).unwrap();
            engine.append_child(root, node).unwrap();
            engine.set_text(node, iteration.to_string()).unwrap();
            engine.remove(node).unwrap();
        }
        let counts = engine.object_counts();
        assert_eq!(counts.live_nodes, 1);
        assert_eq!(counts.handle_slots, 2);
        assert_eq!(counts.vacant_handle_slots, 1);
        assert_eq!(counts.arena_nodes, 2);
        assert_eq!(counts.reusable_arena_nodes, 1);
        assert_eq!(counts.controls, 0);
        assert_eq!(counts.semantic_overrides, 0);
        assert_eq!(counts.animations, 0);
        assert_eq!(counts.scroll_animations, 0);
    }

    #[test]
    fn pseudo_styles_and_language_use_validated_public_paths() {
        use div_style::{FontWeight, LanguageTag, PseudoStyleTarget, TextDecorationLine};

        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(80.0, 60.0, 1.0).unwrap()).unwrap();
        let node = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), node).unwrap();
        let pseudo = Style::default()
            .font_weight(FontWeight::BOLD)
            .text_decoration_line(TextDecorationLine::UNDERLINE);
        engine
            .set_pseudo_style(node, PseudoStyleTarget::FirstLine, &pseudo)
            .unwrap();
        let id = engine.resolve(node).unwrap();
        let first_line = engine
            .document
            .node(id)
            .style
            .first_line_style
            .as_ref()
            .unwrap();
        assert_eq!(first_line.font_weight, FontWeight::BOLD);
        assert!(first_line.text_decoration_line.has_underline());

        let language = LanguageTag::parse("ar-EG").unwrap();
        engine
            .set_attribute(node, "lang", language.as_str())
            .unwrap();
        assert_eq!(
            engine.document.node(id).style.locale.as_deref(),
            Some("ar-EG")
        );
        assert!(LanguageTag::parse("not_a_tag").is_none());
    }

    #[test]
    fn owned_button_connectivity_rejects_cycles_and_invalid_origin_handles() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(80.0, 60.0, 1.0).unwrap()).unwrap();
        let origin = engine.create_native_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), origin).unwrap();
        let button = engine
            .create_scroll_button(origin, ScrollButtonDirection::Right)
            .unwrap();
        let child = engine.create_native_element(ElementTag::Div).unwrap();
        engine.append_child(button, child).unwrap();
        engine.update().unwrap();
        let valid_binding = engine.scroll_buttons.bindings[&button];
        let baseline = engine.stats();
        // The child-to-button parent edge makes this a two-node ownership cycle.
        for invalid_origin in [
            button,
            child,
            NodeHandle {
                generation: origin.generation.wrapping_add(1),
                ..origin
            },
            NodeHandle {
                document: engine.document_id().wrapping_add(1),
                ..origin
            },
        ] {
            engine
                .scroll_buttons
                .bindings
                .get_mut(&button)
                .unwrap()
                .origin = invalid_origin;
            assert!(!engine.is_connected(button).unwrap());
            assert!(!engine.is_connected(child).unwrap());
            assert!(engine.bounds(button).unwrap().is_none());
            assert!(engine.client_rects(child).unwrap().is_empty());
            assert_eq!(engine.stats(), baseline);
        }
        engine.scroll_buttons.bindings.insert(button, valid_binding);
        assert!(engine.is_connected(button).unwrap());

        // Reusing a removed slot must not validate the old origin generation.
        let removed = engine.create_native_element(ElementTag::Div).unwrap();
        engine.remove(removed).unwrap();
        let replacement = engine.create_native_element(ElementTag::Div).unwrap();
        assert_eq!(replacement.index(), removed.index());
        assert_ne!(replacement.generation(), removed.generation());
        engine.append_child(engine.root(), replacement).unwrap();
        engine
            .scroll_buttons
            .bindings
            .get_mut(&button)
            .unwrap()
            .origin = removed;
        let baseline = engine.stats();
        assert!(!engine.is_connected(button).unwrap());
        assert!(engine.bounds(child).unwrap().is_none());
        assert_eq!(engine.stats(), baseline);
        engine.scroll_buttons.bindings.insert(button, valid_binding);

        engine
            .scroll_buttons
            .bindings
            .get_mut(&button)
            .unwrap()
            .button = origin;
        assert!(!engine.is_connected(button).unwrap());
        engine.scroll_buttons.bindings.insert(button, valid_binding);
        engine.remove(origin).unwrap();
        assert!(engine.is_connected(button).is_err());
        assert!(engine.is_connected(child).is_err());
    }
}

#[cfg(test)]
mod placement_tests {
    use super::*;

    #[test]
    fn a_single_chain_still_checks_each_registration_and_rejects_cycles() {
        let mut app =
            Engine::new(ViewportMetrics::from_logical_size(80., 80., 1.).unwrap()).unwrap();
        let top = app.create_element(ElementTag::Div).unwrap();
        let mut bottom = top;
        for _ in 0..96 {
            let element = app.create_element(ElementTag::Div).unwrap();
            app.append_child(bottom, element).unwrap();
            bottom = element;
        }
        let next = app.create_element(ElementTag::Div).unwrap();
        assert!(app.scroll_buttons.bindings.is_empty());
        assert_eq!(app.validate_child_placement(bottom, next), Ok(()));
        assert_eq!(
            app.validate_child_placement(bottom, top),
            Err(EngineError::Cycle)
        );

        let node = app.resolve(top).unwrap();
        let index = app.node_slots.remove(&node).unwrap();
        assert_eq!(
            app.validate_child_placement(bottom, next),
            Err(EngineError::InvalidInput("ancestor node is not registered"))
        );
        app.node_slots.insert(node, next.index);
        assert_eq!(
            app.validate_child_placement(bottom, next),
            Err(EngineError::InvalidInput(
                "ancestor registration is inconsistent"
            ))
        );
        app.node_slots.insert(node, index);
        let child = app.resolve(bottom).unwrap();
        app.document.node_mut(node).parent = child;
        assert_eq!(
            app.validate_child_placement(bottom, next),
            Err(EngineError::Cycle)
        );
        app.document.node_mut(node).parent = NodeId::NONE;
        assert_eq!(app.validate_child_placement(bottom, next), Ok(()));
        app.remove(next).unwrap();
        assert_eq!(
            app.validate_child_placement(bottom, next),
            Err(EngineError::StaleHandle)
        );
    }
}
