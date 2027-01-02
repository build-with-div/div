//! Arena-based element tree with parent/child relationships.
//!
//! Uses a simple Vec<Node> arena indexed by `NodeId`. This is similar to
//! how Blink stores nodes — a flat arena with pointer-like indices for
//! parent, first_child, last_child, next_sibling, prev_sibling.

mod replaced_host_clip;

use std::borrow::Cow;
use std::sync::Arc;

use div_geometry::RasterConfiguration;
use div_style::counter_names::styles::CounterStyles;
use div_style::{
    apply_to_computed, Color, ComputedStyle, ContainerCondition, Containment, Display, FontFamily,
    GeneratedContentItem, GenericFontFamily, ImageResourceId, Overflow, PropertyTypeError,
    QuotePair, RendererInternalStyleValue, ScrollMarkerGroup, Style, StyleProperty, StyleValue,
};

use crate::attributes::Attributes;
use crate::generated_text::Counter;
use crate::identity::Identity;
use crate::image_registry::ImageRegistry;
use crate::layout_changes::NodeArena;
use crate::namespace::{AttributeNamespace, Namespace};
use crate::shared_styles::{same_style, set_surface, SharedStyles};

/// A fixed question that depends only on a node's current used style.
/// Keep arbitrary predicates in [`Document::has_style`] uncached.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub enum StyleQuery {
    NativeText,
    LcdText,
    SavesLayer,
    PromotedTransform,
    ScrollSnap,
}

impl StyleQuery {
    pub fn matches(self, style: &ComputedStyle) -> bool {
        fn style_uses_lcd(style: &ComputedStyle) -> bool {
            if style.native_control_text || style.embedded_document_text {
                return false;
            }
            let Some(primary) = style.font_family.families.first() else {
                return false;
            };
            match primary {
                FontFamily::Named(name) => ![
                    "Ahem",
                    "Droid Sans Fallback",
                    "Noto Sans Devanagari",
                    "Noto Color Emoji",
                    "DejaVu Sans",
                ]
                .iter()
                .any(|family| name.eq_ignore_ascii_case(family)),
                FontFamily::Generic(family) => !matches!(
                    family,
                    GenericFontFamily::None
                        | GenericFontFamily::SansSerif
                        | GenericFontFamily::Emoji
                        | GenericFontFamily::UiSansSerif
                ),
            }
        }

        match self {
            Self::NativeText => style.native_control_text,
            Self::LcdText => {
                style_uses_lcd(style)
                    || style
                        .first_line_style
                        .as_deref()
                        .is_some_and(style_uses_lcd)
            }
            Self::SavesLayer => {
                style.has_compositing_effect()
                    || style.filter_blur > 0.0
                    || style.filter_grayscale > 0.0
                    || style.has_mask()
            }
            Self::PromotedTransform => {
                style.will_change_transform
                    && style.transform != div_style::Transform2D::IDENTITY
                    && (style.transform.b != 0.0 || style.transform.c != 0.0)
            }
            Self::ScrollSnap => style.scroll_snap_axis != div_style::ScrollSnapAxis::None,
        }
    }
}

/// Encoded raster or static-SVG bytes owned by a document.
///
/// The registry deliberately stores only transport metadata and bytes. Image
/// decoding and backend caches belong to paint, while style/layout retain a
/// stable [`ImageResourceId`].
#[derive(Debug, Clone)]
pub struct EncodedImageResource {
    pub source: String,
    pub mime_type: String,
    pub sha256: String,
    pub bytes: Vec<u8>,
}

/// What [`Document::override_used_style`] replaced.
#[derive(Debug)]
pub struct OverriddenStyle {
    style: ComputedStyle,
    had_computed: bool,
}

/// Deterministic replaced-resource role. Bytes remain in the document image
/// registry; this metadata supplies intrinsic dimensions and element behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplacedResourceKind {
    Image(ImageResourceId),
    StaticSvg(ImageResourceId),
    TransparentCanvas,
    /// A poster image or hash-pinned decoded first frame for a media element.
    MediaPoster(ImageResourceId),
    PackagedDocument(ImageResourceId),
    /// A `<canvas>` element's slot in the document's frame table.
    Canvas(CanvasSlotId),
    /// A `video` element's own frame, [`Document::video_frame`] of the node.
    VideoFrame,
    /// An outer `svg` element, painted from its own subtree.
    InlineSvg,
    /// An `img` element without a source: an outline.
    MissingImage,
    /// The icon beside the alternative text of an image that did not load.
    BrokenImageIcon,
}

/// A canvas element's slot in the document's frame table (RFC 0008 §1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CanvasSlotId(u32);

impl CanvasSlotId {
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// The frame a canvas slot currently shows. It is opaque here so that this
/// crate has no Skia dependency: `div-paint` alone creates and reads one
/// (RFC 0008 §1).
pub type CanvasFrame = std::sync::Arc<dyn std::any::Any + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReplacedContent {
    pub resource: ReplacedResourceKind,
    pub intrinsic_width: Option<f32>,
    pub intrinsic_height: Option<f32>,
    pub intrinsic_ratio: Option<(f32, f32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormControlRole {
    Button,
    TextInput,
    ColorInput,
    DateInput,
    FileInput,
    Checkbox,
    Radio,
    TextArea,
    Select,
    Option,
    OptGroup,
    Range,
    Meter,
    Progress,
    Fieldset,
    Legend,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScrollButtonDirection {
    Up,
    Right,
    Down,
    Left,
    BlockStart,
    BlockEnd,
    InlineStart,
    InlineEnd,
}

/// Properties a static container-query result may replace after phase one.
/// The matched style is a complete typed value; this list limits copying to
/// declarations actually present in the query rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerQueryProperty {
    Display,
    Width,
    Height,
    MinWidth,
    MinHeight,
    MaxWidth,
    MaxHeight,
    Margin,
    Padding,
    Background,
    Color,
    Columns,
    GridTemplateColumns,
    GridTemplateRows,
}

#[derive(Debug, Clone)]
pub struct ContainerQueryRule {
    pub container_name: Option<String>,
    pub condition: ContainerCondition,
    pub matched_style: ComputedStyle,
    pub properties: Vec<ContainerQueryProperty>,
}

/// Opaque handle into the node arena.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NodeId(pub(crate) u32);

impl NodeId {
    pub const NONE: Self = Self(u32::MAX);

    #[inline]
    pub fn is_none(self) -> bool {
        self.0 == u32::MAX
    }

    #[inline]
    pub fn index(self) -> usize {
        self.0 as usize
    }

    /// A number for an anonymous box that starts at this node. No node has
    /// it, so it means something only to the layout that made the box.
    pub fn anonymous_box(self) -> Self {
        debug_assert!(self.0 < Self::ANONYMOUS, "a node of a document");
        Self(self.0 | Self::ANONYMOUS)
    }

    const ANONYMOUS: u32 = 1 << 31;
}

/// What kind of element this node represents.
/// We don't need a full tag enum — the layout algorithm only cares about
/// display type (from ComputedStyle) and whether this is text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ElementTag {
    /// A generic container element (like HTML `<div>`).
    #[default]
    Div,
    /// An inline container (like HTML `<span>`).
    Span,
    /// A text run (leaf node, no children).
    Text,
    /// A semantic forced line break (`<br>`).
    Break,
    /// A semantic soft line-break opportunity (`<wbr>`).
    WordBreak,
    /// An HTML ruby container. Ruby base and annotation content form one
    /// atomic inline-level formatting object.
    Ruby,
    /// HTML ruby annotation content (`<rt>`).
    RubyText,
    Table,
    TableCaption,
    TableColumnGroup,
    TableColumn,
    TableHead,
    TableBody,
    TableFoot,
    TableRow,
    TableCell,
    TableHeaderCell,
    Image,
    Canvas,
    Svg,
    IFrame,
    Object,
    Audio,
    Video,
    Input,
    Button,
    Meter,
    Progress,
    Fieldset,
    Legend,
    Details,
    Summary,
    TextArea,
    Select,
    Option,
    OptGroup,
    Form,
    Embed,
    /// The document element (`<html>`).
    Html,
    /// The document body (`<body>`).
    Body,
    /// An author style element whose text became renderable through CSS.
    Style,
    /// The root viewport element.
    Viewport,
}

impl ElementTag {
    /// The HTML local name an element of this kind has when it was created
    /// without one, for type selectors. Kinds that several HTML elements
    /// share (`Div` for `p`, `h1`, `section` ...) answer with the generic
    /// element's name; an element created with its own name keeps that name
    /// in [`NodeData::local_name`] instead. Text and the viewport have none.
    pub fn default_local_name(self) -> Option<&'static str> {
        Some(match self {
            ElementTag::Div => "div",
            ElementTag::Span => "span",
            ElementTag::Break => "br",
            ElementTag::WordBreak => "wbr",
            ElementTag::Ruby => "ruby",
            ElementTag::RubyText => "rt",
            ElementTag::Table => "table",
            ElementTag::TableCaption => "caption",
            ElementTag::TableColumnGroup => "colgroup",
            ElementTag::TableColumn => "col",
            ElementTag::TableHead => "thead",
            ElementTag::TableBody => "tbody",
            ElementTag::TableFoot => "tfoot",
            ElementTag::TableRow => "tr",
            ElementTag::TableCell => "td",
            ElementTag::TableHeaderCell => "th",
            ElementTag::Image => "img",
            ElementTag::Canvas => "canvas",
            ElementTag::Svg => "svg",
            ElementTag::IFrame => "iframe",
            ElementTag::Object => "object",
            ElementTag::Audio => "audio",
            ElementTag::Video => "video",
            ElementTag::Input => "input",
            ElementTag::Button => "button",
            ElementTag::Meter => "meter",
            ElementTag::Progress => "progress",
            ElementTag::Fieldset => "fieldset",
            ElementTag::Legend => "legend",
            ElementTag::Details => "details",
            ElementTag::Summary => "summary",
            ElementTag::TextArea => "textarea",
            ElementTag::Select => "select",
            ElementTag::Option => "option",
            ElementTag::OptGroup => "optgroup",
            ElementTag::Form => "form",
            ElementTag::Embed => "embed",
            ElementTag::Html => "html",
            ElementTag::Body => "body",
            ElementTag::Style => "style",
            ElementTag::Text | ElementTag::Viewport => return None,
        })
    }
}

/// An element's local name, as DOM `Element.localName` reports it: `h1`,
/// `blockquote`, `code`, or any other name an element was created with.
///
/// The name is the element's identity for type selectors; [`ElementTag`]
/// stays its layout and paint kind (RFC 0004, prerequisite 1). Callers
/// creating HTML elements pass the name in ASCII lowercase, as the HTML
/// parser produces it; the name is kept exactly as given. SVG and MathML
/// names keep their case.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LocalName(Arc<str>);

impl LocalName {
    pub fn new(name: &str) -> Self {
        Self(Arc::from(name))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for LocalName {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&*self.0, formatter)
    }
}

/// Caret state of a text control that its value and selection don't tell.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TextCaret {
    /// The caret is in the off phase of its blink.
    pub hidden: bool,
    /// Where a line wraps, the caret is at the end of the earlier line.
    pub upstream: bool,
}

/// Generated pseudo-element identity stored on an ordinary arena node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PseudoElementKind {
    Before,
    After,
    /// A top-layer backdrop, kept outside the ordinary child tree.
    Backdrop,
    Marker,
    ScrollMarker,
    ScrollMarkerGroup,
    ScrollButton(ScrollButtonDirection),
    Column,
    ColumnScrollMarker,
    DetailsContent,
    /// The icon, outline and text of an `img` element without a picture.
    ImageFallback,
}

/// Data stored for each node in the tree.
#[derive(Clone)]
pub struct NodeData {
    pub tag: ElementTag,
    /// The local name the element was created with, when it differs from
    /// its kind's default. Read it through [`NodeData::local_name`].
    pub created_name: Option<LocalName>,
    /// The element's namespace. `Html` for every node built without one,
    /// which includes nodes of the `Svg` kind.
    pub namespace: Namespace,
    /// The namespace prefix the element was created with.
    pub prefix: Option<LocalName>,
    /// Which of `div_style::SVG_INHERITED_PROPERTIES` an SVG element declares
    /// itself, a bit for each.
    #[doc(hidden)]
    pub svg_declared: u32,
    /// The used style: layout, paint and hit testing read it. Its lengths are
    /// multiplied by [`Document::zoom`].
    pub style: ComputedStyle,
    /// The computed style in CSS pixels, kept only where it differs from
    /// `style`. Read it through [`NodeData::computed_style`].
    pub(crate) computed: Option<ComputedStyle>,

    /// The `zoom` of this element and of those around it, multiplied.
    pub(crate) element_zoom: f64,

    /// Identity and originating element for generated boxes. Pseudo boxes
    /// otherwise participate in layout and paint exactly like authored nodes.
    pub pseudo_kind: Option<PseudoElementKind>,
    pub pseudo_origin: NodeId,

    /// The element's attributes in the DOM Standard's attribute-list order:
    /// selectors, `attr()` and the element APIs read them. The engine
    /// lowercases names on elements in the HTML namespace.
    pub attributes: Attributes,

    /// Current scroll position in the units of the used style. Layout uses it
    /// for sticky constraints and paint translates scrollable descendants by it.
    pub scroll_left: f32,
    pub scroll_top: f32,

    /// HTML table span metadata. Values are normalized to at least one by the
    /// porter; row span zero remains representable for HTML's "to row-group
    /// end" behavior.
    pub table_col_span: u32,
    pub table_row_span: u32,

    /// Optional deterministic intrinsic/replaced element state. Its natural
    /// size is in the units of `style`.
    pub replaced: Option<ReplacedContent>,
    /// `replaced` with its natural size in CSS pixels, kept only where it
    /// differs.
    pub(crate) natural: Option<Box<ReplacedContent>>,
    /// Original encoded HTML for a statically lowered embedded document.
    /// Its generated child viewport supplies layout and paint without a live
    /// browsing context or script runtime.
    pub embedded_document: Option<ImageResourceId>,
    /// Propagated canvas color of a statically lowered nested document. This
    /// paints inside the iframe content viewport, independently of the host
    /// element's own CSS background layers.
    pub embedded_canvas_color: Option<Color>,
    pub form_control: Option<FormControlRole>,

    /// The editor value of an engine-owned textarea, independent of its attributes.
    pub textarea_value: Option<String>,
    /// Whether the platform-native form-control appearance remains enabled
    /// after the authored `appearance` cascade.
    pub form_control_native_appearance: bool,
    pub browser_control: Option<Box<crate::BrowserControl>>,
    /// Whether the HTML control is disabled. Native appearance and text
    /// colors consume this state without a script/event runtime.
    pub form_control_disabled: bool,
    /// Live input state; None initializes direct static documents from their
    /// authored attributes. Native property writes do not change attributes.
    pub form_control_checked: Option<bool>,
    pub form_control_indeterminate: Option<bool>,

    /// Whether this node is an SVG `foreignObject` graphics element. Its CSS
    /// box participates in block layout, while SVG viewport clipping remains
    /// observable during decoration paint.
    pub is_svg_foreign_object: bool,

    /// Whether this `img` element is the box of its generated fallback
    /// content, and not a replaced element.
    pub image_fallback: bool,

    /// Base marker color retained when a generated column marker's single
    /// pseudo node is expanded into multiple virtual marker boxes. The first
    /// box may use `:target-current`; later boxes paint this inactive color.
    pub scroll_marker_inactive_background: Option<div_style::Color>,

    /// Static size-container queries evaluated after the first layout phase.
    pub container_query_rules: Vec<ContainerQueryRule>,

    // Tree pointers (arena indices)
    pub parent: NodeId,
    pub first_child: NodeId,
    pub last_child: NodeId,
    pub next_sibling: NodeId,
    pub prev_sibling: NodeId,

    /// For text nodes: the text content.
    pub text: Option<String>,

    /// The text of the `content` of a list item's `::marker`.
    pub marker: Option<String>,

    /// How a focused text control's caret is shown.
    pub text_caret: TextCaret,

    /// User-defined debug label (optional, for test output).
    pub label: Option<String>,
}

impl NodeData {
    /// Whether this is an `img` element that is laid out as an image, and not
    /// as the box of its fallback content.
    pub fn is_image_box(&self) -> bool {
        self.tag == ElementTag::Image && !self.image_fallback
    }

    /// The computed style, in CSS pixels: what the cascade, animations and
    /// public style reads use.
    pub fn computed_style(&self) -> &ComputedStyle {
        self.computed.as_ref().unwrap_or(&self.style)
    }

    fn new(tag: ElementTag) -> Self {
        let mut style = ComputedStyle::initial();
        replaced_host_clip::apply_initial_clip(tag, &mut style);
        Self {
            tag,
            created_name: None,
            namespace: Namespace::Html,
            prefix: None,
            svg_declared: 0,
            style,
            computed: None,
            element_zoom: 1.0,
            pseudo_kind: None,
            pseudo_origin: NodeId::NONE,
            attributes: Attributes::new(),
            scroll_left: 0.0,
            scroll_top: 0.0,
            table_col_span: 1,
            table_row_span: 1,
            replaced: None,
            natural: None,
            embedded_document: None,
            embedded_canvas_color: None,
            form_control: None,
            textarea_value: None,
            form_control_native_appearance: true,
            browser_control: None,
            form_control_disabled: false,
            form_control_checked: None,
            form_control_indeterminate: None,
            is_svg_foreign_object: false,
            image_fallback: false,
            scroll_marker_inactive_background: None,
            container_query_rules: Vec::new(),
            parent: NodeId::NONE,
            first_child: NodeId::NONE,
            last_child: NodeId::NONE,
            next_sibling: NodeId::NONE,
            prev_sibling: NodeId::NONE,
            text: None,
            marker: None,
            text_caret: TextCaret::default(),
            label: None,
        }
    }

    /// The element's local name for type selectors: the name it was created
    /// with, else its kind's default ([`ElementTag::default_local_name`]).
    pub fn local_name(&self) -> Option<&str> {
        match &self.created_name {
            Some(name) => Some(name.as_str()),
            None => self.tag.default_local_name(),
        }
    }

    /// The qualified name `setAttribute`, `getAttribute` and
    /// `removeAttribute` look for on this element: `name` in ASCII lowercase
    /// on an element in the HTML namespace, and `name` itself on any other.
    pub fn attribute_name<'a>(&self, name: &'a str) -> Cow<'a, str> {
        if self.namespace == Namespace::Html && name.bytes().any(|byte| byte.is_ascii_uppercase()) {
            Cow::Owned(name.to_ascii_lowercase())
        } else {
            Cow::Borrowed(name)
        }
    }

    /// The value of the attribute named `name` that has no namespace. The
    /// `id`, `class` and `lang` that act on an element are such attributes.
    pub fn plain_attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .get_ns(AttributeNamespace::None, name)
            .map(String::as_str)
    }
}

/// The document tree — an arena of nodes.
///
/// It holds what the DOM Standard calls a document and its node tree, without
/// any parsing, events, or script execution. It's just a tree.
///
/// Layout keeps results between layouts. The arena records every change of
/// a node; whatever sets another field that layout reads has to report it
/// with `NodeArena::changed` or `NodeArena::everything_changed`.
#[derive(Clone)]
pub struct Document {
    identity: Identity,
    pub(crate) nodes: NodeArena,
    free_nodes: Vec<u32>,
    /// Whether each arena entry is in `free_nodes`, by index.
    released: Vec<bool>,
    root: NodeId,
    /// First HTML child of the viewport, including a known absence. Native
    /// documents can have thousands of direct children and no HTML element.
    document_element: std::cell::OnceCell<Option<NodeId>>,
    pub(crate) image_resources: ImageRegistry,
    counter_styles: CounterStyles,
    /// Each canvas slot's current frame, indexed by [`CanvasSlotId`].
    canvas_frames: Vec<Option<CanvasFrame>>,
    /// The frame each `video` element shows.
    pub(crate) video_frames: std::collections::HashMap<NodeId, CanvasFrame>,
    /// Whether the root element's `color-scheme` is dark, which makes the
    /// canvas under its background dark (CSS Color Adjustment 1, 2.3).
    pub dark_canvas: bool,
    /// Whether the user prefers dark colours, for `color-scheme: light dark`.
    pub prefers_dark: bool,
    /// The user's own colours, while a contrast theme is in use.
    pub forced_colors: Option<div_style::ForcedColors>,
    /// The colour under everything where it is not the one of the root
    /// element's colour scheme: a sheet of paper has the user's own.
    pub paper_color: Option<Color>,
    /// The part of a scroll bar that is drawn as used.
    pub scroll_bar_highlight: Option<crate::ScrollBarHighlight>,
    /// How scroll bars look, and whether they take room.
    scroll_bar_look: crate::ScrollBarLook,
    /// The overlay scroll bars that show.
    pub overlay_bars: crate::OverlayBars,
    legacy_canvas_body: Option<NodeId>,
    font_collection: std::sync::Arc<div_text::FontCollection>,
    raster_configuration: RasterConfiguration,
    device_scale_factor: f64,
    zoom: f64,
    platform_colors: div_style::PlatformColors,
    mouse_available: bool,
    pub(crate) top_layer: Vec<crate::top_layer::TopLayerBox>,
    pub(crate) page_caret: Option<crate::PageCaret>,
    pub(crate) selected_text: crate::selected_text::SelectedPieces,
    pub(crate) composed_text: crate::ComposedPieces,
    pub(crate) field_selection: Option<(NodeId, crate::SelectionColors)>,
    /// The styles of nodes, one of each.
    styles: SharedStyles,
}

/// Chromium's default form-control accent when the platform supplies none.
pub fn default_form_control_accent() -> Color {
    Color::from_rgba8(0, 117, 255, 255)
}

impl Document {
    /// Create a new document with a root viewport element.
    pub fn new() -> Self {
        Self::new_with_font_collection(div_text::FontCollection::system())
    }

    /// Create a document with an explicit application/system font registry.
    pub fn new_with_font_collection(
        font_collection: std::sync::Arc<div_text::FontCollection>,
    ) -> Self {
        Self::new_with_raster_configuration(font_collection, RasterConfiguration::default(), 1.0)
    }

    /// Create a document with explicit immutable raster context.
    pub fn new_with_raster_configuration(
        font_collection: std::sync::Arc<div_text::FontCollection>,
        raster_configuration: RasterConfiguration,
        device_scale_factor: f64,
    ) -> Self {
        let mut doc = Self {
            identity: Identity::new(),
            nodes: NodeArena::new(),
            free_nodes: Vec::new(),
            released: Vec::new(),
            root: NodeId::NONE,
            document_element: std::cell::OnceCell::new(),
            image_resources: ImageRegistry::default(),
            counter_styles: CounterStyles::default(),
            canvas_frames: Vec::new(),
            video_frames: std::collections::HashMap::new(),
            dark_canvas: false,
            prefers_dark: false,
            forced_colors: None,
            paper_color: None,
            scroll_bar_highlight: None,
            scroll_bar_look: Default::default(),
            overlay_bars: Default::default(),
            legacy_canvas_body: None,
            font_collection,
            raster_configuration,
            device_scale_factor,
            zoom: 1.0,
            platform_colors: Default::default(),
            mouse_available: true,
            top_layer: Vec::new(),
            page_caret: None,
            selected_text: Default::default(),
            composed_text: Default::default(),
            field_selection: None,
            styles: Default::default(),
        };
        let root_id = doc.create_node(ElementTag::Viewport);
        doc.root = root_id;
        // The viewport is a block-level element.
        doc.nodes[root_id.index()].style = ComputedStyle::for_viewport();
        doc.nodes[root_id.index()]
            .style
            .set_raster_context(raster_configuration, device_scale_factor);
        doc
    }

    /// An empty document for boxes laid out apart from the tree, with this
    /// document's fonts, raster context and zoom.
    #[doc(hidden)]
    pub fn detached(&self) -> Self {
        let mut detached = Self::new_with_raster_configuration(
            self.font_collection.clone(),
            self.raster_configuration,
            self.device_scale_factor,
        );
        if self.zoom != 1.0 {
            detached.set_zoom(self.raster_configuration, self.zoom);
        }
        detached
    }

    /// Own reflected disabled state, without inheritance from a group.
    pub fn own_form_control_disabled(&self, id: NodeId) -> bool {
        let node = self.node(id);
        node.form_control_disabled
            || (matches!(
                node.tag,
                ElementTag::Button
                    | ElementTag::Input
                    | ElementTag::TextArea
                    | ElementTag::Select
                    | ElementTag::Fieldset
                    | ElementTag::OptGroup
                    | ElementTag::Option
            ) && node.attributes.contains_key("disabled"))
    }

    /// Resolve disabled state from the retained control input and authored tree.
    /// First-legend exceptions use DOM child order, regardless of display style.
    /// Reflected attributes and the control's own disabled flag remain unchanged.
    pub fn effective_form_control_disabled(&self, id: NodeId) -> bool {
        let node = self.node(id);
        if self.own_form_control_disabled(id) {
            return true;
        }
        if !matches!(
            node.tag,
            ElementTag::Button
                | ElementTag::Input
                | ElementTag::TextArea
                | ElementTag::Select
                | ElementTag::Fieldset
                | ElementTag::OptGroup
                | ElementTag::Option
        ) {
            return false;
        }
        if node.tag == ElementTag::Option {
            return !node.parent.is_none()
                && self.node(node.parent).tag == ElementTag::OptGroup
                && self.own_form_control_disabled(node.parent);
        }
        if node.tag == ElementTag::OptGroup {
            return false;
        }
        let mut branch = id;
        let mut parent = node.parent;
        while !parent.is_none() {
            let ancestor = self.node(parent);
            if ancestor.tag == ElementTag::Fieldset && self.own_form_control_disabled(parent) {
                let branch_node = self.node(branch);
                if branch_node.tag != ElementTag::Legend || branch_node.pseudo_kind.is_some() {
                    return true;
                }
                let first_legend = self.children(parent).find(|child| {
                    let data = self.node(*child);
                    data.tag == ElementTag::Legend && data.pseudo_kind.is_none()
                });
                if first_legend != Some(branch) {
                    return true;
                }
            }
            branch = parent;
            parent = ancestor.parent;
        }
        false
    }

    pub fn raster_configuration(&self) -> RasterConfiguration {
        self.raster_configuration
    }

    pub fn device_scale_factor(&self) -> f64 {
        self.device_scale_factor
    }

    /// The root zoom (RFC 0011): device pixels per CSS pixel in the used
    /// styles, the scroll offsets and everything laid out from them. Sizes
    /// that no style holds, such as an image's natural size or the thickness
    /// of a scrollbar, are multiplied by it where they are read.
    pub fn zoom(&self) -> f64 {
        self.zoom
    }

    /// [`Self::zoom`] applied to a CSS pixel size that no style holds.
    pub fn zoomed(&self, css_pixels: f32) -> f32 {
        (f64::from(css_pixels) * self.zoom) as f32
    }

    /// Lay this document out in the device pixels of a display with `zoom`
    /// device pixels per CSS pixel. Every node's used style is derived again.
    /// Scroll offsets stay as they are; the caller owns them.
    #[doc(hidden)]
    pub fn set_zoom(&mut self, raster_configuration: RasterConfiguration, zoom: f64) {
        debug_assert!(zoom.is_finite() && zoom > 0.0);
        self.nodes.everything_changed();
        let css_pixels = self.zoom == 1.0;
        let surface = raster_configuration.at_display_scale(zoom);
        if self.zoom != zoom || self.raster_configuration != surface {
            // All nodes are about to be resolved again. Old surfaces can
            // otherwise fill every slot for the same CSS fingerprint.
            self.styles = SharedStyles::default();
        }
        self.raster_configuration = surface;
        self.device_scale_factor = 1.0;
        self.zoom = zoom;
        for index in 0..self.nodes.len() {
            let node = &mut self.nodes[index];
            let natural = if css_pixels {
                node.replaced
            } else {
                node.natural.as_deref().copied()
            };
            let style = match node.computed.take() {
                Some(style) => style,
                None => std::mem::replace(&mut node.style, ComputedStyle::initial()),
            };
            let node = NodeId(index as u32);
            self.install_computed_style(node, style);
            if natural.is_some() {
                self.set_replaced_content(node, natural);
            }
        }
    }

    /// Set replaced content measured from the node's used style, whose
    /// natural size is in the used style's units already.
    #[doc(hidden)]
    pub fn set_used_replaced_content(&mut self, node: NodeId, content: Option<ReplacedContent>) {
        self.replace_content(node, content, None);
    }

    /// Set a node's replaced content, whose natural size is in CSS pixels.
    pub fn set_replaced_content(&mut self, node: NodeId, content: Option<ReplacedContent>) {
        let zoomed = |size: Option<f32>| size.map(|size| self.zoomed(size));
        let used = content.map(|content| {
            let used = ReplacedContent {
                intrinsic_width: zoomed(content.intrinsic_width),
                intrinsic_height: zoomed(content.intrinsic_height),
                ..content
            };
            if crate::image_density::has_density(&content) {
                crate::image_density::in_layout_units(used)
            } else {
                used
            }
        });
        let natural = content.filter(|_| self.zoom != 1.0);
        self.replace_content(node, used, natural);
    }

    fn replace_content(
        &mut self,
        node: NodeId,
        used: Option<ReplacedContent>,
        natural: Option<ReplacedContent>,
    ) {
        // The new image counts first: it can be the one shown now.
        self.image_resources.shown(used);
        let node = &mut self.nodes[node.index()];
        let previous = std::mem::replace(&mut node.replaced, used);
        // Only a replaced element at a non-unit zoom needs a second,
        // unscaled size. Keep the allocation across zoom changes.
        if let Some(value) = natural {
            **node.natural.get_or_insert_with(|| Box::new(value)) = value;
        } else {
            node.natural = None;
        }
        self.image_resources.hidden(previous);
    }

    /// Replace everything a new node holds with a copy of another node's data.
    #[doc(hidden)]
    pub fn install_copied_node(&mut self, node: NodeId, data: NodeData) {
        self.before_node_write(node);
        self.image_resources.shown(data.replaced);
        let images = self.images_of_node(node);
        let previous = std::mem::replace(&mut self.nodes[node.index()], data);
        self.image_resources.hidden(previous.replaced);
        self.note_style_images(&images, &self.images_of_node(node));
    }

    /// Accent of checked native form controls and range progress.
    ///
    /// Chromium's native theme uses the operating system's accent (its
    /// `user_color`) when the platform provides one, as Windows does, and
    /// its default blue otherwise.
    pub fn form_control_accent(&self) -> Color {
        self.platform_accent_color(false)
            .unwrap_or_else(default_form_control_accent)
    }

    /// The platform accent the native theme follows, if any, in a dark
    /// `color-scheme` or a light one.
    pub fn platform_accent_color(&self, dark: bool) -> Option<Color> {
        self.platform_colors.accent_color(dark)
    }

    /// How scroll bars look, and whether they take room.
    pub fn scroll_bar_look(&self) -> crate::ScrollBarLook {
        self.scroll_bar_look
    }

    /// Set how scroll bars look. Callers own layout invalidation.
    pub fn set_scroll_bar_look(&mut self, look: crate::ScrollBarLook) {
        if self.scroll_bar_look != look {
            self.scroll_bar_look = look;
            self.overlay_bars.clear();
            self.nodes.everything_changed();
        }
    }

    /// The colours that the system has for controls and selected text.
    pub fn platform_colors(&self) -> div_style::PlatformColors {
        self.platform_colors
    }

    /// Replace the system's colours. Callers own invalidation.
    #[doc(hidden)]
    pub fn set_platform_colors(&mut self, colors: div_style::PlatformColors) {
        self.platform_colors = colors;
    }

    /// Whether the platform reports a mouse, rather than no pointing device.
    pub fn mouse_available(&self) -> bool {
        self.mouse_available
    }

    /// Set whether the platform reports a mouse. Callers own paint invalidation.
    #[doc(hidden)]
    pub fn set_mouse_available(&mut self, available: bool) {
        self.mouse_available = available;
    }

    /// Update the engine-owned raster context after a viewport scale change.
    #[doc(hidden)]
    pub fn set_raster_context(
        &mut self,
        raster_configuration: RasterConfiguration,
        device_scale_factor: f64,
    ) {
        self.raster_configuration = raster_configuration;
        self.device_scale_factor = device_scale_factor;
        self.nodes.everything_changed();
        for index in 0..self.nodes.len() {
            let mut style = self.nodes[index].style.clone();
            set_surface(&mut style, raster_configuration, device_scale_factor);
            self.nodes[index].style = self.share_style(style);
        }
    }

    /// Apply one schema-validated author declaration at the DOM/style
    /// boundary. No mutable computed-style reference is returned.
    pub fn apply_style_property(
        &mut self,
        node: NodeId,
        property: StyleProperty,
        value: &StyleValue,
        viewport: (f32, f32),
    ) -> Result<div_style::InvalidationClass, PropertyTypeError> {
        self.edit_computed_style(node, |style| {
            apply_to_computed(style, property, value, viewport)
        })
    }

    /// Apply an ordered typed declaration list through the same boundary.
    pub fn apply_style(
        &mut self,
        node: NodeId,
        declarations: &Style,
        viewport: (f32, f32),
    ) -> Result<(), PropertyTypeError> {
        for declaration in declarations.declarations() {
            self.apply_style_property(node, declaration.property, &declaration.value, viewport)?;
        }
        Ok(())
    }

    /// Install a style snapshot produced for an anonymous layout box. Author
    /// declarations must use `apply_style` or `apply_style_property`.
    #[doc(hidden)]
    pub fn install_resolved_style(&mut self, node: NodeId, mut style: ComputedStyle) {
        set_surface(
            &mut style,
            self.raster_configuration,
            self.device_scale_factor,
        );
        let current = &self.nodes[node.index()];
        if current.computed.is_none() && same_style(&current.style, &style) {
            return;
        }
        let style = self.share_style(style);
        let (id, images) = (node, self.images_of_node(node));
        let node = &mut self.nodes[node.index()];
        node.style = style;
        node.computed = None;
        self.note_style_images(&images, &self.images_of_node(id));
    }

    /// Publish a computed style, in CSS pixels, as the node's style. The used
    /// style is derived from it under the document's zoom.
    #[doc(hidden)]
    pub fn install_computed_style(&mut self, node: NodeId, mut style: ComputedStyle) {
        let zoom = self.take_zoom(node, &style);
        if zoom == 1.0 {
            self.install_resolved_style(node, style);
            return;
        }
        // The used style is in device pixels, at scale 1; this one still says
        // which scale it is read at.
        let surface = self.raster_configuration.at_display_scale(1.0);
        // Even a fresh node starts with a CSS style. Reuse the one
        // for this surface before writing the scale into every field set.
        let initial = style.device_scale_factor != self.zoom
            && crate::shared_styles::one_allocation(&style, &ComputedStyle::initial());
        if initial {
            if let Some(saved) = self.styles.initial_on_surface(surface, self.zoom) {
                style = saved;
            }
        }
        set_surface(&mut style, surface, self.zoom);
        let reused = self.styles.scaled(&style, zoom);
        let hit = reused.is_some();
        let used = reused.unwrap_or_else(|| style.zoomed(zoom));
        let current = &self.nodes[node.index()];
        let computed = current.computed.as_ref();
        if computed.is_some_and(|computed| same_style(computed, &style))
            && same_style(&current.style, &used)
        {
            return;
        }
        let (style, used) = if hit {
            (style, used)
        } else {
            let used = self.share_style(used);
            let shared = self.share_style(style.clone());
            self.styles.remember(&style, zoom, &used, initial);
            (shared, used)
        };
        let (id, images) = (node, self.images_of_node(node));
        let node = &mut self.nodes[node.index()];
        node.style = used;
        node.computed = Some(style);
        self.note_style_images(&images, &self.images_of_node(id));
    }

    /// `style`, or an equal one that a node has, so that both are one
    /// allocation.
    pub fn share_style(&mut self, style: ComputedStyle) -> ComputedStyle {
        if self.styles.is_full() {
            self.keep_live_styles();
        }
        self.styles.share(style)
    }

    fn keep_live_styles(&mut self) {
        let used = self
            .nodes
            .iter()
            .flat_map(|node| [Some(&node.style), node.computed.as_ref()]);
        self.styles.keep_only(used.flatten());
    }

    /// A style of this document that equals `style`, if there is one.
    pub fn known_style(&self, style: &ComputedStyle) -> Option<ComputedStyle> {
        self.styles.find(style)
    }

    /// Ask one of the renderer's fixed style questions. Includes detached
    /// nodes, just like [`Self::has_style`].
    #[doc(hidden)]
    pub fn uses_style(&self, query: StyleQuery) -> bool {
        self.nodes.uses_style(query)
    }

    /// Whether a node has such a style, in the tree or not, with a box or
    /// without one.
    pub fn has_style(&self, is: impl Fn(&ComputedStyle) -> bool) -> bool {
        self.nodes.iter().any(|node| is(&node.style))
    }

    #[cfg(test)]
    pub(crate) fn shared_styles(&self) -> &SharedStyles {
        &self.styles
    }

    /// The CSS `zoom` of `node` and of the elements around it, multiplied.
    pub fn element_zoom(&self, node: NodeId) -> f64 {
        self.nodes[node.index()].element_zoom
    }

    /// Record what `style`'s `zoom` makes of the zoom around `node`, and
    /// return it with the document's: used pixels per CSS pixel of the style.
    /// The parent's style is installed before those of its children.
    fn take_zoom(&mut self, node: NodeId, style: &ComputedStyle) -> f64 {
        let parent = self.nodes[node.index()].parent;
        let around = if parent.is_none() {
            1.0
        } else {
            self.nodes[parent.index()].element_zoom
        };
        let zoom = around * f64::from(style.zoom);
        if self.nodes[node.index()].element_zoom != zoom {
            self.nodes[node.index()].element_zoom = zoom;
        }
        self.zoom * zoom
    }

    fn edit_computed_style<R>(
        &mut self,
        node: NodeId,
        edit: impl FnOnce(&mut ComputedStyle) -> R,
    ) -> R {
        let node = &mut self.nodes[node.index()];
        match &mut node.computed {
            None => edit(&mut node.style),
            Some(style) => {
                let result = edit(style);
                node.style = style.zoomed(self.zoom * node.element_zoom);
                result
            }
        }
    }

    /// Update an engine-derived value of the computed style and derive the
    /// used style again.
    #[doc(hidden)]
    pub fn update_computed_style(
        &mut self,
        node: NodeId,
        update: impl FnOnce(&mut div_style::ComputedStyleFields),
    ) {
        self.edit_computed_style(node, |style| style.update_derived(update));
    }

    /// Update an engine-derived snapshot in place without returning a mutable
    /// computed-style reference. This is for anonymous boxes and low-level
    /// layout construction; authored declarations must use the schema APIs.
    #[doc(hidden)]
    pub fn update_resolved_style(
        &mut self,
        node: NodeId,
        update: impl FnOnce(&mut div_style::ComputedStyleFields),
    ) {
        self.nodes[node.index()].style.update_derived(update);
    }

    /// Give a node another used style, for a layout and a paint that treat it
    /// differently. Its computed style stays what it was. Undo it with
    /// [`Self::restore_used_style`].
    pub fn override_used_style(
        &mut self,
        node: NodeId,
        update: impl FnOnce(&mut div_style::ComputedStyleFields),
    ) -> OverriddenStyle {
        let data = &mut self.nodes[node.index()];
        let style = data.style.clone();
        let had_computed = data.computed.is_some();
        if !had_computed {
            data.computed = Some(style.clone());
        }
        data.style.update_derived(update);
        OverriddenStyle {
            style,
            had_computed,
        }
    }

    pub fn restore_used_style(&mut self, node: NodeId, overridden: OverriddenStyle) {
        let data = &mut self.nodes[node.index()];
        data.style = overridden.style;
        if !overridden.had_computed {
            data.computed = None;
        }
    }

    /// Apply a generated engine-owned style value at the DOM/style boundary.
    /// These values are never author declarations and therefore have no
    /// public property ID, but their mutation is still kept inside the DOM.
    #[doc(hidden)]
    pub fn apply_internal_style(&mut self, node: NodeId, value: RendererInternalStyleValue) {
        self.edit_computed_style(node, |style| value.apply_to(style));
    }

    /// A number no other document in this process has, a clone included.
    /// Unlike its address, it is never used again after the document is gone.
    pub fn identity(&self) -> u64 {
        self.identity.get()
    }

    pub fn font_collection(&self) -> &std::sync::Arc<div_text::FontCollection> {
        &self.font_collection
    }

    pub fn resolve_font(&self, description: div_text::FontDescription) -> div_text::Font {
        div_text::Font::new_in_collection(description, std::sync::Arc::clone(&self.font_collection))
    }

    /// Replace the collection before layout; existing fragments remain tied
    /// to the typefaces with which they were shaped.
    pub fn set_font_collection(
        &mut self,
        font_collection: std::sync::Arc<div_text::FontCollection>,
    ) {
        self.nodes.everything_changed();
        self.font_collection = font_collection;
    }

    /// The root viewport node.
    #[inline]
    pub fn root(&self) -> NodeId {
        self.root
    }

    /// Create a new detached node (not yet in the tree).
    pub fn create_node(&mut self, tag: ElementTag) -> NodeId {
        let node = if let Some(index) = self.free_nodes.pop() {
            self.nodes[index as usize] = NodeData::new(tag);
            self.released[index as usize] = false;
            NodeId(index)
        } else {
            let id = NodeId(self.nodes.len() as u32);
            self.nodes.push(NodeData::new(tag));
            self.released.push(false);
            id
        };
        let style = self.nodes[node.index()].style.clone();
        self.install_computed_style(node, style);
        node
    }

    /// Append `child` as the last child of `parent`.
    ///
    /// # Panics
    /// Panics if `child` already has a parent, if `child == parent`,
    /// or if `parent` is a descendant of `child` (would create a cycle).
    pub fn append_child(&mut self, parent: NodeId, child: NodeId) {
        assert!(
            self.nodes[child.index()].parent.is_none(),
            "append_child: node already has a parent — detach it first"
        );
        assert!(
            child != parent,
            "append_child: cannot append a node to itself"
        );
        // Walk ancestors of parent to ensure child is not among them.
        // This prevents ancestor→descendant cycles.
        {
            let mut ancestor = parent;
            while !ancestor.is_none() {
                assert!(
                    ancestor != child,
                    "append_child: parent is a descendant of child — would create cycle"
                );
                ancestor = self.nodes[ancestor.index()].parent;
            }
        }

        let last = self.nodes[parent.index()].last_child;
        // The box of `::after` stays after the content.
        if !last.is_none()
            && self.nodes[last.index()].pseudo_kind == Some(PseudoElementKind::After)
            && self.nodes[last.index()].pseudo_origin == parent
            && self.nodes[child.index()].pseudo_kind.is_none()
        {
            return self.insert_before(last, child);
        }
        self.root_child_changed(parent, child);
        self.nodes[child.index()].parent = parent;
        self.nodes[child.index()].next_sibling = NodeId::NONE;

        if last.is_none() {
            // First child
            self.nodes[parent.index()].first_child = child;
            self.nodes[child.index()].prev_sibling = NodeId::NONE;
        } else {
            // Append after last
            self.nodes[last.index()].next_sibling = child;
            self.nodes[child.index()].prev_sibling = last;
        }
        self.nodes[parent.index()].last_child = child;
    }

    /// Detach a node from its parent while retaining its arena allocation.
    ///
    /// The node keeps its `NodeId` and can be attached again. An owner that
    /// drops it for good calls [`Self::release_detached_node`].
    pub fn detach(&mut self, child: NodeId) -> bool {
        if child == self.root || child.index() >= self.nodes.len() {
            return false;
        }
        let parent = self.nodes[child.index()].parent;
        if parent.is_none() {
            return false;
        }
        self.root_child_changed(parent, child);
        let previous = self.nodes[child.index()].prev_sibling;
        let next = self.nodes[child.index()].next_sibling;
        if previous.is_none() {
            self.nodes[parent.index()].first_child = next;
        } else {
            self.nodes[previous.index()].next_sibling = next;
        }
        if next.is_none() {
            self.nodes[parent.index()].last_child = previous;
        } else {
            self.nodes[next.index()].prev_sibling = previous;
        }
        self.nodes[child.index()].parent = NodeId::NONE;
        self.nodes[child.index()].prev_sibling = NodeId::NONE;
        self.nodes[child.index()].next_sibling = NodeId::NONE;
        true
    }

    /// Return a detached leaf node's arena entry to the reusable pool.
    ///
    /// This is intentionally explicit: legacy layout builders may retain
    /// stable `NodeId` values and never call it. Generation-checked owners
    /// such as `div-engine` can release an already-invalidated subtree in
    /// postorder and safely reuse its storage. Returns whether the entry was
    /// released: the root, an attached node, a node with children and an
    /// entry that is already free are refused. Takes constant time.
    pub fn release_detached_node(&mut self, node: NodeId) -> bool {
        self.release_leaf(node, false)
    }

    /// Return removed leaves once layout has stopped referring to them.
    /// Prune obsolete styles once per batch, even if the page stays idle.
    #[doc(hidden)]
    pub fn release_nodes_after_layout(&mut self, nodes: &[NodeId]) {
        let mut complete = true;
        for &node in nodes {
            let released = self.release_leaf(node, true);
            debug_assert!(released, "a removed node is detached and has no children");
            complete &= released;
        }
        if complete {
            self.nodes.collapse_retired_pages(nodes);
        }
        let live = self.nodes.len() - self.free_nodes.len();
        if self.styles.outgrew(live) {
            if live == 1 {
                // A replaced page often leaves just the root.
                let root = &self.nodes[self.root.index()];
                self.styles.keep_only(
                    [Some(&root.style), root.computed.as_ref()]
                        .into_iter()
                        .flatten(),
                );
            } else {
                self.keep_live_styles();
            }
        }
    }

    fn release_leaf(&mut self, node: NodeId, after_layout: bool) -> bool {
        if node == self.root || node.index() >= self.nodes.len() {
            return false;
        }
        let data = &self.nodes[node.index()];
        if !data.parent.is_none() || !data.first_child.is_none() || !data.last_child.is_none() {
            return false;
        }
        if self.released[node.index()] {
            return false;
        }
        if self.legacy_canvas_body == Some(node) {
            self.legacy_canvas_body = None;
        }
        if after_layout {
            self.nodes.retire(node.index());
        }
        self.released[node.index()] = true;
        self.install_copied_node(node, NodeData::new(ElementTag::Div));
        self.free_nodes.push(node.0);
        true
    }

    /// Insert `child` before the current first child of `parent`.
    pub fn prepend_child(&mut self, parent: NodeId, child: NodeId) {
        assert!(self.nodes[child.index()].parent.is_none());
        assert_ne!(parent, child);
        let first = self.nodes[parent.index()].first_child;
        self.root_child_changed(parent, child);
        self.nodes[child.index()].parent = parent;
        self.nodes[child.index()].prev_sibling = NodeId::NONE;
        self.nodes[child.index()].next_sibling = first;
        if first.is_none() {
            self.nodes[parent.index()].last_child = child;
        } else {
            self.nodes[first.index()].prev_sibling = child;
        }
        self.nodes[parent.index()].first_child = child;
    }

    /// Insert a detached node immediately before an attached sibling.
    pub fn insert_before(&mut self, sibling: NodeId, child: NodeId) {
        assert!(self.nodes[child.index()].parent.is_none());
        let parent = self.nodes[sibling.index()].parent;
        assert!(!parent.is_none());
        let previous = self.nodes[sibling.index()].prev_sibling;
        self.root_child_changed(parent, child);
        self.nodes[child.index()].parent = parent;
        self.nodes[child.index()].prev_sibling = previous;
        self.nodes[child.index()].next_sibling = sibling;
        self.nodes[sibling.index()].prev_sibling = child;
        if previous.is_none() {
            self.nodes[parent.index()].first_child = child;
        } else {
            self.nodes[previous.index()].next_sibling = child;
        }
    }

    /// Insert a detached node immediately after an attached sibling.
    fn insert_after_sibling(&mut self, sibling: NodeId, child: NodeId) {
        assert!(self.nodes[child.index()].parent.is_none());
        let parent = self.nodes[sibling.index()].parent;
        assert!(!parent.is_none());
        let next = self.nodes[sibling.index()].next_sibling;
        self.root_child_changed(parent, child);
        self.nodes[child.index()].parent = parent;
        self.nodes[child.index()].prev_sibling = sibling;
        self.nodes[child.index()].next_sibling = next;
        self.nodes[sibling.index()].next_sibling = child;
        if next.is_none() {
            self.nodes[parent.index()].last_child = child;
        } else {
            self.nodes[next.index()].prev_sibling = child;
        }
    }

    /// Create and attach an ordinary arena node for `::before` or `::after`.
    /// CSS tree order is guaranteed even when both pseudo boxes are present.
    pub fn insert_pseudo_element(&mut self, origin: NodeId, kind: PseudoElementKind) -> NodeId {
        let pseudo = self.create_node(ElementTag::Span);
        self.nodes[pseudo.index()].pseudo_kind = Some(kind);
        self.nodes[pseudo.index()].pseudo_origin = origin;
        match kind {
            PseudoElementKind::Backdrop => {}
            PseudoElementKind::Before | PseudoElementKind::Marker => {
                self.prepend_child(origin, pseudo)
            }
            // A scroll-marker group is an external box immediately before or
            // after the originating scroll container.  Keep its origin link
            // for virtual marker collection, but put it in the parent's flow
            // so it contributes size and is not clipped by the scrollport.
            PseudoElementKind::ScrollMarkerGroup
                if !self.nodes[origin.index()].parent.is_none()
                    && self.nodes[origin.index()].style.scroll_marker_group
                        == ScrollMarkerGroup::Before =>
            {
                self.insert_before(origin, pseudo)
            }
            PseudoElementKind::ScrollMarkerGroup
                if self.nodes[origin.index()].parent.is_none()
                    && self.nodes[origin.index()].style.scroll_marker_group
                        == ScrollMarkerGroup::Before =>
            {
                self.prepend_child(origin, pseudo)
            }
            PseudoElementKind::ScrollMarkerGroup
                if !self.nodes[origin.index()].parent.is_none() =>
            {
                // In the external pseudo tree, scroll buttons precede an
                // `after` marker group. Generation may discover the group
                // after its buttons, so insert beyond the complete button
                // run rather than immediately after the principal box.
                let mut sibling = origin;
                let mut next = self.nodes[sibling.index()].next_sibling;
                while !next.is_none()
                    && matches!(
                        self.nodes[next.index()].pseudo_kind,
                        Some(PseudoElementKind::ScrollButton(_))
                    )
                    && self.nodes[next.index()].pseudo_origin == origin
                {
                    sibling = next;
                    next = self.nodes[sibling.index()].next_sibling;
                }
                self.insert_after_sibling(sibling, pseudo)
            }
            // Scroll buttons are siblings of the scroll container's
            // principal box. Size containment and overflow clipping on the
            // scrollport therefore cannot suppress the passive control.
            PseudoElementKind::ScrollButton(_) if !self.nodes[origin.index()].parent.is_none() => {
                self.insert_after_sibling(origin, pseudo)
            }
            PseudoElementKind::After
            | PseudoElementKind::ScrollMarker
            | PseudoElementKind::ScrollButton(_)
            | PseudoElementKind::Column
            | PseudoElementKind::ColumnScrollMarker
            | PseudoElementKind::ScrollMarkerGroup
            | PseudoElementKind::DetailsContent
            | PseudoElementKind::ImageFallback => self.append_child(origin, pseudo),
        }
        pseudo
    }

    pub fn set_attribute(
        &mut self,
        node: NodeId,
        name: impl Into<String>,
        value: impl Into<String>,
    ) {
        let name = self.nodes[node.index()]
            .attribute_name(&name.into())
            .into_owned();
        self.nodes[node.index()]
            .attributes
            .insert(name, value.into());
    }

    pub fn attribute(&self, node: NodeId, name: &str) -> Option<&str> {
        let node = &self.nodes[node.index()];
        crate::layout_changes::check_attribute_read(node, name);
        node.attributes
            .get(&node.attribute_name(name))
            .map(String::as_str)
    }

    /// Resolve counters, quotes and `attr()` and materialize generated text as
    /// normal Text children. Call after the generated pseudo styles are set.
    /// Returns the created Text nodes in creation order; they may reuse
    /// released arena entries.
    pub fn materialize_generated_content(&mut self) -> Vec<NodeId> {
        let mut created = Vec::new();
        for (node, generated) in self.generated_texts() {
            if self.node(node).pseudo_kind.is_none() {
                self.set_marker(node, Some(generated));
            } else if !generated.is_empty() {
                created.push(self.append_generated_text(node, generated));
            }
        }
        created
    }

    /// Give the pseudo-element `node` its text as a Text child. It inherits
    /// from the pseudo-element, and has none of its box properties.
    pub fn append_generated_text(&mut self, node: NodeId, generated: String) -> NodeId {
        let text = self.create_node(ElementTag::Text);
        let style = ComputedStyle::for_pseudo(self.node(node).computed_style());
        self.install_computed_style(text, style);
        self.nodes[text.index()].text = Some(generated);
        self.append_child(node, text);
        text
    }

    /// Set the text that the `content` of a list item's `::marker` gives.
    /// Returns whether it changed.
    pub fn set_marker(&mut self, node: NodeId, text: Option<String>) -> bool {
        if self.node(node).marker == text {
            return false;
        }
        self.nodes[node.index()].marker = text;
        true
    }

    /// The counter styles in force.
    pub fn counter_styles(&self) -> &CounterStyles {
        &self.counter_styles
    }

    /// Replace the counter styles. Every number may look different after it.
    pub fn set_counter_styles(&mut self, styles: CounterStyles) {
        self.nodes.everything_changed();
        self.counter_styles = styles;
    }

    /// Access a node immutably.
    #[inline]
    pub fn node(&self, id: NodeId) -> &NodeData {
        &self.nodes[id.index()]
    }

    /// Access a node mutably (for setting style, text, etc.).
    #[inline]
    pub fn node_mut(&mut self, id: NodeId) -> &mut NodeData {
        self.before_node_write(id);
        &mut self.nodes[id.index()]
    }

    /// Iterate over child node IDs of `parent`.
    pub fn children(&self, parent: NodeId) -> ChildIter<'_> {
        ChildIter {
            doc: self,
            current: self.nodes[parent.index()].first_child,
        }
    }

    /// Return the legend that supplies an HTML fieldset's rendered legend box.
    ///
    /// `display: contents` removes its principal box, so legends below an
    /// unbroken chain of such elements participate as fieldset children in the
    /// box tree. Hidden, unboxed, and out-of-flow legends do not establish the
    /// fieldset's border area.
    pub fn fieldset_rendered_legend(&self, fieldset: NodeId) -> Option<NodeId> {
        if self.node(fieldset).tag != ElementTag::Fieldset {
            return None;
        }

        fn find(doc: &Document, parent: NodeId) -> Option<NodeId> {
            for child in doc.children(parent) {
                let node = doc.node(child);
                if node.style.display == Display::None || node.style.is_out_of_flow() {
                    continue;
                }
                if node.style.display == Display::Contents {
                    if let Some(legend) = find(doc, child) {
                        return Some(legend);
                    }
                } else if node.tag == ElementTag::Legend {
                    return Some(child);
                }
            }
            None
        }

        find(self, fieldset)
    }

    /// Count of all nodes in the document.
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Number of arena entries currently available for reuse.
    pub fn reusable_node_count(&self) -> usize {
        self.free_nodes.len()
    }

    /// Whether any attached/generated node requires the platform native text
    /// raster surface. This remains a document-level surface capability;
    /// individual fonts still select aliased versus LCD glyph masks.
    pub fn uses_native_control_text(&self) -> bool {
        self.uses_style(StyleQuery::NativeText)
    }

    /// Whether an author-selected face escapes the deterministic aliased
    /// Fontconfig family set and therefore needs an LCD-capable raster surface.
    /// Pseudo styles live on their originating element rather than as attached
    /// arena nodes, so include `::first-line` explicitly.
    pub fn uses_lcd_author_text(&self) -> bool {
        self.uses_style(StyleQuery::LcdText)
    }

    /// Compare two nodes of one tree in tree order: an ancestor precedes its
    /// descendants, and siblings follow their parent's child order. Arena
    /// indices say nothing about it, because insertion and reuse of released
    /// entries give any index to any position.
    ///
    /// # Panics
    /// Panics if the nodes are in different trees.
    pub fn compare_tree_order(&self, left: NodeId, right: NodeId) -> std::cmp::Ordering {
        use std::cmp::Ordering;

        let path = |node: NodeId| {
            let mut path: Vec<_> = std::iter::successors(Some(node), |node| {
                let parent = self.node(*node).parent;
                (!parent.is_none()).then_some(parent)
            })
            .collect();
            path.reverse();
            path
        };
        if left == right {
            return Ordering::Equal;
        }
        let (left_path, right_path) = (path(left), path(right));
        let shared = left_path
            .iter()
            .zip(&right_path)
            .take_while(|(left, right)| left == right)
            .count();
        assert!(shared > 0, "compared nodes must share a tree");
        match (left_path.get(shared), right_path.get(shared)) {
            (None, _) => Ordering::Less,
            (_, None) => Ordering::Greater,
            (Some(left), Some(right)) => {
                let later = std::iter::successors(Some(*left), |node| {
                    let next = self.node(*node).next_sibling;
                    (!next.is_none()).then_some(next)
                });
                if later.skip(1).any(|node| node == *right) {
                    Ordering::Less
                } else {
                    Ordering::Greater
                }
            }
        }
    }

    /// Register deterministic encoded image bytes and return their stable
    /// document-local identifier. Re-registering the same source/hash pair
    /// reuses the first entry.
    pub fn register_image_resource(
        &mut self,
        source: impl Into<String>,
        mime_type: impl Into<String>,
        sha256: impl Into<String>,
        bytes: impl Into<Vec<u8>>,
    ) -> ImageResourceId {
        self.image_resources
            .register(source.into(), mime_type, sha256.into(), bytes, true)
    }

    /// Register an image for the elements that will show it. Unlike one from
    /// [`Self::register_image_resource`], it is dropped with the last of them.
    pub fn register_shown_image(
        &mut self,
        source: impl Into<String>,
        mime_type: impl Into<String>,
        sha256: impl Into<String>,
        bytes: impl Into<Vec<u8>>,
    ) -> ImageResourceId {
        self.image_resources
            .register(source.into(), mime_type, sha256.into(), bytes, false)
    }

    #[inline]
    pub fn image_resource(&self, id: ImageResourceId) -> Option<&EncodedImageResource> {
        self.image_resources.get(id)
    }

    /// Let `name`, the identifier of a URL in CSS, stand for the registered
    /// image `id`.
    pub fn name_image_resource(&mut self, name: ImageResourceId, id: ImageResourceId) {
        self.image_resources.name(name, id);
    }

    /// Forget `name`: the image it stands for goes, unless something else
    /// shows it or it was registered for good.
    pub fn unname_image_resource(&mut self, name: ImageResourceId) {
        self.image_resources.unname(name);
    }

    #[inline]
    pub fn image_resource_count(&self) -> usize {
        self.image_resources.len()
    }

    /// Whether a node shows an image with this content hash.
    pub fn shows_image_content(&self, sha256: &str) -> bool {
        self.image_resources.shows_content(sha256)
    }

    /// Set the frame a canvas slot shows.
    pub fn set_canvas_frame(&mut self, slot: CanvasSlotId, frame: CanvasFrame) {
        if self.canvas_frames.len() <= slot.index() {
            self.canvas_frames.resize(slot.index() + 1, None);
        }
        self.canvas_frames[slot.index()] = Some(frame);
    }

    /// The frame a canvas slot shows, if it has one.
    #[inline]
    pub fn canvas_frame(&self, slot: CanvasSlotId) -> Option<&CanvasFrame> {
        self.canvas_frames.get(slot.index())?.as_ref()
    }

    /// Clear a canvas slot's frame.
    pub fn clear_canvas_frame(&mut self, slot: CanvasSlotId) {
        if let Some(frame) = self.canvas_frames.get_mut(slot.index()) {
            *frame = None;
        }
    }

    // Adding or removing any other child cannot change which HTML child
    // comes first.
    fn root_child_changed(&mut self, parent: NodeId, child: NodeId) {
        if parent == self.root && self.node(child).tag == ElementTag::Html {
            self.document_element.take();
        }
    }

    // Only the root and its direct children hold the links and tags
    // that document_element reads. Initializing a detached text node,
    // for example, must not cause a fresh scan of all its future siblings.
    fn before_node_write(&mut self, id: NodeId) {
        if id == self.root || self.node(id).parent == self.root {
            self.document_element.take();
        }
    }

    /// The direct `<html>` child of the viewport, for root-aware documents.
    pub fn document_element(&self) -> Option<NodeId> {
        *self.document_element.get_or_init(|| {
            self.children(self.root)
                .find(|&id| self.node(id).tag == ElementTag::Html)
        })
    }

    /// The direct `<body>` child of the document element.
    pub fn body_element(&self) -> Option<NodeId> {
        let html = self.document_element()?;
        self.children(html)
            .find(|&id| self.node(id).tag == ElementTag::Body)
    }

    /// Identify the synthetic body used by legacy two-node documents.
    ///
    /// Browser-shaped documents should use explicit `Html` and `Body` nodes.
    /// This compatibility hook keeps older generated builders independent of
    /// element-tag semantics while still allowing body background propagation.
    pub fn set_legacy_canvas_body(&mut self, body: NodeId) {
        assert_eq!(
            self.node(body).parent,
            self.root,
            "legacy canvas body must be a direct child of the viewport"
        );
        self.nodes.everything_changed();
        self.legacy_canvas_body = Some(body);
    }

    /// Element whose complete background is propagated to the document canvas.
    pub fn canvas_background_source(&self) -> Option<NodeId> {
        let Some(html) = self.document_element() else {
            // Historical generated documents omit an explicit html element,
            // so an authored root style is represented on the viewport and
            // their synthetic body is registered explicitly. An authored
            // root background wins over body propagation just like `<html>`.
            let root_style = &self.node(self.root).style;
            if !matches!(root_style.display, Display::None | Display::Contents)
                && (!root_style.background_color.is_transparent()
                    || !root_style.background_layers.is_empty()
                    || root_style.background_linear_gradient.is_some())
            {
                return Some(self.root);
            }
            // Do not infer a body from an arbitrary first child: ordinary
            // fragment/unit-test documents contain direct div children that
            // must retain normal box-scoped backgrounds.
            let body = self
                .legacy_canvas_body
                .filter(|body| self.node(*body).parent == self.root)?;
            let style = &self.node(body).style;
            return (!matches!(style.display, Display::None | Display::Contents)
                && (!style.background_color.is_transparent()
                    || !style.background_layers.is_empty()
                    || style.background_linear_gradient.is_some()))
            .then_some(body);
        };
        let html_style = &self.node(html).style;
        if matches!(html_style.display, Display::None | Display::Contents) {
            return None;
        }
        if !html_style.background_color.is_transparent()
            || !html_style.background_layers.is_empty()
            || html_style.background_linear_gradient.is_some()
        {
            return Some(html);
        }
        if html_style.contain.contains(Containment::PAINT) {
            return None;
        }
        let body = self.body_element()?;
        let body_style = &self.node(body).style;
        if matches!(body_style.display, Display::None | Display::Contents)
            || body_style.contain.contains(Containment::PAINT)
            || (body_style.background_color.is_transparent()
                && body_style.background_layers.is_empty()
                && body_style.background_linear_gradient.is_none())
        {
            None
        } else {
            Some(body)
        }
    }

    /// Whether body overflow is transferred to the viewport and reset to
    /// visible on the body box.
    pub fn body_overflow_is_propagated(&self) -> bool {
        let Some(html) = self.document_element() else {
            return false;
        };
        let Some(body) = self.body_element() else {
            return false;
        };
        let html_style = &self.node(html).style;
        let body_style = &self.node(body).style;
        !matches!(html_style.display, Display::None | Display::Contents)
            && !matches!(body_style.display, Display::None | Display::Contents)
            && html_style.overflow_x == Overflow::Visible
            && html_style.overflow_y == Overflow::Visible
            && !html_style.contain.contains(Containment::PAINT)
            && !body_style.contain.contains(Containment::PAINT)
            && (body_style.overflow_x != Overflow::Visible
                || body_style.overflow_y != Overflow::Visible)
    }
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

pub(crate) fn resolve_generated_items(
    items: &[GeneratedContentItem],
    origin: Option<&NodeData>,
    counters: &[Counter],
    counter_styles: &CounterStyles,
    quote_depth: &mut usize,
    authored_quotes: &[QuotePair],
) -> String {
    let default_quotes = [
        QuotePair {
            open: "\u{201c}".to_string(),
            close: "\u{201d}".to_string(),
        },
        QuotePair {
            open: "\u{2018}".to_string(),
            close: "\u{2019}".to_string(),
        },
    ];
    let quotes = if authored_quotes.is_empty() {
        &default_quotes[..]
    } else {
        authored_quotes
    };
    let quote_at = |depth: usize| &quotes[depth.min(quotes.len() - 1)];
    let mut output = String::new();
    for item in items {
        match item {
            GeneratedContentItem::String(value) => output.push_str(value),
            GeneratedContentItem::Attribute(name) => {
                // A name without a prefix is one without a namespace (CSS
                // Values 5, "attr()"), in the letter case of the element.
                let value =
                    origin.and_then(|origin| origin.plain_attribute(&origin.attribute_name(name)));
                output.push_str(value.unwrap_or_default());
            }
            GeneratedContentItem::Counter { name, style } => {
                let value = counters
                    .iter()
                    .rfind(|counter| counter.name == *name)
                    .map_or(0, |counter| counter.value);
                output.push_str(&counter_styles.representation(style.name(), value));
            }
            GeneratedContentItem::Counters {
                name,
                separator,
                style,
            } => {
                let mut values: Vec<_> = counters
                    .iter()
                    .filter(|counter| counter.name == *name)
                    .map(|counter| counter_styles.representation(style.name(), counter.value))
                    .collect();
                if values.is_empty() {
                    values.push(counter_styles.representation(style.name(), 0));
                }
                output.push_str(&values.join(separator));
            }
            GeneratedContentItem::OpenQuote => {
                output.push_str(&quote_at(*quote_depth).open);
                *quote_depth += 1;
            }
            GeneratedContentItem::CloseQuote => {
                *quote_depth = quote_depth.saturating_sub(1);
                output.push_str(&quote_at(*quote_depth).close);
            }
            GeneratedContentItem::NoOpenQuote => *quote_depth += 1,
            GeneratedContentItem::NoCloseQuote => {
                *quote_depth = quote_depth.saturating_sub(1);
            }
        }
    }
    output
}

/// Iterator over children of a node.
pub struct ChildIter<'a> {
    doc: &'a Document,
    current: NodeId,
}

impl<'a> Iterator for ChildIter<'a> {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        if self.current.is_none() {
            return None;
        }
        let id = self.current;
        self.current = self.doc.nodes[id.index()].next_sibling;
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_style::CounterStyle;

    #[test]
    fn form_control_accent_follows_the_platform_accent() {
        let mut doc = Document::new();
        assert_eq!(
            doc.form_control_accent(),
            Color::from_rgba8(0, 117, 255, 255)
        );
        doc.set_platform_colors(div_style::PlatformColors {
            accent: Some([[0, 120, 212], [90, 180, 255]]),
            selected_text: None,
        });
        assert_eq!(
            doc.form_control_accent(),
            Color::from_rgba8(0, 120, 212, 255)
        );
        assert_eq!(
            doc.platform_accent_color(true),
            Some(Color::from_rgba8(90, 180, 255, 255))
        );
        doc.set_platform_colors(Default::default());
        assert_eq!(doc.platform_accent_color(false), None);
        assert_eq!(
            doc.form_control_accent(),
            Color::from_rgba8(0, 117, 255, 255)
        );
    }

    fn root_aware_document() -> (Document, NodeId, NodeId) {
        let mut doc = Document::new();
        let html = doc.create_node(ElementTag::Html);
        let body = doc.create_node(ElementTag::Body);
        doc.update_resolved_style(html, |style| style.display = Display::Block);
        doc.update_resolved_style(body, |style| style.display = Display::Block);
        doc.append_child(doc.root(), html);
        doc.append_child(html, body);
        (doc, html, body)
    }

    #[test]
    fn create_document() {
        let doc = Document::new();
        assert!(!doc.root().is_none());
        assert_eq!(doc.node(doc.root()).tag, ElementTag::Viewport);
        assert_eq!(doc.node_count(), 1);
    }

    #[test]
    fn appending_native_content_keeps_the_known_absence_of_html() {
        let mut doc = Document::new();
        let root = doc.root();
        assert_eq!(doc.document_element(), None);
        for _ in 0..16 {
            let row = doc.create_node(ElementTag::Div);
            doc.append_child(root, row);
            let text = doc.create_node(ElementTag::Text);
            doc.node_mut(text).text = Some("row".into());
            doc.append_child(row, text);
            assert_eq!(doc.document_element.get(), Some(&None));
        }
        let first = doc.node(root).first_child;
        doc.node_mut(first).tag = ElementTag::Html;
        assert_eq!(doc.document_element(), Some(first));
    }

    #[test]
    fn document_element_follows_root_edits_and_reused_entries() {
        let mut doc = Document::new();
        let root = doc.root();
        let a = doc.create_node(ElementTag::Div);
        let b = doc.create_node(ElementTag::Html);
        let c = doc.create_node(ElementTag::Html);
        doc.append_child(root, a);
        doc.append_child(a, b);
        assert_eq!(doc.document_element(), None);
        assert!(doc.detach(b));
        doc.append_child(root, b);
        assert_eq!(doc.document_element(), Some(b));
        doc.prepend_child(root, c);
        assert_eq!(doc.document_element(), Some(c));
        let copy = doc.clone();
        assert!(doc.detach(c));
        assert_eq!(doc.document_element(), Some(b));
        doc.insert_before(b, c);
        assert_eq!(doc.document_element(), Some(c));
        assert!(doc.detach(c));
        assert_eq!(doc.document_element(), Some(b));
        doc.insert_after_sibling(a, c);
        assert_eq!(doc.document_element(), Some(c));
        doc.node_mut(c).tag = ElementTag::Span;
        assert_eq!(doc.document_element(), Some(b));
        let mut data = doc.node(a).clone();
        data.tag = ElementTag::Html;
        doc.install_copied_node(a, data);
        assert_eq!(doc.document_element(), Some(a));
        assert!(doc.detach(a));
        assert!(doc.release_detached_node(a));
        let new = doc.create_node(ElementTag::Div);
        assert_eq!(new, a);
        doc.prepend_child(root, new);
        assert_eq!(doc.document_element(), Some(b));
        assert!(doc.detach(b));
        assert_eq!(doc.document_element(), None);
        assert_eq!(copy.document_element(), Some(c));
    }

    #[test]
    fn zoom_and_copied_styles_follow_their_own_dimensions() {
        let mut doc = Document::new();
        let image = doc.create_node(ElementTag::Image);
        let size = |width| ReplacedContent {
            resource: ReplacedResourceKind::MissingImage,
            intrinsic_width: Some(width),
            intrinsic_height: None,
            intrinsic_ratio: None,
        };
        let px = div_geometry::Length::px;
        doc.update_computed_style(image, |s| s.width = px(84.));
        doc.set_replaced_content(image, Some(size(48.)));
        assert!(doc.node(image).natural.is_none());
        doc.set_zoom(doc.raster_configuration(), 1.5);
        assert_eq!(doc.node(image).replaced, Some(size(72.)));
        assert_eq!(doc.node(image).computed_style().width, px(84.));
        assert_eq!(doc.node(image).style.width, px(126.));
        assert_eq!(doc.node(image).natural.as_deref(), Some(&size(48.)));
        let mut first = doc.clone();
        doc.update_computed_style(image, |s| s.width = px(26.));
        doc.set_replaced_content(image, Some(size(12.)));
        assert_eq!(doc.node(image).replaced, Some(size(18.)));
        doc.set_zoom(doc.raster_configuration(), 2.);
        assert_eq!(doc.node(image).computed_style().width, px(26.));
        assert_eq!(doc.node(image).style.width, px(52.));
        assert_eq!(doc.node(image).replaced, Some(size(24.)));
        assert_eq!(doc.node(image).natural.as_deref(), Some(&size(12.)));
        assert_eq!(first.node(image).natural.as_deref(), Some(&size(48.)));
        doc.set_replaced_content(image, None);
        assert!(doc.node(image).natural.is_none());
        doc.set_zoom(doc.raster_configuration(), 1.);
        assert!(doc.node(image).replaced.is_none());
        first.set_zoom(first.raster_configuration(), 1.);
        assert_eq!(first.node(image).style.width, px(84.));
        assert_eq!(first.node(image).replaced, Some(size(48.)));
        assert!(first.node(image).natural.is_none());
    }

    #[test]
    fn append_children() {
        let mut doc = Document::new();
        let root = doc.root();

        let a = doc.create_node(ElementTag::Div);
        let b = doc.create_node(ElementTag::Div);
        let c = doc.create_node(ElementTag::Div);

        doc.append_child(root, a);
        doc.append_child(root, b);
        doc.append_child(root, c);

        let children: Vec<NodeId> = doc.children(root).collect();
        assert_eq!(children.len(), 3);
        assert_eq!(children[0], a);
        assert_eq!(children[1], b);
        assert_eq!(children[2], c);

        // Verify parent pointers
        assert_eq!(doc.node(a).parent, root);
        assert_eq!(doc.node(b).parent, root);
        assert_eq!(doc.node(c).parent, root);

        // Verify sibling pointers
        assert_eq!(doc.node(a).next_sibling, b);
        assert_eq!(doc.node(b).prev_sibling, a);
        assert_eq!(doc.node(b).next_sibling, c);
        assert_eq!(doc.node(c).prev_sibling, b);
    }

    #[test]
    fn detach_repairs_sibling_links() {
        let mut doc = Document::new();
        let root = doc.root();
        let a = doc.create_node(ElementTag::Div);
        let b = doc.create_node(ElementTag::Div);
        let c = doc.create_node(ElementTag::Div);
        doc.append_child(root, a);
        doc.append_child(root, b);
        doc.append_child(root, c);
        assert!(doc.detach(b));
        assert_eq!(doc.children(root).collect::<Vec<_>>(), vec![a, c]);
        assert!(doc.node(b).parent.is_none());
        assert!(!doc.detach(b));
    }

    #[test]
    fn released_detached_nodes_reuse_arena_storage() {
        let mut document = Document::new();
        let node = document.create_node(ElementTag::Div);
        assert!(document.release_detached_node(node));
        assert_eq!(document.reusable_node_count(), 1);
        let replacement = document.create_node(ElementTag::Span);
        assert_eq!(replacement, node);
        assert_eq!(document.reusable_node_count(), 0);
        assert_eq!(document.node_count(), 2);
        assert_eq!(document.node(replacement).tag, ElementTag::Span);
    }

    #[test]
    fn a_node_is_released_once_and_only_when_detached_and_empty() {
        let mut document = Document::new();
        let root = document.root();
        let parent = document.create_node(ElementTag::Div);
        let child = document.create_node(ElementTag::Div);
        document.append_child(root, parent);
        document.append_child(parent, child);
        assert!(!document.release_detached_node(root));
        assert!(!document.release_detached_node(parent));
        assert!(!document.release_detached_node(child));
        assert!(document.detach(parent));
        assert!(!document.release_detached_node(parent));
        assert!(document.detach(child));
        assert!(document.release_detached_node(child));
        assert!(!document.release_detached_node(child));
        assert!(document.release_detached_node(parent));
        assert_eq!(document.reusable_node_count(), 2);

        // Once reused, the entry can be released again.
        let reused = document.create_node(ElementTag::Div);
        assert_eq!(reused, parent);
        assert!(document.release_detached_node(reused));
        assert_eq!(document.reusable_node_count(), 2);
    }

    /// A document whose first two children were released and created again,
    /// so that arena order and tree order differ: `[late, early]` in the
    /// tree has decreasing arena indices.
    fn reused_document() -> (Document, NodeId, NodeId) {
        let mut document = Document::new();
        let root = document.root();
        let first = document.create_node(ElementTag::Div);
        let second = document.create_node(ElementTag::Div);
        assert!(document.release_detached_node(first));
        assert!(document.release_detached_node(second));
        let late = document.create_node(ElementTag::Div);
        let early = document.create_node(ElementTag::Div);
        document.append_child(root, late);
        document.append_child(root, early);
        assert!(late.index() > early.index());
        (document, late, early)
    }

    #[test]
    fn tree_order_does_not_depend_on_arena_order() {
        use std::cmp::Ordering;
        let (mut document, late, early) = reused_document();
        let root = document.root();
        let inside = document.create_node(ElementTag::Span);
        document.append_child(late, inside);
        let order = [root, late, inside, early];
        for (left_index, left) in order.iter().enumerate() {
            for (right_index, right) in order.iter().enumerate() {
                assert_eq!(
                    document.compare_tree_order(*left, *right),
                    left_index.cmp(&right_index)
                );
            }
        }
        assert_eq!(document.compare_tree_order(late, early), Ordering::Less);
    }

    #[test]
    fn generated_text_in_reused_entries_is_reported() {
        let mut document = Document::new();
        let root = document.root();
        let released = document.create_node(ElementTag::Div);
        let pseudo = document.insert_pseudo_element(root, PseudoElementKind::Before);
        document.node_mut(pseudo).style.update_derived(|style| {
            style.content = Some(vec![GeneratedContentItem::String("generated".into())]);
        });
        assert!(document.release_detached_node(released));
        assert_eq!(document.materialize_generated_content(), [released]);
        assert_eq!(document.node(released).parent, pseudo);
    }

    #[test]
    fn a_removed_legacy_canvas_body_no_longer_paints_the_canvas() {
        let mut document = Document::new();
        let root = document.root();
        let body = document.create_node(ElementTag::Div);
        document.append_child(root, body);
        document.set_legacy_canvas_body(body);
        let red = |style: &mut ComputedStyle| {
            style.update_derived(|style| {
                style.background_color = Color::from_rgba8(255, 0, 0, 255);
            });
        };
        red(&mut document.node_mut(body).style);
        assert_eq!(document.canvas_background_source(), Some(body));
        assert!(document.detach(body));
        assert_eq!(document.canvas_background_source(), None);
        assert!(document.release_detached_node(body));

        // An ordinary child that reuses the entry is not the canvas body.
        let reused = document.create_node(ElementTag::Div);
        assert_eq!(reused, body);
        document.append_child(root, reused);
        red(&mut document.node_mut(reused).style);
        assert_eq!(document.canvas_background_source(), None);
    }

    #[test]
    fn pseudo_nodes_use_css_tree_order_and_materialize_attr_text() {
        let mut doc = Document::new();
        let origin = doc.create_node(ElementTag::Div);
        let authored = doc.create_node(ElementTag::Text);
        doc.node_mut(authored).text = Some("body".into());
        doc.append_child(doc.root(), origin);
        doc.append_child(origin, authored);
        doc.set_attribute(origin, "data-label", "value");

        let after = doc.insert_pseudo_element(origin, PseudoElementKind::After);
        doc.update_resolved_style(after, |style| {
            style.content = Some(vec![GeneratedContentItem::String("A".into())])
        });
        let before = doc.insert_pseudo_element(origin, PseudoElementKind::Before);
        doc.update_resolved_style(before, |style| {
            style.content = Some(vec![
                GeneratedContentItem::Attribute("data-label".into()),
                GeneratedContentItem::String(":".into()),
            ])
        });
        doc.materialize_generated_content();

        let children: Vec<_> = doc.children(origin).collect();
        assert_eq!(children, vec![before, authored, after]);
        assert_eq!(doc.node(before).pseudo_origin, origin);
        let before_text = doc.children(before).next().unwrap();
        let after_text = doc.children(after).next().unwrap();
        assert_eq!(doc.node(before_text).text.as_deref(), Some("value:"));
        assert_eq!(doc.node(after_text).text.as_deref(), Some("A"));
    }

    #[test]
    fn attr_text_matches_names_in_the_letter_case_of_the_element() {
        for (namespace, stored, asked, text) in [
            (Namespace::Html, "dataLabel", "DATALABEL", "x"),
            (Namespace::Svg, "dataLabel", "dataLabel", "x"),
            (Namespace::MathMl, "dataLabel", "dataLabel", "x"),
            (Namespace::MathMl, "dataLabel", "datalabel", ""),
        ] {
            let mut doc = Document::new();
            let origin = doc.create_node(ElementTag::Div);
            doc.node_mut(origin).namespace = namespace;
            doc.append_child(doc.root(), origin);
            doc.set_attribute(origin, stored, "x");
            let before = doc.insert_pseudo_element(origin, PseudoElementKind::Before);
            doc.update_resolved_style(before, |style| {
                style.content = Some(vec![
                    GeneratedContentItem::String(">".into()),
                    GeneratedContentItem::Attribute(asked.into()),
                ])
            });
            doc.materialize_generated_content();
            let node = doc.children(before).next().unwrap();
            assert_eq!(
                doc.node(node).text.as_deref(),
                Some(format!(">{text}").as_str()),
                "attr({asked}) of {stored} in {namespace:?}"
            );
        }
    }

    #[test]
    fn generated_counters_scope_format_and_quotes() {
        let mut doc = Document::new();
        let origin = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(origin, |style| {
            style.counter_reset = vec![div_style::CounterOperation {
                name: "section".into(),
                value: 3,
            }]
        });
        doc.append_child(doc.root(), origin);
        let before = doc.insert_pseudo_element(origin, PseudoElementKind::Before);
        doc.update_resolved_style(before, |style| {
            style.counter_increment = vec![div_style::CounterOperation {
                name: "section".into(),
                value: 1,
            }]
        });
        doc.update_resolved_style(before, |style| {
            style.content = Some(vec![
                GeneratedContentItem::OpenQuote,
                GeneratedContentItem::Counter {
                    name: "section".into(),
                    style: CounterStyle::UpperRoman,
                },
                GeneratedContentItem::CloseQuote,
            ])
        });
        doc.materialize_generated_content();
        let text = doc.children(before).next().unwrap();
        assert_eq!(doc.node(text).text.as_deref(), Some("“IV”"));
    }

    #[test]
    fn nested_children() {
        let mut doc = Document::new();
        let root = doc.root();

        let parent = doc.create_node(ElementTag::Div);
        let child = doc.create_node(ElementTag::Div);

        doc.append_child(root, parent);
        doc.append_child(parent, child);

        assert_eq!(doc.node(child).parent, parent);
        let root_children: Vec<_> = doc.children(root).collect();
        assert_eq!(root_children.len(), 1);

        let parent_children: Vec<_> = doc.children(parent).collect();
        assert_eq!(parent_children.len(), 1);
        assert_eq!(parent_children[0], child);
    }

    #[test]
    fn style_mutation() {
        let mut doc = Document::new();
        let node = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(node, |style| style.display = div_style::Display::Block);
        doc.update_resolved_style(node, |style| style.width = div_geometry::Length::px(100.0));
        doc.update_resolved_style(node, |style| style.background_color = div_style::Color::RED);

        assert_eq!(doc.node(node).style.display, div_style::Display::Block);
        assert_eq!(doc.node(node).style.width, div_geometry::Length::px(100.0));
    }

    #[test]
    fn fieldset_rendered_legend_follows_display_contents_box_children() {
        let mut doc = Document::new();
        let fieldset = doc.create_node(ElementTag::Fieldset);
        doc.append_child(doc.root(), fieldset);

        let ordinary = doc.create_node(ElementTag::Div);
        doc.append_child(fieldset, ordinary);
        let nested_ordinary_legend = doc.create_node(ElementTag::Legend);
        doc.append_child(ordinary, nested_ordinary_legend);

        let contents = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(contents, |style| style.display = Display::Contents);
        doc.append_child(fieldset, contents);
        let flattened_legend = doc.create_node(ElementTag::Legend);
        doc.append_child(contents, flattened_legend);

        let later_direct_legend = doc.create_node(ElementTag::Legend);
        doc.append_child(fieldset, later_direct_legend);

        assert_eq!(
            doc.fieldset_rendered_legend(fieldset),
            Some(flattened_legend)
        );

        doc.update_resolved_style(flattened_legend, |style| style.display = Display::Contents);
        assert_eq!(
            doc.fieldset_rendered_legend(fieldset),
            Some(later_direct_legend)
        );

        doc.update_resolved_style(later_direct_legend, |style| style.display = Display::None);
        assert_eq!(doc.fieldset_rendered_legend(fieldset), None);
    }

    #[test]
    fn installed_resolved_style_retains_document_raster_context() {
        let raster_configuration = RasterConfiguration::legacy_deterministic_aliased(true);
        let mut doc = Document::new_with_raster_configuration(
            div_text::FontCollection::system(),
            raster_configuration,
            2.0,
        );
        let node = doc.create_node(ElementTag::Div);

        doc.install_resolved_style(node, ComputedStyle::initial());

        assert_eq!(
            doc.node(node).style.raster_configuration,
            raster_configuration
        );
        assert_eq!(doc.node(node).style.device_scale_factor, 2.0);
    }

    #[test]
    fn root_background_precedes_body_canvas_propagation() {
        let (mut doc, html, body) = root_aware_document();
        doc.update_resolved_style(html, |style| style.background_color = div_style::Color::RED);
        doc.update_resolved_style(body, |style| {
            style.background_color = div_style::Color::BLUE
        });
        assert_eq!(doc.canvas_background_source(), Some(html));

        doc.update_resolved_style(html, |style| {
            style.background_color = div_style::Color::TRANSPARENT
        });
        assert_eq!(doc.canvas_background_source(), Some(body));
    }

    #[test]
    fn image_layers_participate_in_complete_canvas_background_selection() {
        let (mut doc, html, body) = root_aware_document();
        let image = div_style::CssImage::LinearGradient(div_style::CssLinearGradient {
            angle_degrees: 90.0,
            corner_direction: None,
            repeating: false,
            color_space: div_style::GradientColorSpace::Srgb,
            stops: vec![
                div_style::GradientStop {
                    color: div_style::StyleColor::Resolved(div_style::Color::RED),
                    position: div_style::GradientStopPosition::Percent(0.0),
                },
                div_style::GradientStop {
                    color: div_style::StyleColor::Resolved(div_style::Color::BLUE),
                    position: div_style::GradientStopPosition::Percent(100.0),
                },
            ],
        });
        doc.update_resolved_style(html, |style| {
            style
                .background_layers
                .push(div_style::BackgroundLayer::new(image.clone()));
        });
        assert_eq!(doc.canvas_background_source(), Some(html));

        doc.update_resolved_style(html, |style| style.background_layers.clear());
        doc.update_resolved_style(body, |style| {
            style
                .background_layers
                .push(div_style::BackgroundLayer::new(image));
        });
        assert_eq!(doc.canvas_background_source(), Some(body));
    }

    #[test]
    fn explicitly_registered_legacy_body_propagates_canvas_background() {
        let mut doc = Document::new();
        let body = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(body, |style| style.display = Display::Block);
        doc.update_resolved_style(body, |style| {
            style.background_color = div_style::Color::BLUE
        });
        doc.append_child(doc.root(), body);
        doc.set_legacy_canvas_body(body);
        assert_eq!(doc.canvas_background_source(), Some(body));

        let mut ordinary = Document::new();
        let div = ordinary.create_node(ElementTag::Div);
        ordinary.update_resolved_style(div, |style| style.display = Display::Block);
        ordinary
            .update_resolved_style(div, |style| style.background_color = div_style::Color::BLUE);
        ordinary.append_child(ordinary.root(), div);
        assert_eq!(ordinary.canvas_background_source(), None);
    }

    #[test]
    fn authored_legacy_root_background_precedes_registered_body() {
        let mut doc = Document::new();
        let body = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(body, |style| style.display = Display::Block);
        doc.update_resolved_style(body, |style| {
            style.background_color = div_style::Color::BLACK
        });
        doc.append_child(doc.root(), body);
        doc.set_legacy_canvas_body(body);
        doc.update_resolved_style(doc.root(), |style| {
            style.background_color = div_style::Color::WHITE
        });

        assert_eq!(doc.canvas_background_source(), Some(doc.root()));
    }

    #[test]
    fn hidden_or_unboxed_root_body_cannot_supply_canvas_background() {
        let (mut doc, html, body) = root_aware_document();
        doc.update_resolved_style(body, |style| style.background_color = div_style::Color::RED);
        doc.update_resolved_style(body, |style| style.display = Display::Contents);
        assert_eq!(doc.canvas_background_source(), None);

        doc.update_resolved_style(body, |style| style.display = Display::Block);
        doc.update_resolved_style(html, |style| style.display = Display::None);
        assert_eq!(doc.canvas_background_source(), None);
    }

    #[test]
    fn root_overflow_prevents_body_overflow_propagation() {
        let (mut doc, html, body) = root_aware_document();
        doc.update_resolved_style(body, |style| style.overflow_y = Overflow::Hidden);
        assert!(doc.body_overflow_is_propagated());

        doc.update_resolved_style(html, |style| style.overflow_y = Overflow::Hidden);
        assert!(!doc.body_overflow_is_propagated());
    }
}
