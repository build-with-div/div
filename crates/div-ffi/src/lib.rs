//! Panic-contained, generation-checked Div v0.2 C ABI.

#![deny(unsafe_op_in_unsafe_fn)]
// C callers cannot express Rust's `unsafe` call-site marker. Every exported
// boundary validates nulls and metadata before dereferencing, and documents
// the remaining readable/writable-memory preconditions in its safety contract.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

#[cfg(test)]
mod accessibility_scroll_info_tests;
mod accessibility_snapshot;
#[cfg(test)]
mod copy_output_tests;
#[cfg(test)]
mod document_root_tests;
mod easing_curve;
#[cfg(test)]
mod easing_curve_tests;
mod editing_command;
#[cfg(test)]
mod element_dimension_tests;
mod element_dimensions;
#[cfg(test)]
mod element_relation_tests;
mod element_relations;
mod event_properties;
mod focus_events;
#[cfg(test)]
mod focus_tests;
mod generated;
mod input_events;
#[cfg(test)]
mod listener_lifetime_tests;
#[cfg(test)]
mod missing_handle_tests;
mod named_timeline;
#[cfg(test)]
mod named_timeline_tests;
mod native_app;
#[cfg(test)]
mod native_app_tests;
#[cfg(test)]
mod property_removal_tests;
mod radius_axis;
#[cfg(test)]
mod radius_axis_tests;
#[cfg(test)]
mod raw_event_tests;
mod registry;
mod scroll_animation;
#[cfg(test)]
mod scroll_animation_tests;
#[cfg(test)]
mod scroll_bar_tests;
mod scroll_button;
#[cfg(test)]
mod scroll_button_tests;
#[cfg(test)]
mod timeline_reassignment_tests;
#[cfg(test)]
mod transform_literal_tests;
mod types;
mod value;
#[cfg(test)]
mod versioned_input_tests;
#[cfg(test)]
mod versioned_output_tests;
mod wheel_input;
#[cfg(test)]
mod wheel_input_tests;

pub use accessibility_snapshot::divui_accessibility_snapshot_get_scroll_info_v1;
pub use easing_curve::{
    divui_element_animate_v1, divui_element_smooth_scroll_into_view_v2,
    divui_element_smooth_scroll_to_v1, divui_element_transition_v1,
};
pub use editing_command::divui_element_edit_text_v1;
pub use element_dimensions::{
    divui_element_get_client_height_v1, divui_element_get_client_width_v1,
    divui_element_get_scroll_height_v1, divui_element_get_scroll_width_v1,
};
pub use element_relations::{divui_element_associated_form_v1, divui_element_parent_v1};
pub use event_properties::divui_event_properties_v1;
pub use focus_events::{divui_document_focused_element_v1, divui_event_focus_info_v1};
pub use input_events::divui_event_input_info_v1;
pub use named_timeline::{
    divui_document_get_animation_attachment_snapshot_v1,
    divui_document_get_animation_timeline_snapshot_v1, divui_document_seek_animation_progress_v1,
    divui_document_set_animation_attachment_range_v1,
    divui_document_set_animation_timeline_source_v1,
    divui_element_animate_with_attachment_range_v1,
};
pub use native_app::{divui_app_request_exit, divui_app_run};
pub use radius_axis::{
    divui_element_radius_axis_length_v1, divui_style_value_radius_axis_length_v1,
};
pub use scroll_animation::{
    divui_document_cancel_smooth_scroll_v1, divui_element_settle_scroll_snap_with_easing_v1,
};
pub use scroll_button::{
    divui_element_create_scroll_button_v1, divui_element_get_scroll_button_v1,
    divui_element_set_native_appearance_v1, divui_element_set_scroll_snap_strictness_v1,
    divui_element_set_scroll_snap_target_v1, divui_element_settle_scroll_snap_v1,
    divui_scroll_button_activate_v1, divui_scroll_button_copy_unavailable_reason_v1,
    divui_scroll_button_get_origin_v1, divui_scroll_button_get_snap_target_v1,
    divui_scroll_button_get_state_v1, divui_scroll_button_set_direction_v1,
};
pub use types::*;
pub use wheel_input::divui_document_dispatch_wheel_input_v1;

use div_compositor::SoftwareCompositor;
use div_dom::ElementTag;
use div_engine::{
    AccessibilityAction, AccessibilityLive, AccessibilityRelation, AccessibilityRole,
    AnimationEventKind, AnimationId, AnimationTimeline, ControlAdjustment, Engine, FontAxisRange,
    FontContainerFormat, FontFaceDescriptor, FontFeatureDefault, FontMetricOverrides,
    FontStyleRange, FontUnicodeRange, NodeHandle, PointerEventKind, ViewportAuthority,
    ViewportMetrics,
};
use div_style::{
    parse_literal, AnimationOptions, AnimationPhase, Border, BorderStyle, Color,
    CompositeOperation, CornerRadii, Easing, Edges, FillMode, FontFamilyList, Gap,
    GenericFontFamily, IterationCount, Keyframe, Keyframes, LengthValue, LinearStop, PlayState,
    PlaybackDirection, PropertyKeyframes, StepPosition, StyleProperty, StyleValue, TimelineAxis,
    TimelineRange, Transform2D, TransformList, TransformOperation,
};
use generated::{property_from_raw, valid_event_type};
use registry::{
    borrow_engine, borrow_engine_mut, bytes, destroy, document, element, element_document, ffi,
    ffi_preserve, ffi_value, get, last_error, register, utf8, AccessibilitySnapshotState, ApiError,
    AppState, DocumentState, ElementRef, FontFaceRef, HandleKind, ListenerRecord, ListenerRef,
    LocalHandle, ResourceRef,
};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr;
use std::rc::Rc;
use std::sync::Arc;

fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::new(DivUiStatus::InvalidArgument, message)
}

fn check_header(actual_size: u32, actual_abi: u32, required: usize) -> Result<(), ApiError> {
    if actual_abi != DIVUI_ABI_VERSION {
        return Err(ApiError::new(
            DivUiStatus::AbiMismatch,
            format!("ABI version {actual_abi:#010x} does not match {DIVUI_ABI_VERSION:#010x}"),
        ));
    }
    if (actual_size as usize) < required {
        return Err(invalid(format!(
            "struct_size {actual_size} is smaller than required {required}"
        )));
    }
    Ok(())
}

// SAFETY CONTRACT: non-null storage has an initialized, readable struct_size
// word. When the declared size includes both header words, abi_version is also
// initialized and readable. A successful check establishes the declared extent
// for T; callers still require aligned, writable output storage before writing.
// The remaining fields need not be initialized unless the API reads them.
unsafe fn versioned_output_header<T>(output: *mut T) -> Result<(u32, u32), ApiError> {
    if output.is_null() {
        return Err(invalid("versioned output is null"));
    }
    let struct_size = unsafe { ptr::read_unaligned(output.cast::<u32>()) };
    if struct_size < 2 * size_of::<u32>() as u32 {
        return Err(invalid("versioned output header is too small"));
    }
    let abi_version = unsafe { ptr::read_unaligned(output.cast::<u32>().add(1)) };
    check_header(struct_size, abi_version, size_of::<T>())?;
    Ok((struct_size, abi_version))
}

// SAFETY CONTRACT: the initialized header is readable. Once its size and ABI
// are accepted, the caller provides aligned, readable, initialized T fields
// for the call. Copying the legacy value ignores a caller's future tail.
unsafe fn versioned_input<T: Copy>(input: *const T) -> Result<T, ApiError> {
    // Header validation only reads memory; the cast does not permit writes.
    unsafe { versioned_output_header(input.cast_mut()) }?;
    Ok(unsafe { ptr::read(input) })
}

fn write_handle<T>(out: *mut *mut T, handle: LocalHandle) -> Result<(), ApiError> {
    if out.is_null() {
        return Err(invalid("output handle pointer is null"));
    }
    let token = register(handle)?;
    // SAFETY: the C contract requires `out` to point to writable storage for
    // one handle pointer. It was checked for null, and the token is opaque.
    unsafe { ptr::write(out, token as *mut T) };
    Ok(())
}

fn write_element_handle(
    out: *mut *mut DivUiElement,
    state: &Rc<DocumentState>,
    node: NodeHandle,
) -> Result<(), ApiError> {
    if out.is_null() {
        return Err(invalid("output element pointer is null"));
    }
    let token = focus_events::owned_element_handle(state, node)?;
    // SAFETY: the caller guarantees writable storage for one opaque pointer.
    unsafe { ptr::write(out, token) };
    Ok(())
}

fn element_address(state: &DocumentState, node: NodeHandle) -> Result<usize, ApiError> {
    state
        .element_handles
        .try_borrow()
        .map_err(|_| ApiError::new(DivUiStatus::Reentrant, "element handle map is borrowed"))?
        .get(&node)
        .and_then(|handles| handles.last())
        .copied()
        .ok_or_else(|| ApiError::new(DivUiStatus::InvalidHandle, "node has no live C handle"))
}

/// The address of a node's C handle, or 0 (a null handle) for a node that has
/// none: nobody asked for one, or it was destroyed and the node stayed.
fn element_address_or_null(state: &DocumentState, node: NodeHandle) -> Result<usize, ApiError> {
    match element_address(state, node) {
        Err(error) if error.status == DivUiStatus::InvalidHandle => Ok(0),
        address => address,
    }
}

/// Whether `node` still exists. A callback can destroy it.
fn node_is_live(state: &DocumentState, node: NodeHandle) -> Result<bool, ApiError> {
    Ok(borrow_engine(state)?.is_connected(node).is_ok())
}

fn new_document(config: &DivUiDocumentConfig) -> Result<Rc<DocumentState>, ApiError> {
    check_header(
        config.struct_size,
        config.abi_version,
        size_of::<DivUiDocumentConfig>(),
    )?;
    let viewport = viewport_metrics(&config.viewport)?;
    let engine = Rc::new(RefCell::new(Engine::new(viewport)?));
    let state = Rc::new(DocumentState {
        native: div::Document::from_shared_engine(engine.clone())
            .map_err(native_app::native_error)?,
        engine,
        update_depth: Cell::new(0),
        listeners: RefCell::new(Vec::new()),
        next_listener: Cell::new(1),
        element_handles: RefCell::new(std::collections::HashMap::new()),
        animation_events: RefCell::default(),
    });
    Ok(state)
}

fn viewport_metrics(raw: &DivUiViewportMetrics) -> Result<ViewportMetrics, ApiError> {
    if raw.reserved != 0 {
        return Err(invalid("viewport reserved field must be zero"));
    }
    let metrics = match raw.authority {
        1 => ViewportMetrics::from_logical_size(
            raw.logical_width,
            raw.logical_height,
            raw.device_scale_factor,
        ),
        2 => ViewportMetrics::from_physical_size(
            raw.physical_width,
            raw.physical_height,
            raw.device_scale_factor,
        ),
        _ => return Err(invalid("viewport authority is invalid")),
    }
    .map_err(|error| invalid(error.to_string()))?;
    if raw.authority == 1
        && (raw.physical_width != 0 || raw.physical_height != 0)
        && metrics.physical_size() != (raw.physical_width, raw.physical_height)
    {
        return Err(invalid(
            "logical viewport has inconsistent physical dimensions",
        ));
    }
    if raw.authority == 2
        && ((raw.logical_width != 0.0
            && raw.logical_width.to_bits() != metrics.logical_width().to_bits())
            || (raw.logical_height != 0.0
                && raw.logical_height.to_bits() != metrics.logical_height().to_bits()))
    {
        return Err(invalid(
            "physical viewport has inconsistent logical dimensions",
        ));
    }
    Ok(metrics)
}

fn element_tag(value: i32) -> Result<ElementTag, ApiError> {
    let tag = match value {
        0 => ElementTag::Div,
        1 => ElementTag::Span,
        2 => ElementTag::Break,
        3 => ElementTag::WordBreak,
        4 => ElementTag::Ruby,
        5 => ElementTag::RubyText,
        6 => ElementTag::Table,
        7 => ElementTag::TableCaption,
        8 => ElementTag::TableColumnGroup,
        9 => ElementTag::TableColumn,
        10 => ElementTag::TableHead,
        11 => ElementTag::TableBody,
        12 => ElementTag::TableFoot,
        13 => ElementTag::TableRow,
        14 => ElementTag::TableCell,
        15 => ElementTag::TableHeaderCell,
        16 => ElementTag::Image,
        17 => ElementTag::Canvas,
        18 => ElementTag::Svg,
        19 => ElementTag::IFrame,
        20 => ElementTag::Object,
        21 => ElementTag::Audio,
        22 => ElementTag::Video,
        23 => ElementTag::Input,
        24 => ElementTag::Button,
        25 => ElementTag::Meter,
        26 => ElementTag::Progress,
        27 => ElementTag::Fieldset,
        28 => ElementTag::Legend,
        29 => ElementTag::Details,
        30 => ElementTag::Summary,
        31 => ElementTag::TextArea,
        32 => ElementTag::Select,
        33 => ElementTag::Option,
        34 => ElementTag::OptGroup,
        35 => ElementTag::Form,
        36 => ElementTag::Embed,
        37 => ElementTag::Html,
        38 => ElementTag::Body,
        _ => return Err(invalid("unknown element tag")),
    };
    Ok(tag)
}

fn same_document(first: &ElementRef, second: &ElementRef) -> Result<Rc<DocumentState>, ApiError> {
    let first_document = element_document(first)?;
    let second_document = element_document(second)?;
    if !Rc::ptr_eq(&first_document, &second_document) {
        return Err(ApiError::new(
            DivUiStatus::WrongDocument,
            "elements belong to different documents",
        ));
    }
    Ok(first_document)
}

/// The node a scroll call on `element` acts on: the viewport for the
/// document element, which is the scrolling element, as in `divui`.
pub(crate) fn scroll_node(state: &DocumentState, node: NodeHandle) -> Result<NodeHandle, ApiError> {
    state
        .native
        .scroll_node_for_native_facade(node)
        .map_err(native_app::native_error)
}

fn with_element_mut<T>(
    address: usize,
    operation: impl FnOnce(&mut Engine, NodeHandle) -> Result<T, div_engine::EngineError>,
) -> Result<T, ApiError> {
    let element = element(address)?;
    let document = element_document(&element)?;
    let mut engine = borrow_engine_mut(&document)?;
    Ok(operation(&mut engine, element.node)?)
}

fn copy_array<T: Copy>(
    data: *const T,
    length: usize,
    label: &'static str,
) -> Result<Vec<T>, ApiError> {
    if length == 0 {
        return Ok(Vec::new());
    }
    if data.is_null()
        || length > isize::MAX as usize / std::mem::size_of::<T>().max(1)
        || length > 4096
    {
        return Err(invalid(format!("invalid {label} array")));
    }
    let mut result = Vec::new();
    result
        .try_reserve_exact(length)
        .map_err(|_| ApiError::new(DivUiStatus::OutOfMemory, "array allocation failed"))?;
    // SAFETY: the C contract requires `data` to reference `length` readable,
    // aligned `T` values for the call. Bounds and null were validated above.
    result.extend_from_slice(unsafe { std::slice::from_raw_parts(data, length) });
    Ok(result)
}

fn font_descriptor(raw: *const DivUiFontFaceDescriptor) -> Result<FontFaceDescriptor, ApiError> {
    if raw.is_null() {
        return Err(invalid("font descriptor is null"));
    }
    // SAFETY: the caller supplies initialized readable descriptor storage;
    // validate its prefix before copying the full legacy value.
    let raw = unsafe { versioned_input(raw) }?;
    let known_flags = DIVUI_FONT_FACE_HAS_SIZE_ADJUST
        | DIVUI_FONT_FACE_HAS_ASCENT_OVERRIDE
        | DIVUI_FONT_FACE_HAS_DESCENT_OVERRIDE
        | DIVUI_FONT_FACE_HAS_LINE_GAP_OVERRIDE;
    if raw.reserved != 0 || raw.flags & !known_flags != 0 {
        return Err(invalid("font descriptor contains reserved values"));
    }
    let family = utf8(raw.family, "font family")?;
    let unicode_ranges = copy_array(
        raw.unicode_ranges,
        raw.unicode_range_count,
        "font Unicode range",
    )?
    .into_iter()
    .map(|range| FontUnicodeRange {
        start: range.start,
        end: range.end,
    })
    .collect();
    let feature_defaults = copy_array(
        raw.feature_defaults,
        raw.feature_default_count,
        "font feature default",
    )?
    .into_iter()
    .map(|feature| FontFeatureDefault {
        tag: feature.tag,
        value: feature.value,
    })
    .collect();
    let style = match raw.style {
        DIVUI_FONT_FACE_STYLE_NORMAL => FontStyleRange::Normal,
        DIVUI_FONT_FACE_STYLE_ITALIC => FontStyleRange::Italic,
        DIVUI_FONT_FACE_STYLE_OBLIQUE => {
            FontStyleRange::Oblique(FontAxisRange::new(raw.style_min, raw.style_max))
        }
        _ => return Err(invalid("font style range is invalid")),
    };
    let optional = |flag: u32, value: f32| (raw.flags & flag != 0).then_some(value);
    Ok(FontFaceDescriptor {
        family,
        face_index: raw.face_index,
        style,
        weight: FontAxisRange::new(raw.weight_min, raw.weight_max),
        stretch: FontAxisRange::new(raw.stretch_min, raw.stretch_max),
        unicode_ranges,
        feature_defaults,
        size_adjust: optional(DIVUI_FONT_FACE_HAS_SIZE_ADJUST, raw.size_adjust),
        metric_overrides: FontMetricOverrides {
            ascent: optional(DIVUI_FONT_FACE_HAS_ASCENT_OVERRIDE, raw.ascent_override),
            descent: optional(DIVUI_FONT_FACE_HAS_DESCENT_OVERRIDE, raw.descent_override),
            line_gap: optional(DIVUI_FONT_FACE_HAS_LINE_GAP_OVERRIDE, raw.line_gap_override),
        },
    })
}

fn font_face_ref(address: usize) -> Result<FontFaceRef, ApiError> {
    match get(address, HandleKind::FontFace)? {
        LocalHandle::FontFace(value) => Ok(value),
        _ => unreachable!("kind checked by registry"),
    }
}

fn font_face_document(face: &FontFaceRef) -> Result<Rc<DocumentState>, ApiError> {
    face.document
        .upgrade()
        .ok_or_else(|| ApiError::new(DivUiStatus::InvalidHandle, "font document was destroyed"))
}

fn copy_bytes_to_c(
    value: &[u8],
    destination: *mut u8,
    capacity: usize,
    out_length: *mut usize,
    label: &'static str,
) -> Result<(), ApiError> {
    if out_length.is_null() {
        return Err(invalid(format!("{label} length output is null")));
    }
    if destination.is_null() && capacity != 0 {
        return Err(invalid(format!("{label} destination is null")));
    }
    // SAFETY: caller supplies writable storage for one size_t.
    unsafe { ptr::write(out_length, value.len()) };
    if destination.is_null() && capacity == 0 {
        return Ok(());
    }
    if capacity < value.len() {
        return Err(ApiError::new(
            DivUiStatus::BufferTooSmall,
            format!("{label} destination is too small"),
        ));
    }
    if !value.is_empty() {
        // SAFETY: capacity and null were validated and buffers do not overlap.
        unsafe { ptr::copy_nonoverlapping(value.as_ptr(), destination, value.len()) };
    }
    Ok(())
}

fn copy_array_to_c<T: Copy>(
    value: &[T],
    destination: *mut T,
    capacity: usize,
    out_count: *mut usize,
    label: &'static str,
) -> Result<(), ApiError> {
    if out_count.is_null() {
        return Err(invalid(format!("{label} count output is null")));
    }
    if destination.is_null() && capacity != 0 {
        return Err(invalid(format!("{label} destination is null")));
    }
    // SAFETY: caller supplies writable storage for one size_t.
    unsafe { ptr::write(out_count, value.len()) };
    if destination.is_null() && capacity == 0 {
        return Ok(());
    }
    if capacity < value.len() {
        return Err(ApiError::new(
            DivUiStatus::BufferTooSmall,
            format!("{label} destination is too small"),
        ));
    }
    if !value.is_empty() {
        // SAFETY: element capacity and null were validated.
        unsafe { ptr::copy_nonoverlapping(value.as_ptr(), destination, value.len()) };
    }
    Ok(())
}

// Preserve the shared animation allocation failure across legacy and additive
// entry points; malformed timing/property/curve inputs remain InvalidArgument.
fn animation_error(error: div_style::AnimationError) -> ApiError {
    let status = match &error {
        div_style::AnimationError::AllocationFailure => DivUiStatus::OutOfMemory,
        _ => DivUiStatus::InvalidArgument,
    };
    ApiError::new(status, error.to_string())
}

fn animation_easing(value: DivUiEasing) -> Result<Easing, ApiError> {
    if value.reserved != 0 || value.values.iter().any(|number| !number.is_finite()) {
        return Err(invalid(
            "animation easing contains invalid or reserved values",
        ));
    }
    let step_position = match value.step_position {
        0 => StepPosition::JumpStart,
        1 => StepPosition::JumpEnd,
        2 => StepPosition::JumpNone,
        3 => StepPosition::JumpBoth,
        _ => return Err(invalid("unknown step position")),
    };
    match value.kind {
        0 => Ok(Easing::Linear),
        1 => Easing::cubic_bezier(
            value.values[0],
            value.values[1],
            value.values[2],
            value.values[3],
        )
        .map_err(animation_error),
        2 => Easing::steps(value.step_count, step_position).map_err(animation_error),
        3 => Easing::linear_stops(vec![
            LinearStop {
                input: value.values[0],
                output: value.values[1],
            },
            LinearStop {
                input: value.values[2],
                output: value.values[3],
            },
        ])
        .map_err(animation_error),
        _ => Err(invalid("unknown animation easing kind")),
    }
}

struct AnimationTimingInput {
    delay_ms: f64,
    duration_ms: f64,
    iterations: f64,
    playback_rate: f64,
    direction: u32,
    fill: u32,
    play_state: u32,
    composite: u32,
}

fn animation_options(value: *const DivUiAnimationOptions) -> Result<AnimationOptions, ApiError> {
    if value.is_null() {
        return Err(invalid("animation options are null"));
    }
    // SAFETY: validate the readable header before copying legacy fields.
    let value = unsafe { versioned_input(value) }?;
    animation_options_values(
        AnimationTimingInput {
            delay_ms: value.delay_ms,
            duration_ms: value.duration_ms,
            iterations: value.iterations,
            playback_rate: value.playback_rate,
            direction: value.direction,
            fill: value.fill,
            play_state: value.play_state,
            composite: value.composite,
        },
        animation_easing(value.easing)?,
    )
}

fn animation_options_values(
    value: AnimationTimingInput,
    easing: Easing,
) -> Result<AnimationOptions, ApiError> {
    let iterations = if value.iterations == -1.0 {
        IterationCount::Infinite
    } else {
        IterationCount::Number(value.iterations)
    };
    let direction = match value.direction {
        0 => PlaybackDirection::Normal,
        1 => PlaybackDirection::Reverse,
        2 => PlaybackDirection::Alternate,
        3 => PlaybackDirection::AlternateReverse,
        _ => return Err(invalid("unknown animation direction")),
    };
    let fill = match value.fill {
        0 => FillMode::None,
        1 => FillMode::Forwards,
        2 => FillMode::Backwards,
        3 => FillMode::Both,
        _ => return Err(invalid("unknown animation fill mode")),
    };
    let play_state = match value.play_state {
        0 => PlayState::Running,
        1 => PlayState::Paused,
        _ => return Err(invalid("unknown animation play state")),
    };
    let composite = match value.composite {
        0 => CompositeOperation::Replace,
        1 => CompositeOperation::Add,
        2 => CompositeOperation::Accumulate,
        _ => return Err(invalid("unknown animation composite operation")),
    };
    let options = AnimationOptions {
        delay_ms: value.delay_ms,
        duration_ms: value.duration_ms,
        iterations,
        direction,
        fill,
        play_state,
        playback_rate: value.playback_rate,
        composite,
        easing,
    };
    options.validate().map_err(animation_error)?;
    Ok(options)
}

fn animation_timeline(
    owner: &Rc<DocumentState>,
    value: *const DivUiAnimationTimeline,
) -> Result<AnimationTimeline, ApiError> {
    if value.is_null() {
        return Ok(AnimationTimeline::Document);
    }
    // SAFETY: the caller supplies initialized readable timeline storage;
    // validate its prefix before copying the full legacy value.
    let value = unsafe { versioned_input(value) }?;
    if value.kind == 0 {
        if !value.source.is_null() {
            return Err(invalid("document timelines must not specify a source"));
        }
        return Ok(AnimationTimeline::Document);
    }
    let source = element(value.source as usize)?;
    let source_document = element_document(&source)?;
    if !Rc::ptr_eq(owner, &source_document) {
        return Err(ApiError::new(
            DivUiStatus::WrongDocument,
            "animation timeline source belongs to another document",
        ));
    }
    let axis = match value.axis {
        0 => TimelineAxis::Block,
        1 => TimelineAxis::Inline,
        2 => TimelineAxis::X,
        3 => TimelineAxis::Y,
        _ => return Err(invalid("unknown animation timeline axis")),
    };
    let range = TimelineRange::new(value.range_start, value.range_end)
        .map_err(|error| invalid(error.to_string()))?;
    match value.kind {
        1 => Ok(AnimationTimeline::Scroll {
            source: source.node,
            axis,
            range,
        }),
        2 => Ok(AnimationTimeline::View {
            subject: source.node,
            axis,
            range,
        }),
        _ => Err(invalid("unknown animation timeline kind")),
    }
}

fn flush_animation_events(state: &Rc<DocumentState>) -> Result<(), ApiError> {
    let events = borrow_engine_mut(state)?.drain_animation_events();
    for animation_event in &events {
        if !node_is_live(state, animation_event.target)? {
            continue;
        }
        // The event bubbles, so an ancestor may listen for it.
        let address = element_address_or_null(state, animation_event.target)?;
        let event_type = match animation_event.kind {
            AnimationEventKind::Start => 20,
            AnimationEventKind::Iteration => 21,
            AnimationEventKind::End => 22,
            AnimationEventKind::Cancel => 23,
        };
        let mut event = synthesized_event(
            event_type,
            DivUiUtf8 {
                data: ptr::null(),
                length: 0,
            },
        );
        event.timestamp_ns = (animation_event.elapsed_time_ms.max(0.0) * 1_000_000.0) as u64;
        dispatch_event_to(state, animation_event.target, address, &mut event, false)?;
    }
    state
        .animation_events
        .try_borrow_mut()
        .map_err(|_| ApiError::new(DivUiStatus::Reentrant, "animation event queue is borrowed"))?
        .extend(events);
    Ok(())
}

// SAFETY CONTRACT: no pointers are accepted; this constant query is reentrant.
#[no_mangle]
pub extern "C" fn divui_abi_version() -> u32 {
    DIVUI_ABI_VERSION
}

// SAFETY CONTRACT: `out_error` must be writable for its declared struct size.
#[no_mangle]
pub extern "C" fn divui_error_get_last(out_error: *mut DivUiErrorInfo) -> DivUiStatus {
    ffi_preserve(|| {
        let saved = last_error();
        // SAFETY: the caller initializes the readable versioned header and
        // supplies aligned, writable storage for its declared extent.
        let (struct_size, abi_version) = unsafe { versioned_output_header(out_error) }?;
        let output = DivUiErrorInfo {
            struct_size,
            abi_version,
            status: saved.status,
            detail: saved.detail,
            message_length: saved.message.len(),
        };
        unsafe { ptr::write(out_error, output) };
        Ok(())
    })
}

// SAFETY CONTRACT: `out_length` is writable; `destination` is writable for
// `capacity` bytes when capacity is nonzero. Messages are not NUL-terminated.
#[no_mangle]
pub extern "C" fn divui_error_copy_message(
    destination: *mut u8,
    capacity: usize,
    out_length: *mut usize,
) -> DivUiStatus {
    ffi_preserve(|| {
        let saved = last_error();
        if out_length.is_null() {
            return Err(invalid("out_length is null"));
        }
        // SAFETY: the caller guarantees writable storage for one `size_t`.
        unsafe { ptr::write(out_length, saved.message.len()) };
        if destination.is_null() && capacity == 0 {
            return Ok(());
        }
        if capacity < saved.message.len() {
            return Err(ApiError::new(
                DivUiStatus::BufferTooSmall,
                "error message destination is too small",
            ));
        }
        if !saved.message.is_empty() {
            if destination.is_null() {
                return Err(invalid("destination is null"));
            }
            // SAFETY: capacity was checked and the caller guarantees that the
            // destination references that many writable bytes. Regions cannot
            // overlap because the source is Rust-owned TLS storage.
            unsafe {
                ptr::copy_nonoverlapping(saved.message.as_ptr(), destination, saved.message.len())
            };
        }
        Ok(())
    })
}

// SAFETY CONTRACT: `config` is readable and `out_app` is writable for one handle.
#[no_mangle]
pub extern "C" fn divui_app_create(
    config: *const DivUiAppConfig,
    out_app: *mut *mut DivUiApp,
) -> DivUiStatus {
    ffi(|| {
        if config.is_null() {
            return Err(invalid("config is null"));
        }
        // SAFETY: validate the initialized header before reading the full
        // caller-owned configuration and its initialized legacy fields.
        let config = unsafe { versioned_input(config) }?;
        if config.reserved != 0 {
            return Err(invalid("reserved app configuration fields must be zero"));
        }
        if config.backend > 2 {
            return Err(invalid("unknown backend preference"));
        }
        let _title = utf8(config.title, "title")?;
        let document_config = DivUiDocumentConfig {
            struct_size: size_of::<DivUiDocumentConfig>() as u32,
            abi_version: DIVUI_ABI_VERSION,
            viewport: DivUiViewportMetrics {
                logical_width: f64::from(config.width),
                logical_height: f64::from(config.height),
                physical_width: config.width,
                physical_height: config.height,
                device_scale_factor: 1.0,
                authority: 1,
                reserved: 0,
            },
        };
        let document = new_document(&document_config)?;
        // A build without a desktop runtime never opens the app's window.
        #[cfg(any(
            all(feature = "linux", target_os = "linux"),
            all(feature = "macos", target_os = "macos"),
            all(feature = "windows", target_os = "windows")
        ))]
        document
            .native
            .enter_window_for_native_facade()
            .map_err(native_app::native_error)?;
        let state = Rc::new(AppState {
            document,
            #[cfg(any(
                all(feature = "linux", target_os = "linux"),
                all(feature = "macos", target_os = "macos"),
                all(feature = "windows", target_os = "windows")
            ))]
            title: _title,
            #[cfg(any(
                all(feature = "linux", target_os = "linux"),
                all(feature = "macos", target_os = "macos"),
                all(feature = "windows", target_os = "windows")
            ))]
            backend: config.backend,
            running: Cell::new(false),
            has_run: Cell::new(false),
            exit_requested: Cell::new(false),
            exit_handle: RefCell::new(None),
        });
        write_handle(out_app, LocalHandle::App(state))
    })
}

// SAFETY CONTRACT: `app` is either null or a Div app handle owned by this thread.
#[no_mangle]
pub extern "C" fn divui_app_destroy(app: *mut DivUiApp) -> DivUiStatus {
    ffi(|| {
        let state = native_app::app_state(app)?;
        if state.running.get() {
            return Err(ApiError::new(
                DivUiStatus::InvalidState,
                "cannot destroy an app while its native run is active",
            ));
        }
        destroy(app as usize, HandleKind::App)?;
        Ok(())
    })
}

// SAFETY CONTRACT: `app` is a live app handle and `out_document` is writable.
#[no_mangle]
pub extern "C" fn divui_app_document(
    app: *mut DivUiApp,
    out_document: *mut *mut DivUiDocument,
) -> DivUiStatus {
    ffi(|| {
        let app = match get(app as usize, HandleKind::App)? {
            LocalHandle::App(value) => value,
            _ => unreachable!("kind checked by registry"),
        };
        write_handle(out_document, LocalHandle::Document(app.document.clone()))
    })
}

// SAFETY CONTRACT: `config` is readable and `out_document` is writable.
#[no_mangle]
pub extern "C" fn divui_document_create(
    config: *const DivUiDocumentConfig,
    out_document: *mut *mut DivUiDocument,
) -> DivUiStatus {
    ffi(|| {
        if config.is_null() {
            return Err(invalid("config is null"));
        }
        // SAFETY: validate the initialized header before reading the full
        // caller-owned configuration and its initialized legacy fields.
        let config = unsafe { versioned_input(config) }?;
        write_handle(out_document, LocalHandle::Document(new_document(&config)?))
    })
}

// SAFETY CONTRACT: `document` is a live document handle owned by this thread.
#[no_mangle]
pub extern "C" fn divui_document_destroy(document: *mut DivUiDocument) -> DivUiStatus {
    ffi(|| {
        destroy(document as usize, HandleKind::Document)?;
        Ok(())
    })
}

// SAFETY CONTRACT: `document` is live and `out_root` is writable.
#[no_mangle]
pub extern "C" fn divui_document_root(
    document_handle: *mut DivUiDocument,
    out_root: *mut *mut DivUiElement,
) -> DivUiStatus {
    ffi(|| {
        if out_root.is_null() {
            return Err(invalid("out_root is null"));
        }
        let state = document(document_handle as usize)?;
        let (_, node) = state.native.document_root_for_native_facade();
        write_element_handle(out_root, &state, node)
    })
}

// SAFETY CONTRACT: `document` is live and `out_element` is writable.
#[no_mangle]
pub extern "C" fn divui_document_element(
    document_handle: *mut DivUiDocument,
    out_element: *mut *mut DivUiElement,
) -> DivUiStatus {
    ffi(|| {
        if out_element.is_null() {
            return Err(invalid("out_element is null"));
        }
        let state = document(document_handle as usize)?;
        let (node, _) = state.native.document_root_for_native_facade();
        write_element_handle(out_element, &state, node)
    })
}

// SAFETY CONTRACT: `document` is live, `id` names readable UTF-8 bytes, and
// `out_element` is writable. A found result is an owned handle; release it
// with `divui_element_destroy`. A missing ID writes null and returns success.
#[no_mangle]
pub extern "C" fn divui_document_element_by_id(
    document_handle: *mut DivUiDocument,
    id: DivUiUtf8,
    out_element: *mut *mut DivUiElement,
) -> DivUiStatus {
    ffi(|| {
        if out_element.is_null() {
            return Err(invalid("out_element is null"));
        }
        // SAFETY: the caller guarantees storage for one output pointer.
        unsafe { ptr::write(out_element, ptr::null_mut()) };
        let state = document(document_handle as usize)?;
        let id = utf8(id, "id")?;
        let node = borrow_engine(&state)?.element_by_id(&id);
        if let Some(node) = node {
            write_element_handle(out_element, &state, node)?;
        }
        Ok(())
    })
}

// SAFETY CONTRACT: both pointers reference live/readable objects for this call.
#[no_mangle]
pub extern "C" fn divui_document_set_viewport(
    document_handle: *mut DivUiDocument,
    viewport: *const DivUiDocumentConfig,
) -> DivUiStatus {
    ffi(|| {
        if viewport.is_null() {
            return Err(invalid("viewport is null"));
        }
        // SAFETY: validate the initialized header before reading the full
        // caller-owned configuration and its initialized legacy fields.
        let config = unsafe { versioned_input(viewport) }?;
        let viewport = viewport_metrics(&config.viewport)?;
        let state = document(document_handle as usize)?;
        borrow_engine_mut(&state)?.set_viewport(viewport)?;
        Ok(())
    })
}

// SAFETY CONTRACT: `out_viewport` points to writable storage for one value.
#[no_mangle]
pub extern "C" fn divui_document_get_viewport(
    document_handle: *mut DivUiDocument,
    out_viewport: *mut DivUiViewportMetrics,
) -> DivUiStatus {
    ffi(|| {
        if out_viewport.is_null() {
            return Err(invalid("out_viewport is null"));
        }
        let state = document(document_handle as usize)?;
        let metrics = borrow_engine(&state)?.viewport();
        let value = DivUiViewportMetrics {
            logical_width: metrics.logical_width(),
            logical_height: metrics.logical_height(),
            physical_width: metrics.physical_width(),
            physical_height: metrics.physical_height(),
            device_scale_factor: metrics.device_scale_factor(),
            authority: match metrics.authority() {
                ViewportAuthority::Logical => 1,
                ViewportAuthority::Physical => 2,
            },
            reserved: 0,
        };
        // SAFETY: the caller guarantees writable storage and null was rejected.
        unsafe { ptr::write(out_viewport, value) };
        Ok(())
    })
}

// SAFETY CONTRACT: `document` is a live document handle owned by this thread.
#[no_mangle]
pub extern "C" fn divui_document_begin_update(document_handle: *mut DivUiDocument) -> DivUiStatus {
    ffi(|| {
        let state = document(document_handle as usize)?;
        let depth = state
            .update_depth
            .get()
            .checked_add(1)
            .ok_or_else(|| ApiError::new(DivUiStatus::InvalidState, "update depth overflow"))?;
        state.update_depth.set(depth);
        Ok(())
    })
}

// SAFETY CONTRACT: `document` is live and has a matching begin-update call.
#[no_mangle]
pub extern "C" fn divui_document_end_update(document_handle: *mut DivUiDocument) -> DivUiStatus {
    ffi(|| {
        let state = document(document_handle as usize)?;
        let depth = state.update_depth.get();
        if depth == 0 {
            return Err(ApiError::new(
                DivUiStatus::InvalidState,
                "end_update without begin_update",
            ));
        }
        state.update_depth.set(depth - 1);
        if depth == 1 {
            borrow_engine_mut(&state)?.update()?;
        }
        Ok(())
    })
}

// SAFETY CONTRACT: `document` is live and no update transaction is open.
#[no_mangle]
pub extern "C" fn divui_document_update(document_handle: *mut DivUiDocument) -> DivUiStatus {
    ffi(|| {
        let state = document(document_handle as usize)?;
        if state.update_depth.get() != 0 {
            return Err(ApiError::new(
                DivUiStatus::InvalidState,
                "cannot update during a transaction",
            ));
        }
        state
            .native
            .dispatch_pending_events()
            .map_err(native_app::native_error)?;
        borrow_engine_mut(&state)?.update()?;
        Ok(())
    })
}

// SAFETY CONTRACT: `document` is live and `out_update` is readable/writable
// and initialized with the v0.2 struct header.
#[no_mangle]
pub extern "C" fn divui_document_accessibility_update(
    document_handle: *mut DivUiDocument,
    out_update: *mut DivUiAccessibilityUpdate,
) -> DivUiStatus {
    ffi(|| {
        // SAFETY: only the initialized header is read before validation.
        let (struct_size, abi_version) = unsafe { versioned_output_header(out_update) }?;
        let state = document(document_handle as usize)?;
        let mut engine = borrow_engine_mut(&state)?;
        let update = engine.accessibility_update()?;
        let output = DivUiAccessibilityUpdate {
            struct_size,
            abi_version,
            generation: engine.dirty_generations().accessibility,
            updated_nodes: update.nodes.len(),
            focus_id: update.focus.0,
            full_tree: u8::from(update.tree.is_some()),
            reduced_motion: u8::from(engine.prefers_reduced_motion()),
            reserved: 0,
        };
        // SAFETY: the validated output is aligned and writable for this value.
        unsafe { ptr::write(out_update, output) };
        Ok(())
    })
}

// SAFETY CONTRACT: `document` is live and `reduced` is zero or one.
#[no_mangle]
pub extern "C" fn divui_document_set_reduced_motion(
    document_handle: *mut DivUiDocument,
    reduced: u8,
) -> DivUiStatus {
    ffi(|| {
        if reduced > 1 {
            return Err(invalid("reduced motion must be zero or one"));
        }
        let state = document(document_handle as usize)?;
        borrow_engine_mut(&state)?.set_prefers_reduced_motion(reduced != 0);
        Ok(())
    })
}

// SAFETY CONTRACT: `document` is live and `time_ms` is finite and non-negative.
#[no_mangle]
pub extern "C" fn divui_document_set_animation_time(
    document_handle: *mut DivUiDocument,
    time_ms: f64,
) -> DivUiStatus {
    ffi(|| {
        let state = document(document_handle as usize)?;
        borrow_engine_mut(&state)?.set_animation_time(time_ms)?;
        flush_animation_events(&state)
    })
}

// SAFETY CONTRACT: `document` is live and `out_animating` is writable.
#[no_mangle]
pub extern "C" fn divui_document_is_animating(
    document_handle: *mut DivUiDocument,
    out_animating: *mut u8,
) -> DivUiStatus {
    ffi(|| {
        if out_animating.is_null() {
            return Err(invalid("out_animating is null"));
        }
        let state = document(document_handle as usize)?;
        let animating = u8::from(borrow_engine(&state)?.is_animating());
        // SAFETY: output storage was checked for null and must be writable.
        unsafe { ptr::write(out_animating, animating) };
        Ok(())
    })
}

macro_rules! animation_command {
    ($name:ident, $method:ident) => {
        // SAFETY CONTRACT: `document` is live and the animation ID was created by it.
        #[no_mangle]
        pub extern "C" fn $name(
            document_handle: *mut DivUiDocument,
            animation_id: u64,
        ) -> DivUiStatus {
            ffi(|| {
                let state = document(document_handle as usize)?;
                borrow_engine_mut(&state)?.$method(AnimationId(animation_id))?;
                flush_animation_events(&state)
            })
        }
    };
}

animation_command!(divui_document_animation_pause, pause_animation);
animation_command!(divui_document_animation_play, play_animation);
animation_command!(divui_document_animation_finish, finish_animation);
animation_command!(divui_document_animation_cancel, cancel_animation);

// SAFETY CONTRACT: `document` and animation ID are live; time is finite.
#[no_mangle]
pub extern "C" fn divui_document_animation_seek(
    document_handle: *mut DivUiDocument,
    animation_id: u64,
    current_time_ms: f64,
) -> DivUiStatus {
    ffi(|| {
        let state = document(document_handle as usize)?;
        borrow_engine_mut(&state)?.seek_animation(AnimationId(animation_id), current_time_ms)?;
        flush_animation_events(&state)
    })
}

// SAFETY CONTRACT: `document` and animation ID are live; rate is finite/non-zero.
#[no_mangle]
pub extern "C" fn divui_document_animation_set_playback_rate(
    document_handle: *mut DivUiDocument,
    animation_id: u64,
    playback_rate: f64,
) -> DivUiStatus {
    ffi(|| {
        let state = document(document_handle as usize)?;
        borrow_engine_mut(&state)?
            .set_animation_playback_rate(AnimationId(animation_id), playback_rate)?;
        flush_animation_events(&state)
    })
}

// SAFETY CONTRACT: `document` and animation ID are live; `out_state` is a
// readable/writable versioned output structure.
#[no_mangle]
pub extern "C" fn divui_document_animation_get_state(
    document_handle: *mut DivUiDocument,
    animation_id: u64,
    out_state: *mut DivUiAnimationState,
) -> DivUiStatus {
    ffi(|| {
        // SAFETY: only the initialized header is read before validation.
        let (struct_size, abi_version) = unsafe { versioned_output_header(out_state) }?;
        let state = document(document_handle as usize)?;
        let animation = borrow_engine(&state)?.animation_state(AnimationId(animation_id))?;
        let output = DivUiAnimationState {
            struct_size,
            abi_version,
            animation_id: animation.id.0,
            current_time_ms: animation.current_time_ms,
            iteration: animation.iteration,
            property: animation.property as i32,
            play_state: match animation.play_state {
                PlayState::Running => 0,
                PlayState::Paused => 1,
            },
            phase: match animation.phase {
                AnimationPhase::Before => 0,
                AnimationPhase::Active => 1,
                AnimationPhase::After => 2,
            },
            finished: u8::from(animation.finished),
            reserved: [0; 3],
        };
        // SAFETY: the validated output is aligned and writable for this value.
        unsafe { ptr::write(out_state, output) };
        Ok(())
    })
}

// SAFETY CONTRACT: `document` is live and both outputs are writable. The
// caller initializes the event output's versioned struct header.
#[no_mangle]
pub extern "C" fn divui_document_take_animation_event(
    document_handle: *mut DivUiDocument,
    out_event: *mut DivUiAnimationEvent,
    out_has_event: *mut u8,
) -> DivUiStatus {
    ffi(|| {
        if out_event.is_null() || out_has_event.is_null() {
            return Err(invalid("animation event outputs are null"));
        }
        // SAFETY: only the initialized header is read before validation.
        let (struct_size, abi_version) = unsafe { versioned_output_header(out_event) }?;
        let state = document(document_handle as usize)?;
        let event = {
            let mut events = state.animation_events.try_borrow_mut().map_err(|_| {
                ApiError::new(DivUiStatus::Reentrant, "animation event queue is borrowed")
            })?;
            events.pop()
        };
        if let Some(event) = event {
            let output = DivUiAnimationEvent {
                struct_size,
                abi_version,
                animation_id: event.animation.0,
                kind: match event.kind {
                    AnimationEventKind::Start => 0,
                    AnimationEventKind::Iteration => 1,
                    AnimationEventKind::End => 2,
                    AnimationEventKind::Cancel => 3,
                },
                property: event.property as i32,
                elapsed_time_ms: event.elapsed_time_ms,
                iteration: event.iteration,
                target: element_address(&state, event.target)
                    .map(|address| address as *mut DivUiElement)
                    .unwrap_or(ptr::null_mut()),
            };
            // SAFETY: output storage was checked for null and must be writable.
            unsafe {
                ptr::write(out_event, output);
                ptr::write(out_has_event, 1);
            }
        } else {
            // SAFETY: output storage was checked for null and must be writable.
            unsafe { ptr::write(out_has_event, 0) };
        }
        Ok(())
    })
}

fn render_frame(document_handle: *mut DivUiDocument) -> Result<div_compositor::Frame, ApiError> {
    let state = document(document_handle as usize)?;
    if state.update_depth.get() != 0 {
        return Err(ApiError::new(
            DivUiStatus::InvalidState,
            "cannot render during a transaction",
        ));
    }
    let scene = borrow_engine_mut(&state)?.scene()?;
    Ok(SoftwareCompositor::default().render(&scene)?)
}

// SAFETY CONTRACT: `document` is live; `out_bitmap` is readable/writable and initialized.
#[no_mangle]
pub extern "C" fn divui_document_render_rgba(
    document_handle: *mut DivUiDocument,
    out_bitmap: *mut DivUiBitmap,
) -> DivUiStatus {
    ffi(|| {
        // SAFETY: the caller initializes the header and pixels field, and
        // supplies aligned, writable storage for the validated structure.
        let (struct_size, abi_version) = unsafe { versioned_output_header(out_bitmap) }?;
        let previous_pixels = unsafe { ptr::read(ptr::addr_of!((*out_bitmap).pixels)) };
        if !previous_pixels.is_null() {
            return Err(invalid(
                "out_bitmap.pixels must be null; destroy the previous buffer first",
            ));
        }
        let frame = render_frame(document_handle)?;
        let buffer = register(LocalHandle::Buffer(Rc::new(frame.pixels.into_vec())))?;
        let output = DivUiBitmap {
            struct_size,
            abi_version,
            width: frame.width,
            height: frame.height,
            stride: frame.stride,
            pixels: buffer as *mut DivUiBuffer,
        };
        // SAFETY: the validated output is aligned and writable for this value.
        unsafe { ptr::write(out_bitmap, output) };
        Ok(())
    })
}

// SAFETY CONTRACT: `document` is live and `out_buffer` is writable.
#[no_mangle]
pub extern "C" fn divui_document_render_png(
    document_handle: *mut DivUiDocument,
    out_buffer: *mut *mut DivUiBuffer,
) -> DivUiStatus {
    ffi(|| {
        if out_buffer.is_null() {
            return Err(invalid("out_buffer is null"));
        }
        let state = document(document_handle as usize)?;
        if state.update_depth.get() != 0 {
            return Err(ApiError::new(
                DivUiStatus::InvalidState,
                "cannot render during a transaction",
            ));
        }
        let scene = borrow_engine_mut(&state)?.scene()?;
        let png = SoftwareCompositor::default().render_png(&scene)?;
        write_handle(out_buffer, LocalHandle::Buffer(Rc::new(png)))
    })
}

// SAFETY CONTRACT: `document` is live and `out_element` is writable.
#[no_mangle]
pub extern "C" fn divui_element_create(
    document_handle: *mut DivUiDocument,
    tag: i32,
    out_element: *mut *mut DivUiElement,
) -> DivUiStatus {
    ffi(|| {
        if out_element.is_null() {
            return Err(invalid("out_element is null"));
        }
        // A document has one `html` and one `body`, which
        // `divui_document_element` and `divui_document_root` return; layout
        // and paint would take another for the document's own.
        if matches!(tag, 37 | 38) {
            return Err(invalid(
                "a document's html and body elements cannot be created",
            ));
        }
        let state = document(document_handle as usize)?;
        let node = {
            let mut engine = borrow_engine_mut(&state)?;
            if tag == 39 {
                engine.create_svg_foreign_object()?
            } else {
                engine.create_native_element(element_tag(tag)?)?
            }
        };
        write_element_handle(out_element, &state, node)
    })
}

// SAFETY CONTRACT: source is a live owning-thread handle and out_clone points
// to writable storage for one owned element handle. No callback borrows survive.
#[no_mangle]
pub extern "C" fn divui_element_clone_subtree_v1(
    source: *mut DivUiElement,
    out_clone: *mut *mut DivUiElement,
) -> DivUiStatus {
    ffi(|| {
        if out_clone.is_null() {
            return Err(invalid("out_clone is null"));
        }
        let source = element(source as usize)?;
        let state = element_document(&source)?;
        state
            .native
            .validate_clone_for_native_facade(source.node)
            .map_err(native_app::native_error)?;
        let node = borrow_engine_mut(&state)?.clone_subtree(source.node)?;
        write_element_handle(out_clone, &state, node)
    })
}

// SAFETY CONTRACT: `document` is live, `text` is readable, and `out_text` is writable.
#[no_mangle]
pub extern "C" fn divui_text_create(
    document_handle: *mut DivUiDocument,
    text: DivUiUtf8,
    out_text: *mut *mut DivUiElement,
) -> DivUiStatus {
    ffi(|| {
        if out_text.is_null() {
            return Err(invalid("out_text is null"));
        }
        let state = document(document_handle as usize)?;
        let text = utf8(text, "text")?;
        let node = borrow_engine_mut(&state)?.create_text(text)?;
        write_element_handle(out_text, &state, node)
    })
}

// SAFETY CONTRACT: `element` is a live element handle owned by this thread.
// Destroying the handle does not remove its retained node.
#[no_mangle]
pub extern "C" fn divui_element_destroy(element_handle: *mut DivUiElement) -> DivUiStatus {
    ffi(|| {
        let element = element(element_handle as usize)?;
        if let Some(state) = element.document.upgrade() {
            let mut listeners = state
                .listeners
                .try_borrow_mut()
                .map_err(|_| ApiError::new(DivUiStatus::Reentrant, "listener list is borrowed"))?;
            let mut handles = state.element_handles.try_borrow_mut().map_err(|_| {
                ApiError::new(DivUiStatus::Reentrant, "element handle map is borrowed")
            })?;
            let mut native_ids = Vec::new();
            native_ids.try_reserve(listeners.len()).map_err(|_| {
                ApiError::new(
                    DivUiStatus::OutOfMemory,
                    "listener removal allocation failed",
                )
            })?;
            native_ids.extend(
                listeners
                    .iter()
                    .filter(|record| record.element_address == element_handle as usize)
                    .map(|record| record.native_registration_id),
            );
            let mut removed_native = None;
            registry::destroy_with_commit(element_handle as usize, HandleKind::Element, |_| {
                // Extract callback owners without dropping arbitrary captures
                // while the native/C lists, alias map or registries are borrowed.
                removed_native = Some(
                    state
                        .native
                        .take_foreign_listeners_for_native_facade(&native_ids)
                        .map_err(native_app::native_error)?,
                );
                listeners.retain(|record| record.element_address != element_handle as usize);
                if let Some(addresses) = handles.get_mut(&element.node) {
                    addresses.retain(|address| *address != element_handle as usize);
                    if addresses.is_empty() {
                        handles.remove(&element.node);
                    }
                }
                Ok(())
            })?;
            drop(handles);
            drop(listeners);
            drop(removed_native);
        } else {
            destroy(element_handle as usize, HandleKind::Element)?;
        }
        Ok(())
    })
}

// SAFETY CONTRACT: both handles are live and owned by this thread.
#[no_mangle]
pub extern "C" fn divui_element_append_child(
    parent: *mut DivUiElement,
    child: *mut DivUiElement,
) -> DivUiStatus {
    ffi(|| {
        let parent = element(parent as usize)?;
        let child = element(child as usize)?;
        let state = same_document(&parent, &child)?;
        state
            .native
            .append_child_for_native_facade(parent.node, child.node)
            .map_err(native_app::native_error)?;
        Ok(())
    })
}

// SAFETY CONTRACT: all handles are live and owned by this thread.
#[no_mangle]
pub extern "C" fn divui_element_insert_before(
    parent: *mut DivUiElement,
    child: *mut DivUiElement,
    before: *mut DivUiElement,
) -> DivUiStatus {
    ffi(|| {
        let parent = element(parent as usize)?;
        let child = element(child as usize)?;
        let before = element(before as usize)?;
        let state = same_document(&parent, &child)?;
        if !Rc::ptr_eq(&state, &element_document(&before)?) {
            return Err(ApiError::new(
                DivUiStatus::WrongDocument,
                "elements belong to different documents",
            ));
        }
        state
            .native
            .insert_before_for_native_facade(parent.node, child.node, before.node)
            .map_err(native_app::native_error)?;
        Ok(())
    })
}

// SAFETY CONTRACT: `element` is a live element handle owned by this thread.
#[no_mangle]
pub extern "C" fn divui_element_remove(element_handle: *mut DivUiElement) -> DivUiStatus {
    ffi(|| {
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        state
            .native
            .validate_removal_for_native_facade(element.node)
            .map_err(native_app::native_error)?;
        let result = borrow_engine_mut(&state)?.remove(element.node);
        Ok(result?)
    })
}

// SAFETY CONTRACT: `element` is a live node handle owned by this thread.
// The retained node and handle remain valid for later reattachment.
#[no_mangle]
pub extern "C" fn divui_element_detach(element_handle: *mut DivUiElement) -> DivUiStatus {
    ffi(|| {
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        state
            .native
            .detach_for_native_facade(element.node)
            .map_err(native_app::native_error)
    })
}

// SAFETY CONTRACT: `element` is a live element handle owned by this thread.
#[no_mangle]
pub extern "C" fn divui_element_remove_all_children(
    element_handle: *mut DivUiElement,
) -> DivUiStatus {
    ffi(|| {
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        state
            .native
            .validate_children_removal_for_native_facade(element.node)
            .map_err(native_app::native_error)?;
        let result = borrow_engine_mut(&state)?.remove_children(element.node);
        Ok(result?)
    })
}

// SAFETY CONTRACT: `element` is live and `text` is readable for its length.
#[no_mangle]
pub extern "C" fn divui_element_set_text(
    element_handle: *mut DivUiElement,
    text: DivUiUtf8,
) -> DivUiStatus {
    ffi(|| {
        let text = utf8(text, "text")?;
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        state
            .native
            .validate_text_replacement_for_native_facade(element.node)
            .map_err(native_app::native_error)?;
        let result = borrow_engine_mut(&state)?.set_text_content(element.node, text);
        Ok(result?)
    })
}

// SAFETY CONTRACT: `element` is live; name and value slices are readable.
#[no_mangle]
pub extern "C" fn divui_element_set_attribute(
    element_handle: *mut DivUiElement,
    name: DivUiUtf8,
    value: DivUiUtf8,
) -> DivUiStatus {
    ffi(|| {
        let name = utf8(name, "attribute name")?;
        if name.is_empty() {
            return Err(invalid("attribute name is empty"));
        }
        let value = utf8(value, "attribute value")?;
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        state
            .native
            .set_attribute_for_native_facade(element.node, &name, &value)
            .map_err(native_app::native_error)
    })
}

// SAFETY CONTRACT: name is readable UTF-8 and out_value is writable pointer
// storage. A present attribute returns one owned buffer, including an empty
// attribute. The caller destroys that buffer; absent attributes return null.
#[no_mangle]
pub extern "C" fn divui_element_get_attribute_v1(
    element_handle: *mut DivUiElement,
    name: DivUiUtf8,
    out_value: *mut *mut DivUiBuffer,
) -> DivUiStatus {
    ffi(|| {
        if out_value.is_null() {
            return Err(invalid("attribute output is null"));
        }
        let name = utf8(name, "attribute name")?;
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        let value = borrow_engine(&state)?
            .attribute(element.node, &name)?
            .map(|text| text.as_bytes().to_vec());
        let buffer = if let Some(value) = value {
            register(LocalHandle::Buffer(Rc::new(value)))? as *mut DivUiBuffer
        } else {
            ptr::null_mut()
        };
        // SAFETY: validated output storage. All fallible work precedes the
        // ownership transfer, and errors do not modify out_value.
        unsafe { ptr::write(out_value, buffer) };
        Ok(())
    })
}

// SAFETY CONTRACT: `element` is live and the name slice is readable.
#[no_mangle]
pub extern "C" fn divui_element_remove_attribute(
    element_handle: *mut DivUiElement,
    name: DivUiUtf8,
) -> DivUiStatus {
    ffi(|| {
        let name = utf8(name, "attribute name")?;
        if name.is_empty() {
            return Err(invalid("attribute name is empty"));
        }
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        state
            .native
            .remove_attribute_for_native_facade(element.node, &name)
            .map(|_| ())
            .map_err(native_app::native_error)
    })
}

// SAFETY CONTRACT: `element` is live and `value` points to a readable tagged value.
#[no_mangle]
pub extern "C" fn divui_element_set_property(
    element_handle: *mut DivUiElement,
    property: i32,
    value: *const DivUiStyleValue,
) -> DivUiStatus {
    ffi(|| {
        let property = property_from_raw(property)
            .ok_or_else(|| invalid("unknown style property identifier"))?;
        if value.is_null() {
            return Err(invalid("style value is null"));
        }
        // SAFETY: the caller guarantees one readable `DivUiStyleValue`.
        let value = value::style_value(property, unsafe { &*value })?;
        with_element_mut(element_handle as usize, |engine, node| {
            engine.set_property(node, property, value)
        })
    })
}

// SAFETY CONTRACT: `element` is live and `out_removed` is writable for one byte.
#[no_mangle]
pub extern "C" fn divui_element_remove_property(
    element_handle: *mut DivUiElement,
    property: i32,
    out_removed: *mut u8,
) -> DivUiStatus {
    ffi(|| {
        if out_removed.is_null() {
            return Err(invalid("out_removed is null"));
        }
        let property = property_from_raw(property)
            .ok_or_else(|| invalid("unknown style property identifier"))?;
        let removed = with_element_mut(element_handle as usize, |engine, node| {
            engine.remove_property(node, property)
        })?;
        // The shared helper releases its Engine borrow before output publication.
        // SAFETY: the caller guarantees writable storage for one output byte.
        unsafe { ptr::write(out_removed, u8::from(removed)) };
        Ok(())
    })
}

// SAFETY CONTRACT: `element` is live; keyframes, options, optional timeline,
// and output storage remain readable/writable for the duration of this call.
#[no_mangle]
pub extern "C" fn divui_element_animate(
    element_handle: *mut DivUiElement,
    property: i32,
    keyframes: *const DivUiKeyframe,
    keyframe_count: usize,
    options: *const DivUiAnimationOptions,
    timeline: *const DivUiAnimationTimeline,
    out_animation_id: *mut u64,
) -> DivUiStatus {
    ffi(|| {
        if out_animation_id.is_null() {
            return Err(invalid("animation ID output is null"));
        }
        let property = property_from_raw(property)
            .ok_or_else(|| invalid("unknown style property identifier"))?;
        let raw_keyframes = copy_array(keyframes, keyframe_count, "keyframe")?;
        let mut typed_keyframes = Vec::new();
        typed_keyframes
            .try_reserve_exact(raw_keyframes.len())
            .map_err(|_| ApiError::new(DivUiStatus::OutOfMemory, "keyframe allocation failed"))?;
        for keyframe in raw_keyframes {
            if keyframe.reserved != 0 || keyframe.has_easing > 1 || !keyframe.offset.is_finite() {
                return Err(invalid("keyframe contains invalid or reserved values"));
            }
            typed_keyframes.push(Keyframe {
                offset: keyframe.offset,
                value: value::style_value(property, &keyframe.value)?,
                easing: if keyframe.has_easing == 1 {
                    Some(animation_easing(keyframe.easing)?)
                } else {
                    None
                },
            });
        }
        let keyframes = Keyframes::new(typed_keyframes).map_err(animation_error)?;
        let keyframes = PropertyKeyframes::typed(property, keyframes).map_err(animation_error)?;
        let options = animation_options(options)?;
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        let timeline = animation_timeline(&state, timeline)?;
        let id = borrow_engine_mut(&state)?.animate(element.node, keyframes, options, timeline)?;
        // SAFETY: output storage was checked for null and must be writable.
        unsafe { ptr::write(out_animation_id, id.0) };
        flush_animation_events(&state)
    })
}

// SAFETY CONTRACT: `element` is live; target, options, and output storage
// remain readable/writable for the duration of this call.
#[no_mangle]
pub extern "C" fn divui_element_transition(
    element_handle: *mut DivUiElement,
    property: i32,
    target: *const DivUiStyleValue,
    options: *const DivUiAnimationOptions,
    out_animation_id: *mut u64,
) -> DivUiStatus {
    ffi(|| {
        if target.is_null() || out_animation_id.is_null() {
            return Err(invalid("transition target or animation ID output is null"));
        }
        let property = property_from_raw(property)
            .ok_or_else(|| invalid("unknown style property identifier"))?;
        // SAFETY: the caller guarantees one readable tagged value.
        let target = value::style_value(property, unsafe { &*target })?;
        let options = animation_options(options)?;
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        let id = borrow_engine_mut(&state)?.transition(element.node, property, target, options)?;
        // SAFETY: output storage was checked for null and must be writable.
        unsafe { ptr::write(out_animation_id, id.0) };
        flush_animation_events(&state)
    })
}

// SAFETY CONTRACT: `element` is live and `out_rect` is writable.
#[no_mangle]
pub extern "C" fn divui_element_get_bounds(
    element_handle: *mut DivUiElement,
    out_rect: *mut DivUiRect,
) -> DivUiStatus {
    ffi(|| {
        if out_rect.is_null() {
            return Err(invalid("out_rect is null"));
        }
        let source = element(element_handle as usize)?;
        let state = element_document(&source)?;
        let bounds = borrow_engine_mut(&state)?
            .bounds(source.node)?
            .ok_or_else(|| ApiError::new(DivUiStatus::InvalidState, "element has no layout box"))?;
        // SAFETY: the caller guarantees writable storage for one `DivUiRect`.
        unsafe {
            ptr::write(
                out_rect,
                DivUiRect {
                    x: bounds.x,
                    y: bounds.y,
                    width: bounds.width,
                    height: bounds.height,
                },
            )
        };
        Ok(())
    })
}

// SAFETY CONTRACT: `element` is live. `out_count` is writable. When copying,
// `rects` is writable for `capacity` rectangles and does not overlap outputs.
#[no_mangle]
pub extern "C" fn divui_element_get_client_rects_v1(
    element_handle: *mut DivUiElement,
    rects: *mut DivUiRect,
    capacity: usize,
    out_count: *mut usize,
) -> DivUiStatus {
    ffi(|| {
        if out_count.is_null() {
            return Err(invalid("rectangle count output is null"));
        }
        let source = element(element_handle as usize)?;
        let state = element_document(&source)?;
        let owned: Vec<_> = borrow_engine_mut(&state)?
            .client_rects(source.node)?
            .into_iter()
            .map(|rect| DivUiRect {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
            })
            .collect();
        copy_array_to_c(&owned, rects, capacity, out_count, "client rectangles")
    })
}

// SAFETY CONTRACT: `out_metrics` has a readable initialized version header and,
// when its declared size is sufficient, writable storage for the complete
// structure. `out_has_metrics` is writable, nonoverlapping byte storage.
// Both outputs are unchanged on error; a missing layout box returns zero sizes.
#[no_mangle]
pub extern "C" fn divui_element_get_scroll_metrics_v1(
    element_handle: *mut DivUiElement,
    out_metrics: *mut DivUiScrollMetricsV1,
    out_has_metrics: *mut u8,
) -> DivUiStatus {
    ffi(|| {
        if out_metrics.is_null() || out_has_metrics.is_null() {
            return Err(invalid("scroll metrics output is null"));
        }
        // Read the prefix before borrowing the full versioned structure. A
        // caller with an older, shorter allocation can be rejected safely.
        let struct_size = unsafe { ptr::read(out_metrics.cast::<u32>()) };
        if struct_size < 2 * size_of::<u32>() as u32 {
            return Err(invalid("scroll metrics header is too small"));
        }
        let abi_version = unsafe { ptr::read(out_metrics.cast::<u32>().add(1)) };
        check_header(struct_size, abi_version, size_of::<DivUiScrollMetricsV1>())?;
        let source = element(element_handle as usize)?;
        let state = element_document(&source)?;
        let node = scroll_node(&state, source.node)?;
        let metrics = borrow_engine_mut(&state)?.scroll_metrics(node)?;
        let output = DivUiScrollMetricsV1 {
            struct_size,
            abi_version,
            client_width: metrics.map_or(0.0, |value| value.client_width),
            client_height: metrics.map_or(0.0, |value| value.client_height),
            scroll_width: metrics.map_or(0.0, |value| value.scroll_width),
            scroll_height: metrics.map_or(0.0, |value| value.scroll_height),
        };
        // SAFETY: both outputs were validated above and the C contract requires
        // writable, properly aligned and nonoverlapping caller storage.
        unsafe {
            ptr::write(out_metrics, output);
            ptr::write(out_has_metrics, u8::from(metrics.is_some()));
        }
        Ok(())
    })
}

// SAFETY CONTRACT: `element` is live; offsets must be finite.
#[no_mangle]
pub extern "C" fn divui_element_scroll_to(
    element_handle: *mut DivUiElement,
    x: f64,
    y: f64,
) -> DivUiStatus {
    ffi(|| {
        let source = element(element_handle as usize)?;
        let state = element_document(&source)?;
        let node = scroll_node(&state, source.node)?;
        let result = borrow_engine_mut(&state)?.scroll_to(node, x, y);
        Ok(result?)
    })
}

fn scroll_into_view_options(
    block: u32,
    inline: u32,
    container: u32,
) -> Result<div_engine::ScrollIntoViewOptions, ApiError> {
    use div_engine::{ScrollAlignment, ScrollIntoViewContainer, ScrollIntoViewOptions};
    let alignment = |value| match value {
        0 => Ok(ScrollAlignment::Start),
        1 => Ok(ScrollAlignment::Center),
        2 => Ok(ScrollAlignment::End),
        3 => Ok(ScrollAlignment::Nearest),
        _ => Err(invalid("invalid scroll alignment")),
    };
    Ok(ScrollIntoViewOptions {
        block: alignment(block)?,
        inline: alignment(inline)?,
        container: match container {
            0 => ScrollIntoViewContainer::All,
            1 => ScrollIntoViewContainer::Nearest,
            _ => return Err(invalid("invalid scroll container selection")),
        },
    })
}

// SAFETY CONTRACT: `element_handle` is a live element handle. All options are
// validated before borrowing the shared Engine; panics remain contained.
#[no_mangle]
pub extern "C" fn divui_element_scroll_into_view_v1(
    element_handle: *mut DivUiElement,
    block: u32,
    inline: u32,
    container: u32,
) -> DivUiStatus {
    ffi(|| {
        let options = scroll_into_view_options(block, inline, container)?;
        with_element_mut(element_handle as usize, |engine, node| {
            engine.scroll_into_view(node, options)
        })
    })
}

// SAFETY CONTRACT: `element_handle` is live. Duration is finite/non-negative.
// No callback is invoked while the Engine/platform state is borrowed.
#[no_mangle]
pub extern "C" fn divui_element_smooth_scroll_into_view_v1(
    element_handle: *mut DivUiElement,
    block: u32,
    inline: u32,
    container: u32,
    duration_ms: f64,
) -> DivUiStatus {
    ffi(|| {
        let options = scroll_into_view_options(block, inline, container)?;
        if !duration_ms.is_finite() || duration_ms < 0.0 {
            return Err(invalid("scroll duration must be finite and non-negative"));
        }
        with_element_mut(element_handle as usize, |engine, node| {
            engine
                .smooth_scroll_into_view(node, options, duration_ms)
                .map(|_| ())
        })
    })
}

// SAFETY CONTRACT: `element` is live and both output pointers are writable.
#[no_mangle]
pub extern "C" fn divui_element_get_scroll_offset(
    element_handle: *mut DivUiElement,
    out_x: *mut f64,
    out_y: *mut f64,
) -> DivUiStatus {
    ffi(|| {
        if out_x.is_null() || out_y.is_null() {
            return Err(invalid("scroll output pointer is null"));
        }
        let source = element(element_handle as usize)?;
        let state = element_document(&source)?;
        let node = scroll_node(&state, source.node)?;
        let (x, y) = {
            let mut engine = borrow_engine_mut(&state)?;
            engine.update()?;
            engine.scroll_offset(node)?
        };
        // SAFETY: both pointers are caller-provided writable `double` slots.
        unsafe {
            ptr::write(out_x, x);
            ptr::write(out_y, y);
        }
        Ok(())
    })
}

// SAFETY CONTRACT: `element` is a live element handle owned by this thread.
// Listener user_data stays live through synchronous callbacks. Callbacks run
// after engine and facade borrows have been released and may mutate the document.
#[no_mangle]
pub extern "C" fn divui_element_focus(element_handle: *mut DivUiElement) -> DivUiStatus {
    ffi(|| {
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        state
            .native
            .focus_element_for_native_facade(element.node)
            .map_err(native_app::native_error)
    })
}

// SAFETY CONTRACT: `element` is a live element handle owned by this thread.
#[no_mangle]
pub extern "C" fn divui_element_blur(element_handle: *mut DivUiElement) -> DivUiStatus {
    ffi(|| {
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        state
            .native
            .blur_element_for_native_facade(element.node)
            .map_err(native_app::native_error)
    })
}

// SAFETY CONTRACT: `element` is a live element handle owned by this thread.
#[no_mangle]
pub extern "C" fn divui_element_set_pointer_capture(
    element_handle: *mut DivUiElement,
    pointer_id: u32,
) -> DivUiStatus {
    ffi(|| {
        with_element_mut(element_handle as usize, |engine, node| {
            engine.set_pointer_capture(pointer_id as u64, node)
        })
    })
}

// SAFETY CONTRACT: `element` is a live element handle owned by this thread.
#[no_mangle]
pub extern "C" fn divui_element_release_pointer_capture(
    element_handle: *mut DivUiElement,
    pointer_id: u32,
) -> DivUiStatus {
    ffi(|| {
        with_element_mut(element_handle as usize, |engine, node| {
            engine.release_pointer_capture(pointer_id as u64, node)
        })
    })
}

// SAFETY CONTRACT: `element` is live, callback is callable for the listener
// lifetime, user_data obeys application ownership, and `out_listener` is writable.
#[no_mangle]
pub extern "C" fn divui_element_add_event_listener(
    element_handle: *mut DivUiElement,
    event_type: i32,
    capture: u8,
    callback: Option<DivUiEventCallback>,
    user_data: *mut c_void,
    out_listener: *mut *mut DivUiListener,
) -> DivUiStatus {
    ffi(|| {
        if out_listener.is_null() {
            return Err(invalid("out_listener is null"));
        }
        if event_type <= 0 || !valid_event_type(event_type as u32) {
            return Err(invalid("unknown event type"));
        }
        if capture > 1 {
            return Err(invalid("capture must be zero or one"));
        }
        let callback = callback.ok_or_else(|| invalid("event callback is null"))?;
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        borrow_engine(&state)?.element_tag(element.node)?;
        let id = state.next_listener.get();
        let next_id = id
            .checked_add(1)
            .ok_or_else(|| ApiError::new(DivUiStatus::InvalidState, "listener ID overflow"))?;
        let mut listeners = state
            .listeners
            .try_borrow_mut()
            .map_err(|_| ApiError::new(DivUiStatus::Reentrant, "listener list is borrowed"))?;
        listeners.try_reserve(1).map_err(|_| {
            ApiError::new(DivUiStatus::OutOfMemory, "listener list allocation failed")
        })?;
        let weak = Rc::downgrade(&state);
        let handler = Rc::new(move |node, target, event: &div::Event, capture| {
            if let Some(state) = weak.upgrade() {
                native_app::dispatch_native_listener(&state, id, node, target, event, capture)
                    .map_err(native_app::callback_error)?;
            }
            Ok(())
        });
        let event_name = native_app::native_event_name(event_type as u32)
            .ok_or_else(|| invalid("unknown event type"))?;
        let token = registry::register_with_commit(
            LocalHandle::Listener(ListenerRef {
                document: Rc::downgrade(&state),
                id,
            }),
            |_| {
                let native_registration_id = state
                    .native
                    .add_foreign_listener_for_native_facade(
                        element.node,
                        event_name,
                        capture != 0,
                        handler,
                    )
                    .map_err(native_app::native_error)?;
                listeners.push(ListenerRecord {
                    id,
                    native_registration_id,
                    node: element.node,
                    event_type: event_type as u32,
                    capture: capture != 0,
                    callback,
                    user_data,
                    element_address: element_handle as usize,
                });
                state.next_listener.set(next_id);
                Ok(())
            },
        )?;
        // SAFETY: all fallible work is complete; caller supplied pointer storage.
        unsafe { ptr::write(out_listener, token as *mut DivUiListener) };
        Ok(())
    })
}

// SAFETY CONTRACT: `listener` is a live listener handle owned by this thread.
#[no_mangle]
pub extern "C" fn divui_listener_destroy(listener: *mut DivUiListener) -> DivUiStatus {
    ffi(|| {
        let value = match get(listener as usize, HandleKind::Listener)? {
            LocalHandle::Listener(value) => value,
            _ => unreachable!("kind checked by registry"),
        };
        if let Some(state) = value.document.upgrade() {
            let mut listeners = state
                .listeners
                .try_borrow_mut()
                .map_err(|_| ApiError::new(DivUiStatus::Reentrant, "listener list is borrowed"))?;
            let mut removed_native = None;
            registry::destroy_with_commit(listener as usize, HandleKind::Listener, |_| {
                if let Some(record) = listeners.iter().find(|record| record.id == value.id) {
                    removed_native = Some(
                        state
                            .native
                            .take_foreign_listeners_for_native_facade(&[
                                record.native_registration_id
                            ])
                            .map_err(native_app::native_error)?,
                    );
                }
                listeners.retain(|record| record.id != value.id);
                Ok(())
            })?;
            drop(listeners);
            drop(removed_native);
        } else {
            destroy(listener as usize, HandleKind::Listener)?;
        }
        Ok(())
    })
}

fn invoke_event_listener(
    state: &DocumentState,
    id: u64,
    node: NodeHandle,
    capture: Option<bool>,
    cancelable: bool,
    event: &mut DivUiEvent,
) -> Result<(), ApiError> {
    if event.flags & DIVUI_EVENT_FLAG_IMMEDIATE_PROPAGATION_STOPPED != 0 {
        return Ok(());
    }
    let listener = state
        .listeners
        .try_borrow()
        .map_err(|_| ApiError::new(DivUiStatus::Reentrant, "listener list is borrowed"))?
        .iter()
        .find(|listener| {
            listener.id == id
                && listener.node == node
                && listener.event_type == event.event_type
                && capture.is_none_or(|capture| listener.capture == capture)
        })
        .cloned();
    if let Some(listener) = listener {
        let event_name = native_app::native_event_name(listener.event_type)
            .ok_or_else(|| invalid("listener has unknown event type"))?;
        if !state
            .native
            .is_foreign_listener_registered_for_native_facade(
                listener.native_registration_id,
                listener.node,
                event_name,
                listener.capture,
            )
            .map_err(native_app::native_error)?
        {
            return Ok(());
        }
        event.current_target = listener.element_address as *mut DivUiElement;
        // SAFETY: listener registration requires the callback to remain
        // callable and user_data to remain valid through this active call, even
        // when the callback destroys its own listener. Removed later IDs are
        // looked up again and skipped; readded listeners have new identities.
        // No engine or listener-list borrow is held, so reentrant API calls are
        // explicitly permitted. The event pointer lives through the call.
        unsafe { (listener.callback)(event, listener.user_data) };
        if !cancelable {
            event.flags &= !DIVUI_EVENT_FLAG_DEFAULT_PREVENTED;
        }
        if event.flags & DIVUI_EVENT_FLAG_IMMEDIATE_PROPAGATION_STOPPED != 0 {
            event.flags |= DIVUI_EVENT_FLAG_PROPAGATION_STOPPED;
        }
    }
    Ok(())
}

fn validate_event(event: &DivUiEvent) -> Result<(), ApiError> {
    check_header(
        event.struct_size,
        event.abi_version,
        size_of::<DivUiEvent>(),
    )?;
    if !valid_event_type(event.event_type) {
        return Err(invalid("unknown event type"));
    }
    if event.flags
        & !(DIVUI_EVENT_FLAG_DEFAULT_PREVENTED
            | DIVUI_EVENT_FLAG_PROPAGATION_STOPPED
            | DIVUI_EVENT_FLAG_IMMEDIATE_PROPAGATION_STOPPED)
        != 0
        || event.modifiers & !0x1f != 0
    {
        return Err(invalid("event contains unknown flag bits"));
    }
    utf8(event.text, "event text")?;
    if !event.x.is_finite()
        || !event.y.is_finite()
        || !event.delta_x.is_finite()
        || !event.delta_y.is_finite()
    {
        return Err(invalid("event coordinates and deltas must be finite"));
    }
    Ok(())
}

// Validate a declared prefix before borrowing the complete current layout.
// SAFETY: event is nonnull; its prefix is aligned/readable as u32 fields. A size
// field is readable even when the descriptor declares an undersized header.
unsafe fn validate_event_header(event: *const DivUiEvent) -> Result<(), ApiError> {
    let struct_size = unsafe { ptr::read(event.cast::<u32>()) };
    if struct_size < 2 * size_of::<u32>() as u32 {
        return Err(invalid("event header is too small"));
    }
    let abi_version = unsafe { ptr::read(event.cast::<u32>().add(1)) };
    check_header(struct_size, abi_version, size_of::<DivUiEvent>())
}

fn synthesized_event(event_type: u32, text: DivUiUtf8) -> DivUiEvent {
    DivUiEvent {
        struct_size: size_of::<DivUiEvent>() as u32,
        abi_version: DIVUI_ABI_VERSION,
        event_type,
        phase: 0,
        flags: 0,
        modifiers: 0,
        timestamp_ns: 0,
        x: 0.0,
        y: 0.0,
        delta_x: 0.0,
        delta_y: 0.0,
        key_code: 0,
        pointer_id: 0,
        text,
        target: ptr::null_mut(),
        current_target: ptr::null_mut(),
    }
}

fn dispatch_event_to(
    state: &Rc<DocumentState>,
    target: NodeHandle,
    target_address: usize,
    event: &mut DivUiEvent,
    apply_default: bool,
) -> Result<(), ApiError> {
    let public_target = borrow_engine(state)?.public_event_target(target);
    let public_target_address = if public_target == target {
        target_address
    } else {
        element_address_or_null(state, public_target)?
    };
    if apply_default && event.event_type == 4 {
        let mut native = div::Event::click_for_native_facade(event.timestamp_ns);
        native.mouse_x = event.x;
        native.mouse_y = event.y;
        native.delta_x = event.delta_x;
        native.delta_y = event.delta_y;
        native.key_code = event.key_code;
        native.key_text = utf8(event.text, "event text")?;
        native.modifiers = event.modifiers as i32;
        native.pointer_id = u64::from(event.pointer_id);
        let _raw_scope = native_app::RawEventScope::new(state, &native, public_target_address)?;
        state
            .native
            .dispatch_click_for_native_facade(target, &native)
            .map_err(native_app::native_error)?;
        event.flags = 0;
        if native.default_prevented() {
            event.flags |= DIVUI_EVENT_FLAG_DEFAULT_PREVENTED;
        }
        if native.completed_propagation_stopped_for_native_facade() {
            event.flags |= DIVUI_EVENT_FLAG_PROPAGATION_STOPPED;
        }
        if native.completed_immediate_propagation_stopped_for_native_facade() {
            event.flags |= DIVUI_EVENT_FLAG_IMMEDIATE_PROPAGATION_STOPPED;
        }
        event.target = public_target_address as *mut DivUiElement;
        event.current_target = ptr::null_mut();
        event.phase = 2;
        return Ok(());
    }
    if matches!(event.event_type, 25 | 26 | 27 | 28) {
        // Explicit notifications have no focus default action. Share the Rust
        // route so native listeners and versioned metadata see the same event.
        // The ordinary focus/blur branch below still performs a real transfer.
        let native = if matches!(event.event_type, 25 | 26) {
            state
                .native
                .dispatch_focus_notification_for_native_facade(target, event.event_type == 25)
        } else {
            state
                .native
                .dispatch_selection_notification_for_native_facade(target, event.event_type == 27)
        }
        .map_err(native_app::native_error)?;
        event.flags = 0;
        if native.completed_propagation_stopped_for_native_facade() {
            event.flags |= DIVUI_EVENT_FLAG_PROPAGATION_STOPPED;
        }
        if native.completed_immediate_propagation_stopped_for_native_facade() {
            event.flags |= DIVUI_EVENT_FLAG_IMMEDIATE_PROPAGATION_STOPPED;
        }
        event.target = public_target_address as *mut DivUiElement;
        event.current_target = ptr::null_mut();
        event.phase = 2;
        return Ok(());
    }
    if apply_default && matches!(event.event_type, 12 | 13) {
        utf8(event.text, "event text")?;
        event.flags &= !(DIVUI_EVENT_FLAG_DEFAULT_PREVENTED
            | DIVUI_EVENT_FLAG_PROPAGATION_STOPPED
            | DIVUI_EVENT_FLAG_IMMEDIATE_PROPAGATION_STOPPED);
        event.target = public_target_address as *mut DivUiElement;
        event.current_target = ptr::null_mut();
        event.phase = 2;
        return if event.event_type == 12 {
            state
                .native
                .focus_accessibility_element_for_native_facade(target)
        } else {
            state.native.blur_element_for_native_facade(target)
        }
        .map_err(native_app::native_error);
    }
    let event_name = native_app::native_event_name(event.event_type)
        .ok_or_else(|| invalid("unknown event type"))?;
    let mut native = div::Event::native(event_name, event.timestamp_ns);
    native.mouse_x = event.x;
    native.mouse_y = event.y;
    native.delta_x = event.delta_x;
    native.delta_y = event.delta_y;
    native.key_code = event.key_code;
    native.key_text = utf8(event.text, "event text")?;
    native.modifiers = event.modifiers as i32;
    native.pointer_id = u64::from(event.pointer_id);
    // The existing C descriptor has no button field; its pointer source is
    // the framework's primary button, as in the explicit click adapter.
    if matches!(event.event_type, 1 | 2 | 3 | 14 | 15 | 24) {
        native.mouse_button = div::MouseButton::Main as i32;
    }
    let _raw_scope = native_app::RawEventScope::new(state, &native, public_target_address)?;
    let result = state
        .native
        .dispatch_raw_event_for_native_facade(target, &native, apply_default)
        .map_err(native_app::native_error);
    // Preserve the legacy C result fields without walking the event route a
    // second time. Callback scopes and Rust current_target have already ended.
    event.flags = 0;
    if native.default_prevented() {
        event.flags |= DIVUI_EVENT_FLAG_DEFAULT_PREVENTED;
    }
    if native.completed_propagation_stopped_for_native_facade() {
        event.flags |= DIVUI_EVENT_FLAG_PROPAGATION_STOPPED;
    }
    if native.completed_immediate_propagation_stopped_for_native_facade() {
        event.flags |= DIVUI_EVENT_FLAG_IMMEDIATE_PROPAGATION_STOPPED;
    }
    event.target = public_target_address as *mut DivUiElement;
    event.current_target = ptr::null_mut();
    event.phase = match native.last_dispatch_phase_for_native_facade() {
        Some(div::EventPhase::Capture) => 1,
        Some(div::EventPhase::Target) => 2,
        Some(div::EventPhase::Bubble) => 3,
        None => 0,
    };
    result
}

// SAFETY CONTRACT: document and target are live same-document handles; `event`
// is readable/writable for its declared size through all synchronous callbacks.
#[no_mangle]
pub extern "C" fn divui_document_dispatch_event(
    document_handle: *mut DivUiDocument,
    target_handle: *mut DivUiElement,
    event: *mut DivUiEvent,
) -> DivUiStatus {
    ffi(|| {
        if event.is_null() {
            return Err(invalid("event is null"));
        }
        // SAFETY: inspect the declared header before the complete layout.
        unsafe { validate_event_header(event)? };
        // SAFETY: the caller guarantees a readable/writable `DivUiEvent` that
        // remains alive for this synchronous dispatch.
        let event = unsafe { &mut *event };
        validate_event(event)?;
        let state = document(document_handle as usize)?;
        let target = element(target_handle as usize)?;
        if !Rc::ptr_eq(&state, &element_document(&target)?) {
            return Err(ApiError::new(
                DivUiStatus::WrongDocument,
                "event target belongs to another document",
            ));
        }
        dispatch_event_to(&state, target.node, target_handle as usize, event, true)
    })
}

// SAFETY CONTRACT: document is an owning-thread handle; key is readable for its
// declared versioned size and UTF-8 slices remain readable through the call.
// Listener callbacks and user_data follow the existing synchronous contract.
#[no_mangle]
pub extern "C" fn divui_document_dispatch_key_input_v1(
    document_handle: *mut DivUiDocument,
    key: *const DivUiEvent,
    committed_text: DivUiUtf8,
) -> DivUiStatus {
    ffi(|| {
        let state = document(document_handle as usize)?;
        if key.is_null() {
            return Err(invalid("key descriptor is null"));
        }
        // SAFETY: a versioned descriptor begins with a readable size field.
        let struct_size = unsafe { ptr::read(key.cast::<u32>()) };
        if struct_size < 2 * size_of::<u32>() as u32 {
            return Err(invalid("key descriptor header is too small"));
        }
        // SAFETY: the declared header covers the ABI-version field.
        let abi_version = unsafe { ptr::read(key.cast::<u32>().add(1)) };
        check_header(struct_size, abi_version, size_of::<DivUiEvent>())?;
        // SAFETY: the validated declared size covers the complete descriptor.
        let key = unsafe { *key };
        validate_event(&key)?;
        if key.flags != 0 {
            return Err(invalid("key descriptor flags must be zero"));
        }
        let event_type = match key.event_type {
            6 => div::KeyEventType::Down,
            7 => div::KeyEventType::Up,
            _ => return Err(invalid("normalized key input requires key-down or key-up")),
        };
        let key_text = utf8(key.text, "logical key name")?;
        let committed_text = utf8(committed_text, "committed text")?;
        state
            .native
            .dispatch_key_input(
                event_type,
                key.key_code,
                (!key_text.is_empty()).then_some(key_text.as_str()),
                (!committed_text.is_empty()).then_some(committed_text.as_str()),
                div::Modifiers(key.modifiers),
            )
            .map_err(native_app::native_error)
    })
}

// SAFETY CONTRACT: document is an owning-thread handle; text remains readable
// through this call. Callbacks execute after engine and listener borrows end.
#[no_mangle]
pub extern "C" fn divui_document_dispatch_text_input_v1(
    document_handle: *mut DivUiDocument,
    text: DivUiUtf8,
) -> DivUiStatus {
    ffi(|| {
        let state = document(document_handle as usize)?;
        let text = utf8(text, "committed text")?;
        state
            .native
            .dispatch_text_input(&text)
            .map_err(native_app::native_error)
    })
}

/// Dispatch what a pointer input left and entered, then the input itself.
/// Returns its target, or `None` where there is none.
fn dispatch_pointer_update(
    state: &Rc<DocumentState>,
    update: &div_engine::PointerUpdate,
    event: &mut DivUiEvent,
) -> Result<Option<NodeHandle>, ApiError> {
    for (nodes, event_type) in [
        (update.left.as_slice(), 15),
        (update.entered.as_slice(), 14),
    ] {
        for node in nodes {
            // These do not bubble, and a node without a handle has no
            // listener.
            let Ok(address) = element_address(state, *node) else {
                continue;
            };
            if !node_is_live(state, *node)? {
                continue;
            }
            let mut boundary_event = *event;
            boundary_event.event_type = event_type;
            dispatch_event_to(state, *node, address, &mut boundary_event, false)?;
        }
    }
    let target = match update.target {
        Some(target) if node_is_live(state, target)? => target,
        _ => {
            event.target = ptr::null_mut();
            event.current_target = ptr::null_mut();
            return Ok(None);
        }
    };
    let address = element_address_or_null(state, target)?;
    dispatch_event_to(state, target, address, event, false)?;
    Ok(Some(target))
}

/// Give a range the value the pointer dragged it to: `input` (16) for a new
/// value, and `change` (17) at the end of a drag that changed it. Nothing
/// where a callback destroyed the range.
fn apply_range_drag(
    state: &Rc<DocumentState>,
    event: &DivUiEvent,
    update: &div_engine::PointerUpdate,
) -> Result<(), ApiError> {
    let mut changed = Vec::new();
    if let Some((range, fraction)) = update.range_value {
        if node_is_live(state, range)?
            && borrow_engine_mut(state)?.set_range_fraction(range, fraction)?
        {
            changed.push((range, 16));
        }
    }
    changed.extend(update.range_change.map(|range| (range, 17)));
    for (range, event_type) in changed {
        if !node_is_live(state, range)? {
            continue;
        }
        let mut sent = *event;
        sent.event_type = event_type;
        let address = element_address_or_null(state, range)?;
        dispatch_event_to(state, range, address, &mut sent, false)?;
    }
    Ok(())
}

// SAFETY CONTRACT: `document` is live and `event` is readable/writable for its
// declared size through all synchronous callbacks. The event type is pointer
// down, up, or move; hit testing supplies the target.
#[no_mangle]
pub extern "C" fn divui_document_dispatch_pointer_event(
    document_handle: *mut DivUiDocument,
    event: *mut DivUiEvent,
) -> DivUiStatus {
    ffi(|| {
        if event.is_null() {
            return Err(invalid("event is null"));
        }
        // SAFETY: inspect the declared header before the complete layout.
        unsafe { validate_event_header(event)? };
        // SAFETY: the caller guarantees a live, writable event for this call.
        let event = unsafe { &mut *event };
        validate_event(event)?;
        let kind = match event.event_type {
            1 => PointerEventKind::Down,
            2 => PointerEventKind::Up,
            3 => PointerEventKind::Move,
            24 => PointerEventKind::Cancel,
            _ => return Err(invalid("pointer dispatch requires a pointer event type")),
        };
        let state = document(document_handle as usize)?;
        let update = {
            let mut engine = borrow_engine_mut(&state)?;
            let with = |key| div::Modifiers(event.modifiers).contains(key);
            let jumps = engine
                .scroll_bar_jumps_with(with(div::Modifiers::SHIFT), with(div::Modifiers::ALT));
            engine.set_scroll_bar_jump(jumps);
            engine.pointer_event(event.pointer_id as u64, kind, event.x, event.y)?
        };
        let pointer = event.pointer_id as u64;
        let dispatched = dispatch_pointer_update(&state, &update, event);
        // Capture ends after the up or cancel is dispatched (RFC 0007
        // section 4). The frozen C ABI has no capture events to report it.
        if matches!(kind, PointerEventKind::Up | PointerEventKind::Cancel) {
            borrow_engine_mut(&state)?.end_pointer_capture(pointer);
        }
        let Some(target) = dispatched? else {
            apply_range_drag(&state, event, &update)?;
            return Ok(());
        };
        if event.flags & DIVUI_EVENT_FLAG_DEFAULT_PREVENTED != 0 {
            if kind == PointerEventKind::Down {
                borrow_engine_mut(&state)?.forget_range_drag(event.pointer_id as u64);
            }
            return Ok(());
        }
        // A callback can destroy the elements that the defaults are for.
        if kind == PointerEventKind::Down && node_is_live(&state, target)? {
            if update.scroll_bar == div_engine::ScrollBarInput::Pressed {
                state
                    .native
                    .press_scroll_bar_for_native_facade(target, (event.x, event.y))
            } else {
                state.native.focus_pointer_element_for_native_facade(target)
            }
            .map_err(native_app::native_error)?;
        }
        apply_range_drag(&state, event, &update)?;
        if let Some(activation) = update.activation {
            if node_is_live(&state, activation)? {
                let mut click = *event;
                click.event_type = 4;
                let address = element_address_or_null(&state, activation)?;
                dispatch_event_to(&state, activation, address, &mut click, true)?;
            }
        }
        Ok(())
    })
}

// SAFETY CONTRACT: `document` is live, coordinates are finite, and
// `out_element` is writable. The returned pointer is a borrowed existing
// element handle and must not outlive that handle. It is the handle of the
// nearest element at the point that has one, or null.
#[no_mangle]
pub extern "C" fn divui_document_hit_test(
    document_handle: *mut DivUiDocument,
    x: f32,
    y: f32,
    out_element: *mut *mut DivUiElement,
) -> DivUiStatus {
    ffi(|| {
        if out_element.is_null() || !x.is_finite() || !y.is_finite() {
            return Err(invalid("hit-test output and coordinates are invalid"));
        }
        // SAFETY: the caller guarantees storage for one output pointer.
        unsafe { ptr::write(out_element, ptr::null_mut()) };
        let state = document(document_handle as usize)?;
        let mut node = borrow_engine_mut(&state)?.hit_test(x, y)?;
        while let Some(current) = node {
            let address = element_address_or_null(&state, current)?;
            if address != 0 {
                // SAFETY: output storage was validated above.
                unsafe { ptr::write(out_element, address as *mut DivUiElement) };
                break;
            }
            node = borrow_engine(&state)?.parent(current)?;
        }
        Ok(())
    })
}

// SAFETY CONTRACT: `document` is live, direction is -1 or 1, and
// `out_element` is writable. The returned pointer is borrowed, and null when
// the element that has the focus now has no handle.
#[no_mangle]
pub extern "C" fn divui_document_advance_focus(
    document_handle: *mut DivUiDocument,
    direction: i32,
    out_element: *mut *mut DivUiElement,
) -> DivUiStatus {
    ffi(|| {
        if out_element.is_null() {
            return Err(invalid("focused element output is null"));
        }
        // SAFETY: the caller guarantees storage for one output pointer.
        unsafe { ptr::write(out_element, ptr::null_mut()) };
        let state = document(document_handle as usize)?;
        state
            .native
            .advance_focus(direction)
            .map_err(native_app::native_error)?;
        let focused = {
            let engine = borrow_engine(&state)?;
            engine
                .focused()
                .map(|node| engine.public_event_target(node))
        };
        if let Some(node) = focused {
            let address = element_address_or_null(&state, node)?;
            // SAFETY: output storage was validated above.
            unsafe { ptr::write(out_element, address as *mut DivUiElement) };
        }
        Ok(())
    })
}

// SAFETY CONTRACT: `document` is live. `root` is null to leave modal mode or
// is a live element handle from the same document.
#[no_mangle]
pub extern "C" fn divui_document_set_modal_root(
    document_handle: *mut DivUiDocument,
    root_handle: *mut DivUiElement,
) -> DivUiStatus {
    ffi(|| {
        let state = document(document_handle as usize)?;
        let root = if root_handle.is_null() {
            None
        } else {
            let root = element(root_handle as usize)?;
            if !Rc::ptr_eq(&state, &element_document(&root)?) {
                return Err(ApiError::new(
                    DivUiStatus::WrongDocument,
                    "modal root belongs to another document",
                ));
            }
            Some(root.node)
        };
        state
            .native
            .set_modal_root_for_native_facade(root)
            .map_err(native_app::native_error)
    })
}

// SAFETY CONTRACT: `element` is live and `value` is readable for its length.
#[no_mangle]
pub extern "C" fn divui_element_set_control_value(
    element_handle: *mut DivUiElement,
    value: DivUiUtf8,
) -> DivUiStatus {
    ffi(|| {
        let value = utf8(value, "control value")?;
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        state
            .native
            .set_control_value_for_native_facade(element.node, &value)
            .map_err(native_app::native_error)
    })
}

// SAFETY CONTRACT: `element` is live, `out_length` is writable, and
// `destination` is writable for capacity bytes when capacity is nonzero.
#[no_mangle]
pub extern "C" fn divui_element_copy_control_value(
    element_handle: *mut DivUiElement,
    destination: *mut u8,
    capacity: usize,
    out_length: *mut usize,
) -> DivUiStatus {
    ffi(|| {
        if out_length.is_null() {
            return Err(invalid("control value length output is null"));
        }
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        let value = borrow_engine(&state)?
            .control_state(element.node)?
            .ok_or_else(|| ApiError::new(DivUiStatus::InvalidState, "element is not a control"))?
            .value
            .as_bytes()
            .to_vec();
        // SAFETY: output storage for one size_t is guaranteed by the caller.
        unsafe { ptr::write(out_length, value.len()) };
        if destination.is_null() && capacity == 0 {
            return Ok(());
        }
        if capacity < value.len() {
            return Err(ApiError::new(
                DivUiStatus::BufferTooSmall,
                "control value destination is too small",
            ));
        }
        if !value.is_empty() {
            if destination.is_null() {
                return Err(invalid("control value destination is null"));
            }
            // SAFETY: capacity was validated and source/destination do not overlap.
            unsafe { ptr::copy_nonoverlapping(value.as_ptr(), destination, value.len()) };
        }
        Ok(())
    })
}

// SAFETY CONTRACT: `element` is a live editable control handle.
#[no_mangle]
pub extern "C" fn divui_element_set_selection(
    element_handle: *mut DivUiElement,
    anchor: usize,
    focus: usize,
) -> DivUiStatus {
    ffi(|| {
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        state
            .native
            .set_selection_for_native_facade(element.node, anchor, focus)
            .map_err(native_app::native_error)
    })
}

// SAFETY CONTRACT: `element` is live and both output pointers are writable.
#[no_mangle]
pub extern "C" fn divui_element_get_selection(
    element_handle: *mut DivUiElement,
    out_anchor: *mut usize,
    out_focus: *mut usize,
) -> DivUiStatus {
    ffi(|| {
        if out_anchor.is_null() || out_focus.is_null() {
            return Err(invalid("selection output is null"));
        }
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        let selection = borrow_engine(&state)?
            .control_state(element.node)?
            .ok_or_else(|| ApiError::new(DivUiStatus::InvalidState, "element is not a control"))?
            .selection();
        // SAFETY: both output pointers were validated above.
        unsafe {
            ptr::write(out_anchor, selection.0);
            ptr::write(out_focus, selection.1);
        }
        Ok(())
    })
}

// SAFETY CONTRACT: document is an owning-thread handle, out_pending is writable.
// One bounded turn releases engine/listener borrows before callbacks; a callback
// may queue a later turn. User data follows the existing listener lifetime rules.
#[no_mangle]
pub extern "C" fn divui_document_dispatch_pending_events_v1(
    document_handle: *mut DivUiDocument,
    out_pending: *mut u32,
) -> DivUiStatus {
    ffi(|| {
        if out_pending.is_null() {
            return Err(invalid("pending output is null"));
        }
        let state = document(document_handle as usize)?;
        state
            .native
            .dispatch_pending_events()
            .map_err(native_app::native_error)?;
        let pending = state
            .native
            .has_pending_events()
            .map_err(native_app::native_error)?;
        // SAFETY: the caller supplies writable storage for one uint32_t.
        unsafe {
            ptr::write(out_pending, u32::from(pending));
        }
        Ok(())
    })
}

// SAFETY CONTRACT: element is an owning-thread live text-control handle.
#[no_mangle]
pub extern "C" fn divui_element_set_selection_range_v1(
    element_handle: *mut DivUiElement,
    start: usize,
    end: usize,
    direction: u32,
) -> DivUiStatus {
    ffi(|| {
        let direction = match direction {
            0 => div::SelectionDirection::None,
            1 => div::SelectionDirection::Forward,
            2 => div::SelectionDirection::Backward,
            _ => return Err(invalid("invalid selection direction")),
        };
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        state
            .native
            .set_selection_range_for_native_facade(element.node, start, end, direction)
            .map_err(native_app::native_error)
    })
}

// SAFETY CONTRACT: element is live; out_direction is writable for one uint32_t.
#[no_mangle]
pub extern "C" fn divui_element_get_selection_direction_v1(
    element_handle: *mut DivUiElement,
    out_direction: *mut u32,
) -> DivUiStatus {
    ffi(|| {
        if out_direction.is_null() {
            return Err(invalid("direction output is null"));
        }
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        let direction = {
            let engine = borrow_engine(&state)?;
            let control = engine
                .control_state(element.node)?
                .filter(|c| {
                    matches!(
                        c.role,
                        div_dom::FormControlRole::TextInput | div_dom::FormControlRole::TextArea
                    )
                })
                .ok_or_else(|| {
                    ApiError::new(
                        DivUiStatus::InvalidState,
                        "element is not an editable control",
                    )
                })?;
            match control.selection_direction() {
                div::SelectionDirection::None => 0,
                div::SelectionDirection::Forward => 1,
                div::SelectionDirection::Backward => 2,
                _ => return Err(invalid("unknown native selection direction")),
            }
        };
        // SAFETY: output was validated above and is written only on success.
        unsafe {
            ptr::write(out_direction, direction);
        }
        Ok(())
    })
}

// SAFETY CONTRACT: element is live, replacement is readable for its UTF-8 length.
#[no_mangle]
pub extern "C" fn divui_element_replace_control_range_v1(
    element_handle: *mut DivUiElement,
    replacement: DivUiUtf8,
    start: usize,
    end: usize,
    mode: u32,
) -> DivUiStatus {
    ffi(|| {
        let mode = match mode {
            0 => div::RangeSelectionMode::Preserve,
            1 => div::RangeSelectionMode::Select,
            2 => div::RangeSelectionMode::Start,
            3 => div::RangeSelectionMode::End,
            _ => return Err(invalid("invalid range selection mode")),
        };
        let replacement = utf8(replacement, "range replacement")?;
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        state
            .native
            .replace_control_range_for_native_facade(element.node, &replacement, start, end, mode)
            .map_err(native_app::native_error)
    })
}

// SAFETY CONTRACT: owning-thread live element; output is writable.
#[no_mangle]
pub extern "C" fn divui_element_is_own_disabled_v1(
    element_handle: *mut DivUiElement,
    out_disabled: *mut u32,
) -> DivUiStatus {
    ffi(|| {
        if out_disabled.is_null() {
            return Err(invalid("own disabled output is null"));
        }
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        let disabled = borrow_engine(&state)?.is_own_disabled(element.node)?;
        // SAFETY: caller-owned writable output; all errors leave it unchanged.
        unsafe {
            ptr::write(out_disabled, u32::from(disabled));
        }
        Ok(())
    })
}

// SAFETY CONTRACT: owning-thread live element; output is writable.
#[no_mangle]
pub extern "C" fn divui_element_is_effectively_disabled_v1(
    element_handle: *mut DivUiElement,
    out_disabled: *mut u32,
) -> DivUiStatus {
    ffi(|| {
        if out_disabled.is_null() {
            return Err(invalid("effective disabled output is null"));
        }
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        let disabled = borrow_engine(&state)?.is_effectively_disabled(element.node)?;
        // SAFETY: caller-owned writable output; all errors leave it unchanged.
        unsafe {
            ptr::write(out_disabled, u32::from(disabled));
        }
        Ok(())
    })
}

// SAFETY CONTRACT: element is live on the owning thread, output is writable.
#[no_mangle]
pub extern "C" fn divui_element_is_connected_v1(
    element_handle: *mut DivUiElement,
    out_connected: *mut u32,
) -> DivUiStatus {
    ffi(|| {
        if out_connected.is_null() {
            return Err(invalid("connected output is null"));
        }
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        let connected = borrow_engine(&state)?.is_connected(element.node)?;
        // SAFETY: writable output was validated before querying or mutation.
        unsafe {
            ptr::write(out_connected, u32::from(connected));
        }
        Ok(())
    })
}

// SAFETY CONTRACT: element is live on the owning thread, output is writable.
#[no_mangle]
pub extern "C" fn divui_element_is_active_v1(
    element_handle: *mut DivUiElement,
    out_active: *mut u32,
) -> DivUiStatus {
    ffi(|| {
        if out_active.is_null() {
            return Err(invalid("active output is null"));
        }
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        let active = borrow_engine(&state)?.is_active(element.node)?;
        // SAFETY: caller guarantees writable storage; errors leave it unchanged.
        unsafe {
            ptr::write(out_active, u32::from(active));
        }
        Ok(())
    })
}

// SAFETY CONTRACT: both handles are owning-thread live nodes, output writable.
#[no_mangle]
pub extern "C" fn divui_element_is_same_node_v1(
    first: *mut DivUiElement,
    second: *mut DivUiElement,
    out_same: *mut u32,
) -> DivUiStatus {
    ffi(|| {
        if out_same.is_null() {
            return Err(invalid("node equality output is null"));
        }
        let first = element(first as usize)?;
        let second = element(second as usize)?;
        let a = element_document(&first)?;
        let b = element_document(&second)?;
        let same = a
            .native
            .is_same_node_for_native_facade(first.node, &b.native, second.node)
            .map_err(native_app::native_error)?;
        // SAFETY: writable output was validated; errors leave it unchanged.
        unsafe {
            ptr::write(out_same, u32::from(same));
        }
        Ok(())
    })
}

// SAFETY CONTRACT: `element` is live and `out_flags` is writable.
#[no_mangle]
pub extern "C" fn divui_element_get_control_flags(
    element_handle: *mut DivUiElement,
    out_flags: *mut u32,
) -> DivUiStatus {
    ffi(|| {
        if out_flags.is_null() {
            return Err(invalid("control flags output is null"));
        }
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        let control = borrow_engine(&state)?
            .control_state(element.node)?
            .cloned()
            .ok_or_else(|| ApiError::new(DivUiStatus::InvalidState, "element is not a control"))?;
        let mut flags = 0;
        for (enabled, flag) in [
            (control.disabled, DIVUI_CONTROL_DISABLED),
            (control.checked, DIVUI_CONTROL_CHECKED),
            (control.selected, DIVUI_CONTROL_SELECTED),
            (control.open, DIVUI_CONTROL_OPEN),
            (control.indeterminate, DIVUI_CONTROL_INDETERMINATE),
            (control.password, DIVUI_CONTROL_PASSWORD),
        ] {
            if enabled {
                flags |= flag;
            }
        }
        // SAFETY: output storage was validated above.
        unsafe { ptr::write(out_flags, flags) };
        Ok(())
    })
}

// SAFETY CONTRACT: element is a live input and checked is 0 or 1.
#[no_mangle]
pub extern "C" fn divui_element_set_checked(
    element_handle: *mut DivUiElement,
    checked: u8,
) -> DivUiStatus {
    ffi(|| {
        if checked > 1 {
            return Err(invalid("checked must be zero or one"));
        }
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        borrow_engine_mut(&state)?.set_checked(element.node, checked != 0)?;
        Ok(())
    })
}

// SAFETY CONTRACT: `element` is a live checkbox and indeterminate is 0 or 1.
#[no_mangle]
pub extern "C" fn divui_element_set_indeterminate(
    element_handle: *mut DivUiElement,
    indeterminate: u8,
) -> DivUiStatus {
    ffi(|| {
        if indeterminate > 1 {
            return Err(invalid("indeterminate must be zero or one"));
        }
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        borrow_engine_mut(&state)?.set_indeterminate(element.node, indeterminate != 0)?;
        Ok(())
    })
}

// SAFETY CONTRACT: `element` is a live adjustable control and adjustment is
// a declared DivUiControlAdjustment value.
#[no_mangle]
pub extern "C" fn divui_element_adjust_control(
    element_handle: *mut DivUiElement,
    adjustment: i32,
) -> DivUiStatus {
    ffi(|| {
        let adjustment = match adjustment {
            0 => ControlAdjustment::Previous,
            1 => ControlAdjustment::Next,
            2 => ControlAdjustment::PageBackward,
            3 => ControlAdjustment::PageForward,
            4 => ControlAdjustment::Minimum,
            5 => ControlAdjustment::Maximum,
            _ => return Err(invalid("unknown control adjustment")),
        };
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        borrow_engine_mut(&state)?.adjust_control(element.node, adjustment)?;
        Ok(())
    })
}

// SAFETY CONTRACT: `element` is live and `out_id` is writable.
#[no_mangle]
pub extern "C" fn divui_element_get_accessibility_id(
    element_handle: *mut DivUiElement,
    out_id: *mut u64,
) -> DivUiStatus {
    ffi(|| {
        if out_id.is_null() {
            return Err(invalid("accessibility id output is null"));
        }
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        let id = borrow_engine(&state)?
            .accessibility_node_id(element.node)?
            .0;
        // SAFETY: output storage was validated above.
        unsafe { ptr::write(out_id, id) };
        Ok(())
    })
}

// SAFETY CONTRACT: `element` is live and role is a declared
// DivUiAccessibilityRole value.
#[no_mangle]
pub extern "C" fn divui_element_set_accessibility_role(
    element_handle: *mut DivUiElement,
    role: i32,
) -> DivUiStatus {
    ffi(|| {
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        let mut engine = borrow_engine_mut(&state)?;
        let role = match role {
            0 => return Ok(engine.clear_accessibility_role(element.node)?),
            1 => AccessibilityRole::GenericContainer,
            2 => AccessibilityRole::Button,
            3 => AccessibilityRole::CheckBox,
            4 => AccessibilityRole::RadioButton,
            5 => AccessibilityRole::TextInput,
            6 => AccessibilityRole::MultilineTextInput,
            7 => AccessibilityRole::ComboBox,
            8 => AccessibilityRole::ListBoxOption,
            9 => AccessibilityRole::Slider,
            10 => AccessibilityRole::Image,
            11 => AccessibilityRole::Link,
            12 => AccessibilityRole::Dialog,
            13 => AccessibilityRole::Heading,
            14 => AccessibilityRole::Status,
            15 => AccessibilityRole::Alert,
            16 => AccessibilityRole::Unknown,
            _ => return Err(invalid("unknown accessibility role")),
        };
        engine.set_accessibility_role(element.node, role)?;
        Ok(())
    })
}

macro_rules! accessibility_string_setter {
    ($name:ident, $method:ident, $label:literal) => {
        #[doc = concat!("SAFETY CONTRACT: `element` is live and ", $label, " is readable for its length.")]
        #[no_mangle]
        pub extern "C" fn $name(element_handle: *mut DivUiElement, value: DivUiUtf8) -> DivUiStatus {
            ffi(|| {
                let value = utf8(value, $label)?;
                let element = element(element_handle as usize)?;
                let state = element_document(&element)?;
                borrow_engine_mut(&state)?.$method(element.node, value)?;
                Ok(())
            })
        }
    };
}

accessibility_string_setter!(
    divui_element_set_accessibility_label,
    set_accessibility_label,
    "accessibility label"
);
accessibility_string_setter!(
    divui_element_set_accessibility_description,
    set_accessibility_description,
    "accessibility description"
);
accessibility_string_setter!(
    divui_element_set_accessibility_value,
    set_accessibility_value,
    "accessibility value"
);

// SAFETY CONTRACT: `element` is live and live is a declared
// DivUiAccessibilityLive value.
#[no_mangle]
pub extern "C" fn divui_element_set_accessibility_live(
    element_handle: *mut DivUiElement,
    live: i32,
) -> DivUiStatus {
    ffi(|| {
        let live = match live {
            0 => AccessibilityLive::Off,
            1 => AccessibilityLive::Polite,
            2 => AccessibilityLive::Assertive,
            _ => return Err(invalid("unknown accessibility live mode")),
        };
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        borrow_engine_mut(&state)?.set_accessibility_live(element.node, live)?;
        Ok(())
    })
}

// SAFETY CONTRACT: `element` is live and hidden is zero or one.
#[no_mangle]
pub extern "C" fn divui_element_set_accessibility_hidden(
    element_handle: *mut DivUiElement,
    hidden: u8,
) -> DivUiStatus {
    ffi(|| {
        if hidden > 1 {
            return Err(invalid("accessibility hidden must be zero or one"));
        }
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        borrow_engine_mut(&state)?.set_accessibility_hidden(element.node, hidden != 0)?;
        Ok(())
    })
}

// SAFETY CONTRACT: `element` is live and `targets` is either null for zero
// targets or references target_count aligned, readable element pointers.
#[no_mangle]
pub extern "C" fn divui_element_set_accessibility_relation(
    element_handle: *mut DivUiElement,
    relation: i32,
    targets: *const *mut DivUiElement,
    target_count: usize,
) -> DivUiStatus {
    ffi(|| {
        let relation = match relation {
            0 => AccessibilityRelation::LabelledBy,
            1 => AccessibilityRelation::DescribedBy,
            2 => AccessibilityRelation::Controls,
            3 => AccessibilityRelation::Details,
            _ => return Err(invalid("unknown accessibility relation")),
        };
        let target_addresses = copy_array(targets, target_count, "accessibility target")?;
        let source = element(element_handle as usize)?;
        let state = element_document(&source)?;
        let mut target_nodes = Vec::new();
        target_nodes
            .try_reserve_exact(target_addresses.len())
            .map_err(|_| ApiError::new(DivUiStatus::OutOfMemory, "relation allocation failed"))?;
        for target in target_addresses {
            let target = element(target as usize)?;
            if !Rc::ptr_eq(&state, &element_document(&target)?) {
                return Err(ApiError::new(
                    DivUiStatus::WrongDocument,
                    "accessibility relation crosses documents",
                ));
            }
            target_nodes.push(target.node);
        }
        borrow_engine_mut(&state)?.set_accessibility_relation(
            source.node,
            relation,
            &target_nodes,
        )?;
        Ok(())
    })
}

// SAFETY CONTRACT: `element` is live, action is declared, and value is
// readable for its length. Anchor/focus are used only for selection actions.
#[no_mangle]
pub extern "C" fn divui_element_perform_accessibility_action(
    element_handle: *mut DivUiElement,
    action: i32,
    value: DivUiUtf8,
    anchor: usize,
    focus: usize,
) -> DivUiStatus {
    ffi(|| {
        let action_value = utf8(value, "accessibility action value")?;
        let action = match action {
            0 => AccessibilityAction::Click,
            1 => AccessibilityAction::Focus,
            2 => AccessibilityAction::Blur,
            3 => AccessibilityAction::Increment,
            4 => AccessibilityAction::Decrement,
            5 => AccessibilityAction::Expand,
            6 => AccessibilityAction::Collapse,
            7 => AccessibilityAction::SetValue(action_value),
            8 => AccessibilityAction::ReplaceSelectedText(action_value),
            9 => AccessibilityAction::SetTextSelection { anchor, focus },
            10 => AccessibilityAction::ScrollIntoView,
            11..=14 => {
                use div_engine::AccessibilityPlatformAction as PlatformAction;
                let direction = [
                    PlatformAction::ScrollDown,
                    PlatformAction::ScrollUp,
                    PlatformAction::ScrollLeft,
                    PlatformAction::ScrollRight,
                ][(action - 11) as usize];
                AccessibilityAction::directional_scroll(direction)
                    .ok_or_else(|| invalid("unknown directional accessibility action"))?
            }
            _ => return Err(invalid("unknown accessibility action")),
        };
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        state
            .native
            .perform_accessibility_action_for_native_facade(element.node, action)
            .map_err(native_app::native_error)
    })
}

// SAFETY CONTRACT: `values` references four readable lengths and `out_compound` is writable.
#[no_mangle]
pub extern "C" fn divui_edges_create(
    values: *const DivUiLength,
    out_compound: *mut *mut DivUiStyleCompound,
) -> DivUiStatus {
    ffi(|| {
        let values = copy_array(values, 4, "edge")?;
        write_handle(
            out_compound,
            LocalHandle::Compound(StyleValue::Edges(Edges {
                top: value::length(values[0])?,
                right: value::length(values[1])?,
                bottom: value::length(values[2])?,
                left: value::length(values[3])?,
            })),
        )
    })
}

// SAFETY CONTRACT: `out_compound` is writable; both lengths are initialized.
#[no_mangle]
pub extern "C" fn divui_gap_create(
    row: DivUiLength,
    column: DivUiLength,
    out_compound: *mut *mut DivUiStyleCompound,
) -> DivUiStatus {
    ffi(|| {
        write_handle(
            out_compound,
            LocalHandle::Compound(StyleValue::Gap(Gap {
                row: value::length(row)?,
                column: value::length(column)?,
            })),
        )
    })
}

fn generic_font(value: i32) -> Result<GenericFontFamily, ApiError> {
    match value {
        0 => Ok(GenericFontFamily::None),
        1 => Ok(GenericFontFamily::Serif),
        2 => Ok(GenericFontFamily::SansSerif),
        3 => Ok(GenericFontFamily::Monospace),
        4 => Ok(GenericFontFamily::Cursive),
        5 => Ok(GenericFontFamily::Fantasy),
        6 => Ok(GenericFontFamily::SystemUi),
        7 => Ok(GenericFontFamily::Math),
        8 => Ok(GenericFontFamily::Emoji),
        9 => Ok(GenericFontFamily::FangSong),
        10 => Ok(GenericFontFamily::UiSerif),
        11 => Ok(GenericFontFamily::UiSansSerif),
        12 => Ok(GenericFontFamily::UiMonospace),
        13 => Ok(GenericFontFamily::UiRounded),
        _ => Err(invalid("unknown generic font family")),
    }
}

// SAFETY CONTRACT: `name` is readable and `out_compound` is writable. A
// nonzero generic family ignores name; zero requires a nonempty named family.
#[no_mangle]
pub extern "C" fn divui_font_family_create(
    name: DivUiUtf8,
    generic_family: i32,
    out_compound: *mut *mut DivUiStyleCompound,
) -> DivUiStatus {
    ffi(|| {
        let family = if generic_family == 0 {
            let name = utf8(name, "font family")?;
            if name.is_empty() {
                return Err(invalid("named font family is empty"));
            }
            FontFamilyList::single(name)
        } else {
            FontFamilyList::generic(generic_font(generic_family)?)
        };
        write_handle(
            out_compound,
            LocalHandle::Compound(StyleValue::FontFamily(family)),
        )
    })
}

fn border_style(value: i32) -> Result<BorderStyle, ApiError> {
    match value {
        0 => Ok(BorderStyle::None),
        1 => Ok(BorderStyle::Hidden),
        2 => Ok(BorderStyle::Dotted),
        3 => Ok(BorderStyle::Dashed),
        4 => Ok(BorderStyle::Solid),
        5 => Ok(BorderStyle::Double),
        6 => Ok(BorderStyle::Groove),
        7 => Ok(BorderStyle::Ridge),
        8 => Ok(BorderStyle::Inset),
        9 => Ok(BorderStyle::Outset),
        _ => Err(invalid("unknown border style")),
    }
}

fn color(value: DivUiColor) -> Color {
    Color::from_rgba8(value.red, value.green, value.blue, value.alpha)
}

// SAFETY CONTRACT: `out_compound` is writable and scalar inputs are initialized.
#[no_mangle]
pub extern "C" fn divui_border_create(
    width: f32,
    style: i32,
    color_value: DivUiColor,
    out_compound: *mut *mut DivUiStyleCompound,
) -> DivUiStatus {
    ffi(|| {
        if !width.is_finite() || width < 0.0 {
            return Err(invalid("border width must be finite and non-negative"));
        }
        write_handle(
            out_compound,
            LocalHandle::Compound(StyleValue::Border(Border {
                width,
                style: border_style(style)?,
                color: color(color_value),
            })),
        )
    })
}

// SAFETY CONTRACT: `values` references four readable lengths and `out_compound` is writable.
#[no_mangle]
pub extern "C" fn divui_corner_radii_create(
    values: *const DivUiLength,
    out_compound: *mut *mut DivUiStyleCompound,
) -> DivUiStatus {
    ffi(|| {
        let values = copy_array(values, 4, "corner radius")?;
        write_handle(
            out_compound,
            LocalHandle::Compound(StyleValue::CornerRadii(CornerRadii(Edges {
                top: value::length(values[0])?,
                right: value::length(values[1])?,
                bottom: value::length(values[2])?,
                left: value::length(values[3])?,
            }))),
        )
    })
}

// SAFETY CONTRACT: `operations` references `operation_count` readable records
// (at most 4096), and `out_compound` is writable.
#[no_mangle]
pub extern "C" fn divui_transform_create(
    operations: *const DivUiTransformOperation,
    operation_count: usize,
    out_compound: *mut *mut DivUiStyleCompound,
) -> DivUiStatus {
    ffi(|| {
        let operations = copy_array(operations, operation_count, "transform operation")?;
        let mut result = Vec::new();
        result
            .try_reserve_exact(operations.len())
            .map_err(|_| ApiError::new(DivUiStatus::OutOfMemory, "transform allocation failed"))?;
        for operation in operations {
            if operation.reserved != 0 || operation.values.iter().any(|value| !value.is_finite()) {
                return Err(invalid("invalid transform operation payload"));
            }
            result.push(match operation.kind {
                1 => TransformOperation::Translate(
                    value::length(operation.x)?,
                    value::length(operation.y)?,
                ),
                2 => TransformOperation::Scale(operation.values[0], operation.values[1]),
                3 => TransformOperation::Rotate(operation.values[0]),
                4 => TransformOperation::Matrix(Transform2D {
                    a: operation.values[0],
                    b: operation.values[1],
                    c: operation.values[2],
                    d: operation.values[3],
                    e: operation.values[4],
                    f: operation.values[5],
                }),
                _ => return Err(invalid("unknown transform operation kind")),
            });
        }
        write_handle(
            out_compound,
            LocalHandle::Compound(StyleValue::Transform(TransformList(result))),
        )
    })
}

fn c_length(value: LengthValue) -> DivUiLength {
    match value {
        LengthValue::Computed(value) if value.is_auto() => DivUiLength {
            value: 0.0,
            unit: 6,
        },
        LengthValue::Computed(value) if value.is_none() => DivUiLength {
            value: 0.0,
            unit: 7,
        },
        LengthValue::Computed(value) if value.is_percent() => DivUiLength {
            value: value.value(),
            unit: 1,
        },
        LengthValue::Computed(value) => DivUiLength {
            value: value.value(),
            unit: 0,
        },
        LengthValue::Em(value) => DivUiLength { value, unit: 2 },
        LengthValue::Rem(value) => DivUiLength { value, unit: 3 },
        LengthValue::ViewportWidth(value) => DivUiLength { value, unit: 4 },
        LengthValue::ViewportHeight(value) => DivUiLength { value, unit: 5 },
        LengthValue::ViewportMin(value) => DivUiLength { value, unit: 8 },
        LengthValue::ViewportMax(value) => DivUiLength { value, unit: 9 },
        LengthValue::Ch(value) => DivUiLength { value, unit: 10 },
        LengthValue::Ex(value) => DivUiLength { value, unit: 11 },
        LengthValue::Lh(value) => DivUiLength { value, unit: 12 },
    }
}

fn c_enum(value: &StyleValue) -> Option<i32> {
    use div_style::{ContentDistribution, ContentPosition, ItemPosition, OverflowAlignment};
    Some(match value {
        StyleValue::Display(value) => *value as i32,
        StyleValue::Position(value) => *value as i32,
        StyleValue::Overflow(value) => *value as i32,
        StyleValue::FlexDirection(value) => *value as i32,
        StyleValue::FlexWrap(value) => *value as i32,
        StyleValue::ItemAlignment(value) if value.overflow == OverflowAlignment::Default => {
            match value.position {
                ItemPosition::Normal => 0,
                ItemPosition::Stretch => 1,
                ItemPosition::Center => 2,
                ItemPosition::Start => 3,
                ItemPosition::End => 4,
                ItemPosition::FlexStart => 5,
                ItemPosition::FlexEnd => 6,
                ItemPosition::Baseline => 7,
                ItemPosition::Auto => 8,
                ItemPosition::SelfStart => 9,
                ItemPosition::SelfEnd => 10,
                ItemPosition::Left => 11,
                ItemPosition::Right => 12,
                ItemPosition::LastBaseline => 13,
                ItemPosition::Legacy => 14,
            }
        }
        StyleValue::ContentAlignment(value) if value.overflow == OverflowAlignment::Default => {
            match (value.position, value.distribution) {
                (ContentPosition::Normal, ContentDistribution::Default) => 0,
                (ContentPosition::Start, ContentDistribution::Default) => 1,
                (ContentPosition::End, ContentDistribution::Default) => 2,
                (ContentPosition::Center, ContentDistribution::Default) => 3,
                (ContentPosition::FlexStart, ContentDistribution::Default) => 4,
                (ContentPosition::FlexEnd, ContentDistribution::Default) => 5,
                (ContentPosition::Normal, ContentDistribution::SpaceBetween) => 6,
                (ContentPosition::Normal, ContentDistribution::SpaceAround) => 7,
                (ContentPosition::Normal, ContentDistribution::SpaceEvenly) => 8,
                (ContentPosition::Normal, ContentDistribution::Stretch) => 9,
                (ContentPosition::Baseline, ContentDistribution::Default) => 10,
                (ContentPosition::LastBaseline, ContentDistribution::Default) => 11,
                (ContentPosition::Left, ContentDistribution::Default) => 12,
                (ContentPosition::Right, ContentDistribution::Default) => 13,
                _ => return None,
            }
        }
        StyleValue::Cursor(value) => *value as i32,
        // Texts have no number.
        StyleValue::ListStyle(
            div_style::ListStyleType::String(_) | div_style::ListStyleType::Unknown(_),
        ) => return None,
        StyleValue::ListStyle(value) => div_style::ListStyleType::NUMBERED
            .iter()
            .position(|kind| kind == value)? as i32,
        StyleValue::PointerEvents(value) => *value as i32,
        _ => return None,
    })
}

// SAFETY CONTRACT: `literal` is readable and `out_value` points to one
// writable tagged-value record. A returned compound payload is caller-owned.
#[no_mangle]
pub extern "C" fn divui_style_value_parse(
    property: i32,
    literal: DivUiUtf8,
    out_value: *mut DivUiStyleValue,
) -> DivUiStatus {
    ffi(|| {
        if out_value.is_null() {
            return Err(invalid("style value output is null"));
        }
        let property: StyleProperty = property_from_raw(property)
            .ok_or_else(|| invalid("unknown style property identifier"))?;
        let literal = utf8(literal, "style literal")?;
        let parsed =
            parse_literal(property, &literal).map_err(|error| invalid(error.to_string()))?;
        let tag = generated::expected_value_tag(property);
        let native_value = || -> Result<_, ApiError> {
            Ok(DivUiStylePayload {
                compound: register(LocalHandle::PropertyCompound(property, parsed.clone()))?
                    as *const DivUiStyleCompound,
            })
        };
        let (tag, data) = match (tag, &parsed) {
            (1, StyleValue::Length(value)) => (
                1,
                DivUiStylePayload {
                    length: c_length(*value),
                },
            ),
            (2, StyleValue::Number(value)) => (2, DivUiStylePayload { number: *value }),
            (2, StyleValue::FontWeight(value)) => (2, DivUiStylePayload { number: value.0 }),
            (3, StyleValue::Integer(value)) => (3, DivUiStylePayload { integer: *value }),
            (3, StyleValue::Renderer(div_style::RendererStyleValue::ColumnCount(value))) => (
                3,
                DivUiStylePayload {
                    integer: match value {
                        None => 0,
                        Some(count) => i32::try_from(*count)
                            .map_err(|_| invalid("column count exceeds the C integer range"))?,
                    },
                },
            ),
            (
                3,
                StyleValue::Renderer(
                    div_style::RendererStyleValue::Orphans(value)
                    | div_style::RendererStyleValue::Widows(value),
                ),
            ) => match i32::try_from(*value) {
                Ok(value) => (3, DivUiStylePayload { integer: value }),
                Err(_) => (6, native_value()?),
            },
            (4, StyleValue::Color(value)) => (
                4,
                DivUiStylePayload {
                    color: DivUiColor {
                        red: (value.r * 255.0).round() as u8,
                        green: (value.g * 255.0).round() as u8,
                        blue: (value.b * 255.0).round() as u8,
                        alpha: (value.a * 255.0).round() as u8,
                    },
                },
            ),
            (5, value) => match c_enum(value) {
                Some(value) => (5, DivUiStylePayload { enum_value: value }),
                None => (6, native_value()?),
            },
            // Renderer longhands own one property; retain that identity in
            // the carrier so a different compound property rejects it before
            // touching the retained document.
            (6, StyleValue::Renderer(_)) => (6, native_value()?),
            (6, _) => (
                6,
                DivUiStylePayload {
                    compound: register(LocalHandle::Compound(parsed.clone()))?
                        as *const DivUiStyleCompound,
                },
            ),
            _ => (6, native_value()?),
        };
        // SAFETY: the caller promises writable storage and null was rejected.
        unsafe {
            ptr::write(
                out_value,
                DivUiStyleValue {
                    tag,
                    reserved: 0,
                    data,
                },
            )
        };
        Ok(())
    })
}

// SAFETY CONTRACT: `out_value` points to one writable tagged-value record.
// The returned property-bound compound is owned by the calling thread.
#[no_mangle]
pub extern "C" fn divui_style_value_color_f32_v1(
    property: i32,
    red: f32,
    green: f32,
    blue: f32,
    alpha: f32,
    out_value: *mut DivUiStyleValue,
) -> DivUiStatus {
    ffi(|| {
        if out_value.is_null() {
            return Err(invalid("style value output is null"));
        }
        let property = property_from_raw(property)
            .ok_or_else(|| invalid("unknown style property identifier"))?;
        if ![red, green, blue, alpha]
            .into_iter()
            .all(|channel| channel.is_finite() && (0.0..=1.0).contains(&channel))
        {
            return Err(invalid(
                "color channels must be finite and in the range 0..=1",
            ));
        }
        let color = Color::from_rgba_f32(red, green, blue, alpha);
        let value = match property {
            StyleProperty::TextDecorationColor => {
                StyleValue::Renderer(div_style::RendererStyleValue::TextDecorationColor(
                    div_style::StyleColor::Resolved(color),
                ))
            }
            StyleProperty::TextEmphasisColor => {
                StyleValue::Renderer(div_style::RendererStyleValue::TextEmphasisColor(
                    div_style::StyleColor::Resolved(color),
                ))
            }
            StyleProperty::WebkitTextFillColor => {
                StyleValue::Renderer(div_style::RendererStyleValue::WebkitTextFillColor(
                    div_style::StyleColor::Resolved(color),
                ))
            }
            _ if property.metadata().value_kind == div_style::ValueKind::Color => {
                StyleValue::Color(color)
            }
            _ => {
                return Err(ApiError::new(
                    DivUiStatus::WrongValueType,
                    "property does not accept a color value",
                )
                .detail(property as u32));
            }
        };
        let compound = register(LocalHandle::PropertyCompound(property, value))?;
        // SAFETY: the caller promises writable storage; null was rejected.
        // All validation and allocation have succeeded before changing it.
        unsafe {
            ptr::write(
                out_value,
                DivUiStyleValue {
                    tag: 6,
                    reserved: 0,
                    data: DivUiStylePayload {
                        compound: compound as *const DivUiStyleCompound,
                    },
                },
            );
        }
        Ok(())
    })
}

// SAFETY CONTRACT: `compound` is a live immutable compound handle.
#[no_mangle]
pub extern "C" fn divui_style_compound_destroy(compound: *mut DivUiStyleCompound) -> DivUiStatus {
    ffi(|| {
        destroy(compound as usize, HandleKind::Compound)?;
        Ok(())
    })
}

// SAFETY CONTRACT: document is live; descriptor and byte slice are readable
// for the duration of this call; `out_face` is writable.
#[no_mangle]
pub extern "C" fn divui_document_register_font(
    document_handle: *mut DivUiDocument,
    data: *const u8,
    byte_length: usize,
    descriptor: *const DivUiFontFaceDescriptor,
    out_face: *mut *mut DivUiFontFace,
) -> DivUiStatus {
    ffi(|| {
        if byte_length == 0 || byte_length > 64 * 1024 * 1024 {
            return Err(invalid("font byte length is outside the supported range"));
        }
        if out_face.is_null() {
            return Err(invalid("font face output handle is null"));
        }
        let state = document(document_handle as usize)?;
        let descriptor = font_descriptor(descriptor)?;
        let owned: Arc<[u8]> = bytes(data, byte_length)?.into();
        let face = borrow_engine_mut(&state)?.register_font_face(owned, descriptor)?;
        write_handle(
            out_face,
            LocalHandle::FontFace(FontFaceRef {
                document: Rc::downgrade(&state),
                face,
            }),
        )
    })
}

// SAFETY CONTRACT: face is live and `out_info` is writable.
#[no_mangle]
pub extern "C" fn divui_font_face_get_info(
    face_handle: *mut DivUiFontFace,
    out_info: *mut DivUiFontFaceInfo,
) -> DivUiStatus {
    ffi(|| {
        // SAFETY: only the initialized header is read before validation.
        unsafe { versioned_output_header(out_info) }?;
        let face = font_face_ref(face_handle as usize)?;
        let state = font_face_document(&face)?;
        let engine = borrow_engine(&state)?;
        let info = engine.font_face_info(face.face)?;
        let (style, style_min, style_max) = match info.descriptor.style {
            FontStyleRange::Normal => (DIVUI_FONT_FACE_STYLE_NORMAL, 0.0, 0.0),
            FontStyleRange::Italic => (DIVUI_FONT_FACE_STYLE_ITALIC, 0.0, 0.0),
            FontStyleRange::Oblique(range) => (DIVUI_FONT_FACE_STYLE_OBLIQUE, range.min, range.max),
        };
        let mut flags = 0;
        if info.descriptor.size_adjust.is_some() {
            flags |= DIVUI_FONT_FACE_HAS_SIZE_ADJUST;
        }
        if info.descriptor.metric_overrides.ascent.is_some() {
            flags |= DIVUI_FONT_FACE_HAS_ASCENT_OVERRIDE;
        }
        if info.descriptor.metric_overrides.descent.is_some() {
            flags |= DIVUI_FONT_FACE_HAS_DESCENT_OVERRIDE;
        }
        if info.descriptor.metric_overrides.line_gap.is_some() {
            flags |= DIVUI_FONT_FACE_HAS_LINE_GAP_OVERRIDE;
        }
        let output = DivUiFontFaceInfo {
            struct_size: size_of::<DivUiFontFaceInfo>() as u32,
            abi_version: DIVUI_ABI_VERSION,
            collection_id: info.handle.collection_id(),
            face_id: info.handle.face_id(),
            collection_generation: engine.font_collection().generation(),
            byte_length: info.byte_length,
            format: match info.format {
                FontContainerFormat::Ttf => DIVUI_FONT_CONTAINER_TTF,
                FontContainerFormat::Otf => DIVUI_FONT_CONTAINER_OTF,
                FontContainerFormat::Collection => DIVUI_FONT_CONTAINER_COLLECTION,
                FontContainerFormat::Woff => DIVUI_FONT_CONTAINER_WOFF,
                FontContainerFormat::Woff2 => DIVUI_FONT_CONTAINER_WOFF2,
            },
            face_index: info.descriptor.face_index,
            style,
            flags,
            style_min,
            style_max,
            weight_min: info.descriptor.weight.min,
            weight_max: info.descriptor.weight.max,
            stretch_min: info.descriptor.stretch.min,
            stretch_max: info.descriptor.stretch.max,
            size_adjust: info.descriptor.size_adjust.unwrap_or(0.0),
            ascent_override: info.descriptor.metric_overrides.ascent.unwrap_or(0.0),
            descent_override: info.descriptor.metric_overrides.descent.unwrap_or(0.0),
            line_gap_override: info.descriptor.metric_overrides.line_gap.unwrap_or(0.0),
            family_length: info.descriptor.family.len(),
            unicode_range_count: info.descriptor.unicode_ranges.len(),
            feature_default_count: info.descriptor.feature_defaults.len(),
            sha256: info.sha256,
        };
        // SAFETY: the validated output is aligned and writable for this value.
        unsafe { ptr::write(out_info, output) };
        Ok(())
    })
}

// SAFETY CONTRACT: face is live; destination is writable for capacity bytes.
#[no_mangle]
pub extern "C" fn divui_font_face_copy_family(
    face_handle: *mut DivUiFontFace,
    destination: *mut u8,
    capacity: usize,
    out_length: *mut usize,
) -> DivUiStatus {
    ffi(|| {
        let face = font_face_ref(face_handle as usize)?;
        let state = font_face_document(&face)?;
        let info = borrow_engine(&state)?.font_face_info(face.face)?;
        copy_bytes_to_c(
            info.descriptor.family.as_bytes(),
            destination,
            capacity,
            out_length,
            "font family",
        )
    })
}

// SAFETY CONTRACT: face is live; destination is writable for capacity elements.
#[no_mangle]
pub extern "C" fn divui_font_face_copy_unicode_ranges(
    face_handle: *mut DivUiFontFace,
    destination: *mut DivUiFontUnicodeRange,
    capacity: usize,
    out_count: *mut usize,
) -> DivUiStatus {
    ffi(|| {
        let face = font_face_ref(face_handle as usize)?;
        let state = font_face_document(&face)?;
        let ranges = borrow_engine(&state)?
            .font_face_info(face.face)?
            .descriptor
            .unicode_ranges
            .iter()
            .map(|range| DivUiFontUnicodeRange {
                start: range.start,
                end: range.end,
            })
            .collect::<Vec<_>>();
        copy_array_to_c(
            &ranges,
            destination,
            capacity,
            out_count,
            "font Unicode range",
        )
    })
}

// SAFETY CONTRACT: face is live; destination is writable for capacity elements.
#[no_mangle]
pub extern "C" fn divui_font_face_copy_feature_defaults(
    face_handle: *mut DivUiFontFace,
    destination: *mut DivUiFontFeatureDefault,
    capacity: usize,
    out_count: *mut usize,
) -> DivUiStatus {
    ffi(|| {
        let face = font_face_ref(face_handle as usize)?;
        let state = font_face_document(&face)?;
        let features = borrow_engine(&state)?
            .font_face_info(face.face)?
            .descriptor
            .feature_defaults
            .iter()
            .map(|feature| DivUiFontFeatureDefault {
                tag: feature.tag,
                value: feature.value,
            })
            .collect::<Vec<_>>();
        copy_array_to_c(
            &features,
            destination,
            capacity,
            out_count,
            "font feature default",
        )
    })
}

// SAFETY CONTRACT: face is a live registered font handle.
#[no_mangle]
pub extern "C" fn divui_font_face_unregister(face_handle: *mut DivUiFontFace) -> DivUiStatus {
    ffi(|| {
        let face = font_face_ref(face_handle as usize)?;
        let state = font_face_document(&face)?;
        borrow_engine_mut(&state)?.unregister_font_face(face.face)?;
        Ok(())
    })
}

// SAFETY CONTRACT: face is a live font handle owned by this thread.
#[no_mangle]
pub extern "C" fn divui_font_face_destroy(face_handle: *mut DivUiFontFace) -> DivUiStatus {
    ffi(|| {
        destroy(face_handle as usize, HandleKind::FontFace)?;
        Ok(())
    })
}

// SAFETY CONTRACT: document is live; all slices are readable for their
// lengths; `out_resource` is writable. Input bytes are copied synchronously.
#[no_mangle]
pub extern "C" fn divui_document_register_image(
    document_handle: *mut DivUiDocument,
    source: DivUiUtf8,
    mime_type: DivUiUtf8,
    sha256: DivUiUtf8,
    data: *const u8,
    byte_length: usize,
    out_resource: *mut *mut DivUiResource,
) -> DivUiStatus {
    ffi(|| {
        if out_resource.is_null() {
            return Err(invalid("out_resource is null"));
        }
        let state = document(document_handle as usize)?;
        let source = utf8(source, "resource source")?;
        let mime_type = utf8(mime_type, "resource MIME type")?;
        let sha256 = utf8(sha256, "resource hash")?;
        let data = bytes(data, byte_length)?;
        let resource =
            borrow_engine_mut(&state)?.register_image_resource(source, mime_type, sha256, data);
        write_handle(
            out_resource,
            LocalHandle::Resource(ResourceRef {
                document: Rc::downgrade(&state),
                resource,
            }),
        )
    })
}

// SAFETY CONTRACT: both handles are live; intrinsic dimensions are both zero
// (unspecified) or both finite and positive.
#[no_mangle]
pub extern "C" fn divui_element_set_image(
    element_handle: *mut DivUiElement,
    resource_handle: *mut DivUiResource,
    intrinsic_width: f32,
    intrinsic_height: f32,
) -> DivUiStatus {
    ffi(|| {
        let element = element(element_handle as usize)?;
        let state = element_document(&element)?;
        let resource = match get(resource_handle as usize, HandleKind::Resource)? {
            LocalHandle::Resource(value) => value,
            _ => unreachable!("kind checked by registry"),
        };
        let resource_document = resource.document.upgrade().ok_or_else(|| {
            ApiError::new(
                DivUiStatus::InvalidHandle,
                "resource document was destroyed",
            )
        })?;
        if !Rc::ptr_eq(&state, &resource_document) {
            return Err(ApiError::new(
                DivUiStatus::WrongDocument,
                "resource belongs to another document",
            ));
        }
        let dimensions = match (intrinsic_width, intrinsic_height) {
            (0.0, 0.0) => None,
            (width, height)
                if width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0 =>
            {
                Some((width, height))
            }
            _ => return Err(invalid("invalid intrinsic image dimensions")),
        };
        borrow_engine_mut(&state)?.set_image_resource(
            element.node,
            resource.resource,
            dimensions,
        )?;
        Ok(())
    })
}

// SAFETY CONTRACT: `resource` is a live resource handle owned by this thread.
#[no_mangle]
pub extern "C" fn divui_resource_destroy(resource: *mut DivUiResource) -> DivUiStatus {
    ffi(|| {
        destroy(resource as usize, HandleKind::Resource)?;
        Ok(())
    })
}

// SAFETY CONTRACT: `buffer` is a live buffer handle. Returned bytes remain
// readable until the buffer is destroyed and must not be mutated or freed.
#[no_mangle]
pub extern "C" fn divui_buffer_data(buffer: *const DivUiBuffer) -> *const u8 {
    ffi_value(ptr::null(), || {
        match get(buffer as usize, HandleKind::Buffer)? {
            LocalHandle::Buffer(value) => Ok(value.as_ptr()),
            _ => unreachable!("kind checked by registry"),
        }
    })
}

// SAFETY CONTRACT: `buffer` is a live buffer handle owned by this thread.
#[no_mangle]
pub extern "C" fn divui_buffer_length(buffer: *const DivUiBuffer) -> usize {
    ffi_value(0, || match get(buffer as usize, HandleKind::Buffer)? {
        LocalHandle::Buffer(value) => Ok(value.len()),
        _ => unreachable!("kind checked by registry"),
    })
}

// SAFETY CONTRACT: `buffer` is a live buffer handle owned by this thread.
#[no_mangle]
pub extern "C" fn divui_buffer_destroy(buffer: *mut DivUiBuffer) -> DivUiStatus {
    ffi(|| {
        destroy(buffer as usize, HandleKind::Buffer)?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn c_clone_subtree_rejects_bad_owners_and_preserves_live_dirty_state() {
        let document = create_document(100, 100);
        let mut root = ptr::null_mut();
        assert_eq!(divui_document_root(document, &mut root), DivUiStatus::Ok);
        let original = create_element(document, 23, root);
        assert_eq!(
            divui_element_set_attribute(original, text("type"), text("radio")),
            DivUiStatus::Ok
        );
        assert_eq!(divui_element_set_checked(original, 1), DivUiStatus::Ok);
        assert_eq!(
            divui_element_clone_subtree_v1(original, ptr::null_mut()),
            DivUiStatus::InvalidArgument
        );
        let mut clone = ptr::null_mut();
        assert_eq!(
            divui_element_clone_subtree_v1(original, &mut clone),
            DivUiStatus::Ok
        );
        let mut connected = 99;
        assert_eq!(
            divui_element_is_connected_v1(clone, &mut connected),
            DivUiStatus::Ok
        );
        assert_eq!(connected, 0);
        assert_eq!(
            divui_element_set_attribute(clone, text("checked"), text("")),
            DivUiStatus::Ok
        );
        assert_eq!(
            divui_element_remove_attribute(clone, text("checked")),
            DivUiStatus::Ok
        );
        let mut flags = 0;
        assert_eq!(
            divui_element_get_control_flags(clone, &mut flags),
            DivUiStatus::Ok
        );
        assert_ne!(flags & DIVUI_CONTROL_CHECKED, 0);
        let mut preserved = clone;
        assert_eq!(
            divui_element_clone_subtree_v1(ptr::null_mut(), &mut preserved),
            DivUiStatus::InvalidArgument
        );
        assert_eq!(preserved, clone);
        let address = original as usize;
        let wrong_thread = std::thread::spawn(move || {
            let mut output = ptr::null_mut();
            divui_element_clone_subtree_v1(address as *mut DivUiElement, &mut output)
        })
        .join()
        .unwrap();
        assert_eq!(wrong_thread, DivUiStatus::WrongThread);
        assert_eq!(divui_element_destroy(original), DivUiStatus::Ok);
        assert_eq!(
            divui_element_clone_subtree_v1(original, &mut preserved),
            DivUiStatus::InvalidHandle
        );
        assert_eq!(preserved, clone);
        assert_eq!(divui_element_destroy(clone), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(root), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
    }

    use div_style::StyleProperty;
    use std::mem::{align_of, size_of};

    fn empty_utf8() -> DivUiUtf8 {
        DivUiUtf8 {
            data: ptr::null(),
            length: 0,
        }
    }

    fn text(value: &str) -> DivUiUtf8 {
        DivUiUtf8 {
            data: value.as_ptr(),
            length: value.len(),
        }
    }

    fn document_config(width: u32, height: u32) -> DivUiDocumentConfig {
        DivUiDocumentConfig {
            struct_size: size_of::<DivUiDocumentConfig>() as u32,
            abi_version: DIVUI_ABI_VERSION,
            viewport: DivUiViewportMetrics {
                logical_width: f64::from(width),
                logical_height: f64::from(height),
                physical_width: width,
                physical_height: height,
                device_scale_factor: 1.0,
                authority: 1,
                reserved: 0,
            },
        }
    }

    fn create_document(width: u32, height: u32) -> *mut DivUiDocument {
        let mut document = ptr::null_mut();
        assert_eq!(
            divui_document_create(&document_config(width, height), &mut document),
            DivUiStatus::Ok
        );
        assert!(!document.is_null());
        document
    }

    fn create_element(
        document: *mut DivUiDocument,
        tag: i32,
        parent: *mut DivUiElement,
    ) -> *mut DivUiElement {
        let mut element = ptr::null_mut();
        assert_eq!(
            divui_element_create(document, tag, &mut element),
            DivUiStatus::Ok
        );
        if !parent.is_null() {
            assert_eq!(divui_element_append_child(parent, element), DivUiStatus::Ok);
        }
        element
    }

    fn set_length(element: *mut DivUiElement, property: i32, value: f32) -> DivUiStatus {
        divui_element_set_property(
            element,
            property,
            &DivUiStyleValue {
                tag: 1,
                reserved: 0,
                data: DivUiStylePayload {
                    length: DivUiLength { value, unit: 0 },
                },
            },
        )
    }

    fn event(event_type: u32, value: &str) -> DivUiEvent {
        DivUiEvent {
            struct_size: size_of::<DivUiEvent>() as u32,
            abi_version: DIVUI_ABI_VERSION,
            event_type,
            phase: 0,
            flags: 0,
            modifiers: 0,
            timestamp_ns: 0,
            x: 0.0,
            y: 0.0,
            delta_x: 0.0,
            delta_y: 0.0,
            key_code: 0,
            pointer_id: 0,
            text: text(value),
            target: ptr::null_mut(),
            current_target: ptr::null_mut(),
        }
    }

    fn linear_easing() -> DivUiEasing {
        DivUiEasing {
            kind: 0,
            step_position: 0,
            step_count: 0,
            reserved: 0,
            values: [0.0; 4],
        }
    }

    fn animation_options(duration_ms: f64) -> DivUiAnimationOptions {
        DivUiAnimationOptions {
            struct_size: size_of::<DivUiAnimationOptions>() as u32,
            abi_version: DIVUI_ABI_VERSION,
            delay_ms: 0.0,
            duration_ms,
            iterations: 1.0,
            playback_rate: 1.0,
            direction: 0,
            fill: 3,
            play_state: 0,
            composite: 0,
            easing: linear_easing(),
        }
    }

    fn number_keyframe(offset: f64, value: f32) -> DivUiKeyframe {
        DivUiKeyframe {
            offset,
            value: DivUiStyleValue {
                tag: 2,
                reserved: 0,
                data: DivUiStylePayload { number: value },
            },
            easing: linear_easing(),
            has_easing: 0,
            reserved: 0,
        }
    }

    #[test]
    fn frozen_layout_metadata_matches_rust() {
        assert_eq!((size_of::<DivUiUtf8>(), align_of::<DivUiUtf8>()), (16, 8));
        assert_eq!(
            (size_of::<DivUiLength>(), align_of::<DivUiLength>()),
            (8, 4)
        );
        assert_eq!((size_of::<DivUiColor>(), align_of::<DivUiColor>()), (4, 1));
        assert_eq!(
            (
                size_of::<DivUiStylePayload>(),
                align_of::<DivUiStylePayload>()
            ),
            (8, 8)
        );
        assert_eq!(
            (size_of::<DivUiStyleValue>(), align_of::<DivUiStyleValue>()),
            (16, 8)
        );
        assert_eq!(
            (size_of::<DivUiAppConfig>(), align_of::<DivUiAppConfig>()),
            (40, 8)
        );
        assert_eq!(
            (
                size_of::<DivUiViewportMetrics>(),
                align_of::<DivUiViewportMetrics>()
            ),
            (40, 8)
        );
        assert_eq!(
            (
                size_of::<DivUiDocumentConfig>(),
                align_of::<DivUiDocumentConfig>()
            ),
            (48, 8)
        );
        assert_eq!(
            (
                size_of::<DivUiScrollMetricsV1>(),
                align_of::<DivUiScrollMetricsV1>()
            ),
            (40, 8)
        );
        assert_eq!(
            (
                size_of::<DivUiFontUnicodeRange>(),
                align_of::<DivUiFontUnicodeRange>()
            ),
            (8, 4)
        );
        assert_eq!(
            (
                size_of::<DivUiFontFeatureDefault>(),
                align_of::<DivUiFontFeatureDefault>()
            ),
            (8, 4)
        );
        assert_eq!(
            (
                size_of::<DivUiFontFaceDescriptor>(),
                align_of::<DivUiFontFaceDescriptor>()
            ),
            (112, 8)
        );
        assert_eq!(
            (
                size_of::<DivUiFontFaceInfo>(),
                align_of::<DivUiFontFaceInfo>()
            ),
            (152, 8)
        );
        assert_eq!((size_of::<DivUiRect>(), align_of::<DivUiRect>()), (16, 4));
        assert_eq!(
            (size_of::<DivUiBitmap>(), align_of::<DivUiBitmap>()),
            (32, 8)
        );
        assert_eq!(
            (
                size_of::<DivUiTransformOperation>(),
                align_of::<DivUiTransformOperation>()
            ),
            (48, 4)
        );
        assert_eq!(
            (size_of::<DivUiEasing>(), align_of::<DivUiEasing>()),
            (48, 8)
        );
        assert_eq!(
            (
                size_of::<DivUiAnimationOptions>(),
                align_of::<DivUiAnimationOptions>()
            ),
            (104, 8)
        );
        assert_eq!(
            (
                size_of::<DivUiAnimationTimeline>(),
                align_of::<DivUiAnimationTimeline>()
            ),
            (40, 8)
        );
        assert_eq!(
            (size_of::<DivUiKeyframe>(), align_of::<DivUiKeyframe>()),
            (80, 8)
        );
        assert_eq!(
            (
                size_of::<DivUiAnimationState>(),
                align_of::<DivUiAnimationState>()
            ),
            (48, 8)
        );
        assert_eq!(
            (
                size_of::<DivUiAnimationEvent>(),
                align_of::<DivUiAnimationEvent>()
            ),
            (48, 8)
        );
        assert_eq!((size_of::<DivUiEvent>(), align_of::<DivUiEvent>()), (88, 8));
        assert_eq!(
            (
                size_of::<DivUiEventPropertiesV1>(),
                align_of::<DivUiEventPropertiesV1>()
            ),
            (16, 4)
        );
        assert_eq!(
            (
                size_of::<DivUiInputEventInfoV1>(),
                align_of::<DivUiInputEventInfoV1>()
            ),
            (40, 8)
        );
        assert_eq!(
            (
                size_of::<DivUiAccessibilityUpdate>(),
                align_of::<DivUiAccessibilityUpdate>()
            ),
            (40, 8)
        );
        assert_eq!(
            (
                size_of::<DivUiAccessibilitySnapshotInfo>(),
                align_of::<DivUiAccessibilitySnapshotInfo>()
            ),
            (56, 8)
        );
        assert_eq!(
            (
                size_of::<DivUiAccessibilityNodeInfo>(),
                align_of::<DivUiAccessibilityNodeInfo>()
            ),
            (120, 8)
        );
        assert_eq!(
            (
                size_of::<DivUiAccessibilityNodeState>(),
                align_of::<DivUiAccessibilityNodeState>()
            ),
            (112, 8)
        );
        assert_eq!(
            (size_of::<DivUiErrorInfo>(), align_of::<DivUiErrorInfo>()),
            (24, 8)
        );
    }

    #[test]
    fn c_font_registration_queries_and_removal_validate_lifetimes() {
        let document = create_document(64, 64);
        let family = "C application Ahem";
        let ranges = [DivUiFontUnicodeRange {
            start: 0x20,
            end: 0x7e,
        }];
        let features = [DivUiFontFeatureDefault {
            tag: *b"kern",
            value: 0,
        }];
        let descriptor = DivUiFontFaceDescriptor {
            struct_size: size_of::<DivUiFontFaceDescriptor>() as u32,
            abi_version: DIVUI_ABI_VERSION,
            family: text(family),
            face_index: 0,
            style: 2,
            style_min: -12.0,
            style_max: 18.0,
            weight_min: 300.0,
            weight_max: 700.0,
            stretch_min: 75.0,
            stretch_max: 125.0,
            unicode_ranges: ranges.as_ptr(),
            unicode_range_count: ranges.len(),
            feature_defaults: features.as_ptr(),
            feature_default_count: features.len(),
            size_adjust: 1.1,
            ascent_override: 0.8,
            descent_override: 0.2,
            line_gap_override: 0.1,
            flags: 0x0f,
            reserved: 0,
        };
        let font_bytes = include_bytes!("../../div-text/fonts/Ahem.ttf");
        let mut face = ptr::null_mut();
        assert_eq!(
            divui_document_register_font(
                document,
                font_bytes.as_ptr(),
                font_bytes.len(),
                &descriptor,
                &mut face,
            ),
            DivUiStatus::Ok
        );
        assert!(!face.is_null());

        let mut info = DivUiFontFaceInfo {
            struct_size: size_of::<DivUiFontFaceInfo>() as u32,
            abi_version: DIVUI_ABI_VERSION,
            collection_id: 0,
            face_id: 0,
            collection_generation: 0,
            byte_length: 0,
            format: 0,
            face_index: 0,
            style: 0,
            flags: 0,
            style_min: 0.0,
            style_max: 0.0,
            weight_min: 0.0,
            weight_max: 0.0,
            stretch_min: 0.0,
            stretch_max: 0.0,
            size_adjust: 0.0,
            ascent_override: 0.0,
            descent_override: 0.0,
            line_gap_override: 0.0,
            family_length: 0,
            unicode_range_count: 0,
            feature_default_count: 0,
            sha256: [0; 32],
        };
        assert_eq!(divui_font_face_get_info(face, &mut info), DivUiStatus::Ok);
        assert_ne!(info.collection_id, 0);
        assert_ne!(info.face_id, 0);
        assert_eq!(info.byte_length, font_bytes.len());
        assert_eq!(info.format, DIVUI_FONT_CONTAINER_TTF);
        assert_eq!(info.style, DIVUI_FONT_FACE_STYLE_OBLIQUE);
        assert_eq!(info.flags, 0x0f);
        assert_eq!(info.family_length, family.len());
        assert_eq!(info.unicode_range_count, 1);
        assert_eq!(info.feature_default_count, 1);
        assert_ne!(info.sha256, [0; 32]);

        let mut family_length = 0;
        assert_eq!(
            divui_font_face_copy_family(face, ptr::null_mut(), 0, &mut family_length),
            DivUiStatus::Ok
        );
        let mut copied_family = vec![0; family_length];
        assert_eq!(
            divui_font_face_copy_family(
                face,
                copied_family.as_mut_ptr(),
                copied_family.len(),
                &mut family_length,
            ),
            DivUiStatus::Ok
        );
        assert_eq!(copied_family, family.as_bytes());

        let mut range_count = 0;
        assert_eq!(
            divui_font_face_copy_unicode_ranges(face, ptr::null_mut(), 0, &mut range_count),
            DivUiStatus::Ok
        );
        let mut copied_ranges = vec![DivUiFontUnicodeRange { start: 0, end: 0 }; range_count];
        assert_eq!(
            divui_font_face_copy_unicode_ranges(
                face,
                copied_ranges.as_mut_ptr(),
                copied_ranges.len(),
                &mut range_count,
            ),
            DivUiStatus::Ok
        );
        assert_eq!(copied_ranges[0].start, ranges[0].start);
        assert_eq!(copied_ranges[0].end, ranges[0].end);

        let mut feature_count = 0;
        assert_eq!(
            divui_font_face_copy_feature_defaults(face, ptr::null_mut(), 0, &mut feature_count,),
            DivUiStatus::Ok
        );
        let mut copied_features = vec![
            DivUiFontFeatureDefault {
                tag: [0; 4],
                value: 0,
            };
            feature_count
        ];
        assert_eq!(
            divui_font_face_copy_feature_defaults(
                face,
                copied_features.as_mut_ptr(),
                copied_features.len(),
                &mut feature_count,
            ),
            DivUiStatus::Ok
        );
        assert_eq!(copied_features[0].tag, features[0].tag);
        assert_eq!(copied_features[0].value, features[0].value);

        assert_eq!(divui_font_face_unregister(face), DivUiStatus::Ok);
        assert_eq!(
            divui_font_face_get_info(face, &mut info),
            DivUiStatus::StaleHandle
        );
        assert_eq!(divui_font_face_destroy(face), DivUiStatus::Ok);
        assert_eq!(divui_font_face_destroy(face), DivUiStatus::InvalidHandle);
        assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
    }

    #[test]
    fn c_element_text_content_renders_and_matches_native_rust() {
        use div::prelude::*;

        for scale in [1.0, 1.25, 1.5, 2.0, 3.0] {
            let mut config = document_config(800, 600);
            config.viewport.device_scale_factor = scale;
            // Logical dimensions are authoritative; derive physical dimensions
            // at this scale instead of retaining the helper's scale-1 values.
            config.viewport.physical_width = 0;
            config.viewport.physical_height = 0;
            let mut c_document = ptr::null_mut();
            assert_eq!(
                divui_document_create(&config, &mut c_document),
                DivUiStatus::Ok
            );
            let mut root = ptr::null_mut();
            assert_eq!(divui_document_root(c_document, &mut root), DivUiStatus::Ok);
            let c_text = create_element(c_document, 0, root);

            let descriptor = DivUiFontFaceDescriptor {
                struct_size: size_of::<DivUiFontFaceDescriptor>() as u32,
                abi_version: DIVUI_ABI_VERSION,
                family: text("Ahem"),
                face_index: 0,
                style: DIVUI_FONT_FACE_STYLE_NORMAL,
                style_min: 0.0,
                style_max: 0.0,
                weight_min: 400.0,
                weight_max: 400.0,
                stretch_min: 100.0,
                stretch_max: 100.0,
                unicode_ranges: ptr::null(),
                unicode_range_count: 0,
                feature_defaults: ptr::null(),
                feature_default_count: 0,
                size_adjust: 0.0,
                ascent_override: 0.0,
                descent_override: 0.0,
                line_gap_override: 0.0,
                flags: 0,
                reserved: 0,
            };
            let bytes = include_bytes!("../../div-text/fonts/Ahem.ttf");
            let mut face = ptr::null_mut();
            assert_eq!(
                divui_document_register_font(
                    c_document,
                    bytes.as_ptr(),
                    bytes.len(),
                    &descriptor,
                    &mut face,
                ),
                DivUiStatus::Ok
            );
            let mut family = ptr::null_mut();
            assert_eq!(
                divui_font_family_create(text("Ahem"), 0, &mut family),
                DivUiStatus::Ok
            );
            assert_eq!(
                divui_element_set_property(
                    c_text,
                    StyleProperty::FontFamily as i32,
                    &DivUiStyleValue {
                        tag: 6,
                        reserved: 0,
                        data: DivUiStylePayload { compound: family },
                    },
                ),
                DivUiStatus::Ok
            );
            assert_eq!(divui_style_compound_destroy(family), DivUiStatus::Ok);
            for (property, literal) in [
                (StyleProperty::Position, "absolute"),
                (StyleProperty::Left, "20px"),
                (StyleProperty::Top, "20px"),
                (StyleProperty::FontSize, "20px"),
                (StyleProperty::LineHeight, "1"),
            ] {
                let mut value = std::mem::MaybeUninit::<DivUiStyleValue>::uninit();
                assert_eq!(
                    divui_style_value_parse(property as i32, text(literal), value.as_mut_ptr()),
                    DivUiStatus::Ok
                );
                // SAFETY: the successful constructor initializes the value.
                let value = unsafe { value.assume_init() };
                assert_eq!(
                    divui_element_set_property(c_text, property as i32, &value),
                    DivUiStatus::Ok
                );
                if value.tag == 6 {
                    // SAFETY: the tag selects this initialized union member.
                    assert_eq!(
                        divui_style_compound_destroy(unsafe { value.data.compound } as *mut _),
                        DivUiStatus::Ok
                    );
                }
            }

            let rust_document = div::Document::with_font_collection(
                ViewportMetrics::from_logical_size(800.0, 600.0, scale).unwrap(),
                FontCollection::deterministic_test(),
            )
            .unwrap();
            let rust_text = div::Element::create(&rust_document, "div").unwrap();
            rust_text.set_position(Position::Absolute).unwrap();
            rust_text.set_left(Length::px(20.0)).unwrap();
            rust_text.set_top(Length::px(20.0)).unwrap();
            rust_text
                .set_font_family(FontFamilyList::single("Ahem"))
                .unwrap();
            rust_text.set_font_size(LengthValue::px(20.0)).unwrap();
            rust_text.set_line_height(LineHeight::Number(1.0)).unwrap();
            rust_document.body().append_child(&rust_text).unwrap();
            for content in ["X", "XX", "", "X"] {
                rust_text.set_text(content).unwrap();
                assert_eq!(
                    divui_element_set_text(c_text, text(content)),
                    DivUiStatus::Ok
                );
                let mut actual = DivUiRect::default();
                assert_eq!(
                    divui_element_get_bounds(c_text, &mut actual),
                    DivUiStatus::Ok
                );
                let expected = rust_text.bounding_rect().unwrap().unwrap();
                assert_eq!(
                    (actual.x, actual.y, actual.width, actual.height),
                    (expected.x, expected.y, expected.width, expected.height),
                    "C text setter must create authored text children: scale={scale}, text={content:?}"
                );
            }
            assert_eq!(divui_element_destroy(c_text), DivUiStatus::Ok);
            assert_eq!(divui_element_destroy(root), DivUiStatus::Ok);
            assert_eq!(divui_font_face_destroy(face), DivUiStatus::Ok);
            assert_eq!(divui_document_destroy(c_document), DivUiStatus::Ok);
        }
    }

    #[test]
    fn c_font_metadata_matches_pinned_multiformat_fixtures() {
        fn hash(hex: &str) -> [u8; 32] {
            let mut result = [0_u8; 32];
            for (index, byte) in result.iter_mut().enumerate() {
                *byte = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).unwrap();
            }
            result
        }

        let fixtures: &[(&str, &[u8], u32, &str)] = &[
            (
                "C certification TTF",
                include_bytes!("../../div-text/fonts/certification/fixture.ttf"),
                DIVUI_FONT_CONTAINER_TTF,
                "b719ecb31c5b21fc573c03f6421c74ac63c271a5a3ff841e34f9705fb94b8448",
            ),
            (
                "C certification OTF",
                include_bytes!("../../div-text/fonts/certification/fixture.otf"),
                DIVUI_FONT_CONTAINER_OTF,
                "235f7207a202026a0a73c38c64713d58eace082bdf605f5abd2a28166fab61aa",
            ),
            (
                "C certification WOFF",
                include_bytes!("../../div-text/fonts/certification/fixture.woff"),
                DIVUI_FONT_CONTAINER_WOFF,
                "4e0e5135fa60f01e456e74ea50af23537d39cfc7822ab01dfa499a6efd8544e0",
            ),
            (
                "C certification WOFF2",
                include_bytes!("../../div-text/fonts/certification/fixture.woff2"),
                DIVUI_FONT_CONTAINER_WOFF2,
                "3626eba547294501c8a4d662c7d9ea3b49734409a4c5a1ccf12fa86429b1687e",
            ),
            (
                "C certification TTC",
                include_bytes!("../../div-text/fonts/certification/fixture.ttc"),
                DIVUI_FONT_CONTAINER_COLLECTION,
                "29456016c3d05578b3702eb38258f2872e82048c811ae7e5927406ec8048dc55",
            ),
            (
                "C certification OTC",
                include_bytes!("../../div-text/fonts/certification/fixture.otc"),
                DIVUI_FONT_CONTAINER_COLLECTION,
                "d646722927f94b620e35e3ed3a99ad34e856b400dd2fb191a51d3d357a97d216",
            ),
        ];
        let document = create_document(64, 64);
        for (family, bytes, expected_format, expected_hash) in fixtures {
            let descriptor = DivUiFontFaceDescriptor {
                struct_size: size_of::<DivUiFontFaceDescriptor>() as u32,
                abi_version: DIVUI_ABI_VERSION,
                family: text(family),
                face_index: 0,
                style: DIVUI_FONT_FACE_STYLE_NORMAL,
                style_min: 0.0,
                style_max: 0.0,
                weight_min: 400.0,
                weight_max: 400.0,
                stretch_min: 100.0,
                stretch_max: 100.0,
                unicode_ranges: ptr::null(),
                unicode_range_count: 0,
                feature_defaults: ptr::null(),
                feature_default_count: 0,
                size_adjust: 0.0,
                ascent_override: 0.0,
                descent_override: 0.0,
                line_gap_override: 0.0,
                flags: 0,
                reserved: 0,
            };
            let mut face = ptr::null_mut();
            assert_eq!(
                divui_document_register_font(
                    document,
                    bytes.as_ptr(),
                    bytes.len(),
                    &descriptor,
                    &mut face,
                ),
                DivUiStatus::Ok,
                "{family}",
            );
            let mut info = DivUiFontFaceInfo {
                struct_size: size_of::<DivUiFontFaceInfo>() as u32,
                abi_version: DIVUI_ABI_VERSION,
                collection_id: 0,
                face_id: 0,
                collection_generation: 0,
                byte_length: 0,
                format: 0,
                face_index: u32::MAX,
                style: 0,
                flags: 0,
                style_min: 0.0,
                style_max: 0.0,
                weight_min: 0.0,
                weight_max: 0.0,
                stretch_min: 0.0,
                stretch_max: 0.0,
                size_adjust: 0.0,
                ascent_override: 0.0,
                descent_override: 0.0,
                line_gap_override: 0.0,
                family_length: 0,
                unicode_range_count: 0,
                feature_default_count: 0,
                sha256: [0; 32],
            };
            assert_eq!(divui_font_face_get_info(face, &mut info), DivUiStatus::Ok);
            assert_eq!(info.format, *expected_format, "{family}");
            assert_eq!(info.face_index, 0, "{family}");
            assert_eq!(info.byte_length, bytes.len(), "{family}");
            assert_eq!(info.sha256, hash(expected_hash), "{family}");
            assert_eq!(divui_font_face_unregister(face), DivUiStatus::Ok);
            assert_eq!(divui_font_face_destroy(face), DivUiStatus::Ok);
        }
        assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
    }

    #[test]
    fn c_animation_api_samples_controls_and_reports_events() {
        let document = create_document(100, 100);
        let mut root = ptr::null_mut();
        assert_eq!(divui_document_root(document, &mut root), DivUiStatus::Ok);
        let element = create_element(document, 1, root);
        let keyframes = [number_keyframe(0.0, 0.0), number_keyframe(1.0, 1.0)];
        let options = animation_options(100.0);
        let mut animation_id = 0;
        assert_eq!(
            divui_element_animate(
                element,
                StyleProperty::Opacity as i32,
                keyframes.as_ptr(),
                keyframes.len(),
                &options,
                ptr::null(),
                &mut animation_id,
            ),
            DivUiStatus::Ok
        );
        assert_ne!(animation_id, 0);
        let mut animating = 0;
        assert_eq!(
            divui_document_is_animating(document, &mut animating),
            DivUiStatus::Ok
        );
        assert_eq!(animating, 1);
        assert_eq!(
            divui_document_set_animation_time(document, 50.0),
            DivUiStatus::Ok
        );
        let mut state = DivUiAnimationState {
            struct_size: size_of::<DivUiAnimationState>() as u32,
            abi_version: DIVUI_ABI_VERSION,
            animation_id: 0,
            current_time_ms: 0.0,
            iteration: 0,
            property: 0,
            play_state: 0,
            phase: 0,
            finished: 0,
            reserved: [0; 3],
        };
        assert_eq!(
            divui_document_animation_get_state(document, animation_id, &mut state),
            DivUiStatus::Ok
        );
        assert_eq!(state.current_time_ms, 50.0);
        assert_eq!(state.phase, 1);
        assert_eq!(
            divui_document_animation_pause(document, animation_id),
            DivUiStatus::Ok
        );
        assert_eq!(
            divui_document_animation_seek(document, animation_id, 100.0),
            DivUiStatus::Ok
        );
        assert_eq!(
            divui_document_animation_get_state(document, animation_id, &mut state),
            DivUiStatus::Ok
        );
        // Seeking a paused animation to its endpoint keeps it paused. Explicit
        // finish resumes its directional endpoint, as in Chromium Animation.
        assert_eq!(state.current_time_ms, 100.0);
        assert_eq!(state.play_state, 1);
        assert_eq!(state.finished, 0);
        assert_eq!(
            divui_document_animation_finish(document, animation_id),
            DivUiStatus::Ok
        );
        assert_eq!(
            divui_document_animation_get_state(document, animation_id, &mut state),
            DivUiStatus::Ok
        );
        assert_eq!(state.finished, 1);
        let mut output_event = DivUiAnimationEvent {
            struct_size: size_of::<DivUiAnimationEvent>() as u32,
            abi_version: DIVUI_ABI_VERSION,
            animation_id: 0,
            kind: 0,
            property: 0,
            elapsed_time_ms: 0.0,
            iteration: 0,
            target: ptr::null_mut(),
        };
        let mut has_event = 0;
        assert_eq!(
            divui_document_take_animation_event(document, &mut output_event, &mut has_event),
            DivUiStatus::Ok
        );
        assert_eq!(has_event, 1);
        assert_eq!(output_event.animation_id, animation_id);
        assert_eq!(output_event.property, StyleProperty::Opacity as i32);
        assert_eq!(
            divui_document_animation_cancel(document, animation_id),
            DivUiStatus::Ok
        );
        assert_eq!(divui_element_destroy(element), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(root), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
    }

    #[test]
    fn malformed_inputs_report_structured_thread_local_errors() {
        assert_eq!(
            divui_document_create(ptr::null(), ptr::null_mut()),
            DivUiStatus::InvalidArgument
        );
        let mut info = DivUiErrorInfo {
            struct_size: size_of::<DivUiErrorInfo>() as u32,
            abi_version: DIVUI_ABI_VERSION,
            status: 0,
            detail: 0,
            message_length: 0,
        };
        assert_eq!(divui_error_get_last(&mut info), DivUiStatus::Ok);
        assert_eq!(info.status, DivUiStatus::InvalidArgument as i32);
        let mut length = 0;
        assert_eq!(
            divui_error_copy_message(ptr::null_mut(), 0, &mut length),
            DivUiStatus::Ok
        );
        let mut message = vec![0; length];
        assert_eq!(
            divui_error_copy_message(message.as_mut_ptr(), message.len(), &mut length),
            DivUiStatus::Ok
        );
        assert!(std::str::from_utf8(&message).unwrap().contains("config"));

        let mut bad = document_config(10, 10);
        bad.abi_version = 1;
        let mut output = ptr::null_mut();
        assert_eq!(
            divui_document_create(&bad, &mut output),
            DivUiStatus::AbiMismatch
        );
    }

    #[test]
    fn typed_tree_renders_and_buffers_have_explicit_lifetimes() {
        let document = create_document(64, 64);
        let mut root = ptr::null_mut();
        assert_eq!(divui_document_root(document, &mut root), DivUiStatus::Ok);
        let div = create_element(document, 0, root);
        assert_eq!(set_length(div, 4, 32.0), DivUiStatus::Ok);
        assert_eq!(set_length(div, 5, 32.0), DivUiStatus::Ok);
        assert_eq!(
            divui_element_set_property(
                div,
                20,
                &DivUiStyleValue {
                    tag: 4,
                    reserved: 0,
                    data: DivUiStylePayload {
                        color: DivUiColor {
                            red: 255,
                            green: 0,
                            blue: 0,
                            alpha: 255,
                        },
                    },
                },
            ),
            DivUiStatus::Ok
        );
        let mut bitmap = DivUiBitmap {
            struct_size: size_of::<DivUiBitmap>() as u32,
            abi_version: DIVUI_ABI_VERSION,
            width: 0,
            height: 0,
            stride: 0,
            pixels: ptr::null_mut(),
        };
        assert_eq!(
            divui_document_render_rgba(document, &mut bitmap),
            DivUiStatus::Ok
        );
        assert_eq!((bitmap.width, bitmap.height, bitmap.stride), (64, 64, 256));
        assert_eq!(divui_buffer_length(bitmap.pixels), 64 * 64 * 4);
        assert!(!divui_buffer_data(bitmap.pixels).is_null());
        assert_eq!(divui_buffer_destroy(bitmap.pixels), DivUiStatus::Ok);
        assert_eq!(divui_buffer_length(bitmap.pixels), 0);

        let mut png = ptr::null_mut();
        assert_eq!(
            divui_document_render_png(document, &mut png),
            DivUiStatus::Ok
        );
        let length = divui_buffer_length(png);
        assert!(length > 8);
        // SAFETY: the buffer API promises `length` readable bytes while `png` is live.
        let png_bytes = unsafe { std::slice::from_raw_parts(divui_buffer_data(png), length) };
        assert_eq!(&png_bytes[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(divui_buffer_destroy(png), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(div), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(root), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
    }

    #[test]
    fn rust_and_c_paths_produce_identical_headless_pixels() {
        // Compare the consuming Rust and C application APIs, including their
        // native element defaults. Raw Engine construction intentionally keeps
        // CSS initial values for callers installing a complete resolved style.
        let rust_document = div::Document::new(64, 64).unwrap();
        let direct = div::Element::create(&rust_document, "div").unwrap();
        rust_document.body().append_child(&direct).unwrap();
        direct
            .set_property(
                div_style::StyleProperty::Width,
                div_style::LengthValue::px(32.0).into(),
            )
            .unwrap();
        direct
            .set_property(
                div_style::StyleProperty::Height,
                div_style::LengthValue::px(32.0).into(),
            )
            .unwrap();
        direct
            .set_property(div_style::StyleProperty::BackgroundColor, Color::RED.into())
            .unwrap();
        let expected = rust_document.render_to_bitmap().unwrap().pixels().to_vec();

        let document = create_document(64, 64);
        let mut root = ptr::null_mut();
        assert_eq!(divui_document_root(document, &mut root), DivUiStatus::Ok);
        let div = create_element(document, 0, root);
        assert_eq!(set_length(div, 4, 32.0), DivUiStatus::Ok);
        assert_eq!(set_length(div, 5, 32.0), DivUiStatus::Ok);
        let red = DivUiStyleValue {
            tag: 4,
            reserved: 0,
            data: DivUiStylePayload {
                color: DivUiColor {
                    red: 255,
                    green: 0,
                    blue: 0,
                    alpha: 255,
                },
            },
        };
        assert_eq!(divui_element_set_property(div, 20, &red), DivUiStatus::Ok);
        let mut bitmap = DivUiBitmap {
            struct_size: size_of::<DivUiBitmap>() as u32,
            abi_version: DIVUI_ABI_VERSION,
            width: 0,
            height: 0,
            stride: 0,
            pixels: ptr::null_mut(),
        };
        assert_eq!(
            divui_document_render_rgba(document, &mut bitmap),
            DivUiStatus::Ok
        );
        let length = divui_buffer_length(bitmap.pixels);
        // SAFETY: the live buffer exposes exactly `length` immutable bytes.
        let actual =
            unsafe { std::slice::from_raw_parts(divui_buffer_data(bitmap.pixels), length) };
        assert_eq!(actual, expected);
        assert_eq!(divui_buffer_destroy(bitmap.pixels), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(div), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(root), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
    }

    #[test]
    fn c_scroll_metrics_validate_output_headers_and_ownership() {
        let document_handle = create_document(32, 32);
        let mut root = ptr::null_mut();
        assert_eq!(
            divui_document_root(document_handle, &mut root),
            DivUiStatus::Ok
        );
        let mut output = DivUiScrollMetricsV1 {
            struct_size: size_of::<DivUiScrollMetricsV1>() as u32,
            abi_version: DIVUI_ABI_VERSION,
            client_width: -1.0,
            client_height: -1.0,
            scroll_width: -1.0,
            scroll_height: -1.0,
        };
        let initial = output;
        let mut found = 55;
        assert_eq!(
            divui_element_get_scroll_metrics_v1(root, ptr::null_mut(), &mut found),
            DivUiStatus::InvalidArgument
        );
        assert_eq!(
            divui_element_get_scroll_metrics_v1(root, &mut output, ptr::null_mut()),
            DivUiStatus::InvalidArgument
        );
        output.abi_version = 1;
        let wrong_version = output;
        assert_eq!(
            divui_element_get_scroll_metrics_v1(root, &mut output, &mut found),
            DivUiStatus::AbiMismatch
        );
        assert_eq!(output, wrong_version);
        assert_eq!(found, 55);
        output = initial;
        let mut short_header = [8_u32, DIVUI_ABI_VERSION];
        assert_eq!(
            divui_element_get_scroll_metrics_v1(root, short_header.as_mut_ptr().cast(), &mut found),
            DivUiStatus::InvalidArgument
        );
        assert_eq!(short_header, [8, DIVUI_ABI_VERSION]);
        assert_eq!(found, 55);
        let state = document(document_handle as usize).unwrap();
        let held = borrow_engine(&state).unwrap();
        assert_eq!(
            divui_element_get_scroll_metrics_v1(root, &mut output, &mut found),
            DivUiStatus::Reentrant
        );
        assert_eq!(output, initial);
        assert_eq!(found, 55);
        drop(held);
        drop(state);

        let address = root as usize;
        let wrong_thread = std::thread::spawn(move || {
            let mut output = initial;
            let mut found = 55;
            let status = divui_element_get_scroll_metrics_v1(
                address as *mut DivUiElement,
                &mut output,
                &mut found,
            );
            assert_eq!(output, initial);
            assert_eq!(found, 55);
            status
        })
        .join()
        .unwrap();
        assert_eq!(wrong_thread, DivUiStatus::WrongThread);
        assert_eq!(divui_document_destroy(document_handle), DivUiStatus::Ok);
        assert_eq!(
            divui_element_get_scroll_metrics_v1(root, &mut output, &mut found),
            DivUiStatus::InvalidHandle
        );
        assert_eq!(output, initial);
        assert_eq!(found, 55);
        assert_eq!(divui_element_destroy(root), DivUiStatus::Ok);
    }

    #[test]
    fn c_scroll_metrics_preserve_larger_caller_storage_and_absent_boxes() {
        #[repr(C)]
        struct Extended {
            metrics: DivUiScrollMetricsV1,
            tail: u64,
        }
        let document = create_document(80, 50);
        // The document element: its client and scroll sizes are the
        // viewport's.
        let mut root = ptr::null_mut();
        assert_eq!(divui_document_element(document, &mut root), DivUiStatus::Ok);
        let mut output = Extended {
            metrics: DivUiScrollMetricsV1 {
                struct_size: size_of::<Extended>() as u32,
                abi_version: DIVUI_ABI_VERSION,
                client_width: -1.0,
                client_height: -1.0,
                scroll_width: -1.0,
                scroll_height: -1.0,
            },
            tail: 0xdead_beef_1234_5678,
        };
        let mut found = 0;
        assert_eq!(
            divui_element_get_scroll_metrics_v1(root, &mut output.metrics, &mut found),
            DivUiStatus::Ok
        );
        assert_eq!(found, 1);
        assert_eq!(output.metrics.client_width, 80.0);
        assert_eq!(output.metrics.client_height, 50.0);
        assert_eq!(output.metrics.scroll_width, 80.0);
        assert_eq!(output.metrics.scroll_height, 50.0);
        assert_eq!(output.metrics.struct_size, size_of::<Extended>() as u32);
        assert_eq!(output.tail, 0xdead_beef_1234_5678);
        let owned = output.metrics;
        let detached = create_element(document, 0, ptr::null_mut());
        assert_eq!(
            divui_element_get_scroll_metrics_v1(detached, &mut output.metrics, &mut found),
            DivUiStatus::Ok
        );
        assert_eq!(found, 0);
        assert_eq!(output.metrics.client_width, 0.0);
        assert_eq!(output.metrics.client_height, 0.0);
        assert_eq!(output.metrics.scroll_width, 0.0);
        assert_eq!(output.metrics.scroll_height, 0.0);
        assert_eq!(output.tail, 0xdead_beef_1234_5678);
        assert_eq!(divui_element_remove(detached), DivUiStatus::Ok);
        let absent = output.metrics;
        assert_eq!(
            divui_element_get_scroll_metrics_v1(detached, &mut output.metrics, &mut found),
            DivUiStatus::StaleHandle
        );
        assert_eq!(output.metrics, absent);
        assert_eq!(found, 0);
        assert_eq!(divui_element_destroy(detached), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(root), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
        assert_eq!(owned.client_width, 80.0);
        assert_eq!(owned.client_height, 50.0);
    }

    #[test]
    fn app_and_document_handles_have_independent_explicit_lifetimes() {
        let title = "Open\0UI";
        let config = DivUiAppConfig {
            struct_size: size_of::<DivUiAppConfig>() as u32,
            abi_version: DIVUI_ABI_VERSION,
            title: text(title),
            width: 80,
            height: 40,
            backend: 2,
            reserved: 0,
        };
        let mut app = ptr::null_mut();
        assert_eq!(divui_app_create(&config, &mut app), DivUiStatus::Ok);
        let mut document = ptr::null_mut();
        assert_eq!(divui_app_document(app, &mut document), DivUiStatus::Ok);
        assert_eq!(divui_app_destroy(app), DivUiStatus::Ok);
        assert_eq!(divui_document_update(document), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
    }

    #[test]
    fn c_id_lookup_returns_owned_attached_element_handles() {
        let document = create_document(64, 64);
        let mut root = ptr::null_mut();
        assert_eq!(divui_document_root(document, &mut root), DivUiStatus::Ok);
        let child = create_element(document, 0, root);
        assert_eq!(
            divui_element_set_attribute(child, text("id"), text("control")),
            DivUiStatus::Ok
        );

        let mut found = ptr::null_mut();
        assert_eq!(
            divui_document_element_by_id(document, text("control"), &mut found),
            DivUiStatus::Ok
        );
        assert!(!found.is_null());
        assert_ne!(found, child);
        assert_eq!(divui_element_detach(found), DivUiStatus::Ok);

        let mut missing = found;
        assert_eq!(
            divui_document_element_by_id(document, text("control"), &mut missing),
            DivUiStatus::Ok
        );
        assert!(missing.is_null());
        assert_eq!(divui_element_append_child(root, child), DivUiStatus::Ok);
        assert_eq!(
            divui_document_element_by_id(document, text("control"), &mut missing),
            DivUiStatus::Ok
        );
        assert!(!missing.is_null());

        assert_eq!(divui_element_destroy(found), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(missing), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(child), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(root), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
    }

    #[test]
    fn ownership_generation_and_value_tags_are_validated() {
        let first = create_document(32, 32);
        let second = create_document(32, 32);
        let first_element = create_element(first, 0, ptr::null_mut());
        let second_element = create_element(second, 0, ptr::null_mut());
        assert_eq!(
            divui_element_append_child(first_element, second_element),
            DivUiStatus::WrongDocument
        );
        let wrong = DivUiStyleValue {
            tag: 2,
            reserved: 0,
            data: DivUiStylePayload { number: 12.0 },
        };
        assert_eq!(
            divui_element_set_property(first_element, 4, &wrong),
            DivUiStatus::WrongValueType
        );
        assert_eq!(divui_element_remove(first_element), DivUiStatus::Ok);
        assert_eq!(set_length(first_element, 4, 1.0), DivUiStatus::StaleHandle);
        assert_eq!(divui_element_destroy(first_element), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(second_element), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(first), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(second), DivUiStatus::Ok);
    }

    #[test]
    fn detached_c_nodes_keep_their_handles_until_explicit_removal() {
        let document = create_document(64, 64);
        let mut root = ptr::null_mut();
        assert_eq!(divui_document_root(document, &mut root), DivUiStatus::Ok);
        let parent = create_element(document, 0, root);
        let child = create_element(document, 0, parent);
        let mut text_node = ptr::null_mut();
        assert_eq!(
            divui_text_create(document, text("native"), &mut text_node),
            DivUiStatus::Ok
        );
        assert_eq!(
            divui_element_append_child(parent, text_node),
            DivUiStatus::Ok
        );

        assert_eq!(divui_element_detach(parent), DivUiStatus::Ok);
        assert_eq!(divui_element_detach(parent), DivUiStatus::Ok);
        assert_eq!(set_length(child, 4, 20.0), DivUiStatus::Ok);
        assert_eq!(divui_element_detach(text_node), DivUiStatus::Ok);
        assert_eq!(
            divui_element_append_child(parent, text_node),
            DivUiStatus::Ok
        );
        assert_eq!(divui_element_append_child(root, parent), DivUiStatus::Ok);
        assert_eq!(divui_element_remove(parent), DivUiStatus::Ok);
        assert_eq!(set_length(child, 4, 30.0), DivUiStatus::StaleHandle);

        assert_eq!(divui_element_destroy(text_node), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(child), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(parent), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(root), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
    }

    #[test]
    fn transactions_and_compound_types_are_checked() {
        let document = create_document(32, 32);
        assert_eq!(
            divui_document_end_update(document),
            DivUiStatus::InvalidState
        );
        assert_eq!(divui_document_begin_update(document), DivUiStatus::Ok);
        assert_eq!(divui_document_update(document), DivUiStatus::InvalidState);
        assert_eq!(divui_document_end_update(document), DivUiStatus::Ok);

        let element = create_element(document, 0, ptr::null_mut());
        let edges = [DivUiLength {
            value: 2.0,
            unit: 0,
        }; 4];
        let mut compound = ptr::null_mut();
        assert_eq!(
            divui_edges_create(edges.as_ptr(), &mut compound),
            DivUiStatus::Ok
        );
        let compound_value = DivUiStyleValue {
            tag: 6,
            reserved: 0,
            data: DivUiStylePayload { compound },
        };
        assert_eq!(
            divui_element_set_property(element, 15, &compound_value),
            DivUiStatus::Ok
        );
        assert_eq!(
            divui_element_set_property(element, 37, &compound_value),
            DivUiStatus::WrongValueType
        );
        assert_eq!(divui_style_compound_destroy(compound), DivUiStatus::Ok);
        assert_eq!(
            divui_element_set_property(element, 15, &compound_value),
            DivUiStatus::InvalidHandle
        );
        assert_eq!(divui_element_destroy(element), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
    }

    struct CallbackData {
        code: i32,
        log: *mut Vec<i32>,
        mutate: *mut DivUiElement,
    }

    unsafe extern "C" fn record_event(event: *mut DivUiEvent, user_data: *mut c_void) {
        // SAFETY: the test keeps both stack allocations alive through dispatch.
        let data = unsafe { &mut *(user_data as *mut CallbackData) };
        // SAFETY: dispatch supplies a live event for the callback duration.
        let event = unsafe { &mut *event };
        // SAFETY: `log` points to the live test vector and callbacks are synchronous.
        unsafe { &mut *data.log }.push(data.code * 10 + event.phase as i32);
        if !data.mutate.is_null() {
            assert_eq!(
                divui_element_set_text(data.mutate, text("updated")),
                DivUiStatus::Ok
            );
        }
    }

    #[test]
    fn event_order_is_deterministic_and_callbacks_can_reenter() {
        let document = create_document(32, 32);
        let mut root = ptr::null_mut();
        assert_eq!(divui_document_root(document, &mut root), DivUiStatus::Ok);
        let target = create_element(document, 24, root);
        let mut log = Vec::new();
        let mut capture = CallbackData {
            code: 1,
            log: &mut log,
            mutate: ptr::null_mut(),
        };
        let mut at_target = CallbackData {
            code: 2,
            log: &mut log,
            mutate: target,
        };
        let mut bubble = CallbackData {
            code: 3,
            log: &mut log,
            mutate: ptr::null_mut(),
        };
        let mut first_listener = ptr::null_mut();
        let mut second_listener = ptr::null_mut();
        let mut third_listener = ptr::null_mut();
        assert_eq!(
            divui_element_add_event_listener(
                root,
                4,
                1,
                Some(record_event),
                &mut capture as *mut _ as *mut c_void,
                &mut first_listener,
            ),
            DivUiStatus::Ok
        );
        assert_eq!(
            divui_element_add_event_listener(
                target,
                4,
                0,
                Some(record_event),
                &mut at_target as *mut _ as *mut c_void,
                &mut second_listener,
            ),
            DivUiStatus::Ok
        );
        assert_eq!(
            divui_element_add_event_listener(
                root,
                4,
                0,
                Some(record_event),
                &mut bubble as *mut _ as *mut c_void,
                &mut third_listener,
            ),
            DivUiStatus::Ok
        );
        let mut event = DivUiEvent {
            struct_size: size_of::<DivUiEvent>() as u32,
            abi_version: DIVUI_ABI_VERSION,
            event_type: 4,
            phase: 0,
            flags: 0,
            modifiers: 0,
            timestamp_ns: 7,
            x: 1.0,
            y: 1.0,
            delta_x: 0.0,
            delta_y: 0.0,
            key_code: 0,
            pointer_id: 0,
            text: empty_utf8(),
            target: ptr::null_mut(),
            current_target: ptr::null_mut(),
        };
        assert_eq!(
            divui_document_dispatch_event(document, target, &mut event),
            DivUiStatus::Ok
        );
        assert_eq!(log, [11, 22, 33]);
        assert_eq!(event.target, target);
        assert!(event.current_target.is_null());
        assert_eq!(divui_listener_destroy(first_listener), DivUiStatus::Ok);
        assert_eq!(divui_listener_destroy(second_listener), DivUiStatus::Ok);
        assert_eq!(divui_listener_destroy(third_listener), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(target), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(root), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
    }

    #[test]
    fn c_events_hit_testing_and_control_state_share_engine_defaults() {
        let document = create_document(100, 100);
        let mut root = ptr::null_mut();
        assert_eq!(divui_document_root(document, &mut root), DivUiStatus::Ok);
        let checkbox = create_element(document, 23, root);
        assert_eq!(
            divui_element_set_property(
                checkbox,
                1,
                &DivUiStyleValue {
                    tag: 5,
                    reserved: 0,
                    data: DivUiStylePayload { enum_value: 2 },
                },
            ),
            DivUiStatus::Ok
        );
        assert_eq!(set_length(checkbox, 4, 40.0), DivUiStatus::Ok);
        assert_eq!(set_length(checkbox, 5, 40.0), DivUiStatus::Ok);
        assert_eq!(
            divui_element_set_attribute(checkbox, text("type"), text("checkbox")),
            DivUiStatus::Ok
        );
        let mut click = event(4, "");
        assert_eq!(
            divui_document_dispatch_event(document, checkbox, &mut click),
            DivUiStatus::Ok
        );
        let mut flags = 0;
        assert_eq!(
            divui_element_get_control_flags(checkbox, &mut flags),
            DivUiStatus::Ok
        );
        assert_ne!(flags & DIVUI_CONTROL_CHECKED, 0);

        assert_eq!(divui_element_set_checked(checkbox, 0), DivUiStatus::Ok);
        let mut pointer = event(1, "");
        pointer.x = 10.0;
        pointer.y = 10.0;
        pointer.pointer_id = 7;
        assert_eq!(
            divui_document_dispatch_pointer_event(document, &mut pointer),
            DivUiStatus::Ok
        );
        pointer.event_type = 2;
        assert_eq!(
            divui_document_dispatch_pointer_event(document, &mut pointer),
            DivUiStatus::Ok
        );
        assert_eq!(
            divui_element_get_control_flags(checkbox, &mut flags),
            DivUiStatus::Ok
        );
        assert_ne!(flags & DIVUI_CONTROL_CHECKED, 0);

        let mut hit = ptr::null_mut();
        assert_eq!(
            divui_document_hit_test(document, 10.0, 10.0, &mut hit),
            DivUiStatus::Ok
        );
        assert_eq!(hit, checkbox);

        let input = create_element(document, 23, root);
        assert_eq!(
            divui_element_set_control_value(input, text("a👩‍💻")),
            DivUiStatus::Ok
        );
        assert_eq!(divui_element_set_selection(input, 1, 1), DivUiStatus::Ok);
        let mut input_event = event(8, "b");
        assert_eq!(
            divui_document_dispatch_event(document, input, &mut input_event),
            DivUiStatus::Ok
        );
        let mut value_length = 0;
        assert_eq!(
            divui_element_copy_control_value(input, ptr::null_mut(), 0, &mut value_length),
            DivUiStatus::Ok
        );
        let mut value = vec![0; value_length];
        assert_eq!(
            divui_element_copy_control_value(
                input,
                value.as_mut_ptr(),
                value.len(),
                &mut value_length,
            ),
            DivUiStatus::Ok
        );
        assert_eq!(std::str::from_utf8(&value).unwrap(), "ab👩‍💻");

        assert_eq!(divui_element_destroy(input), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(checkbox), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(root), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
    }

    #[test]
    fn completed_input_notifications_discard_c_cancellation_in_each_callback() {
        #[derive(Default)]
        struct Seen {
            attempts: usize,
            later_flags: Vec<u32>,
        }
        unsafe extern "C" fn cancel(event: *mut DivUiEvent, data: *mut c_void) {
            // SAFETY: the synchronous test dispatch provides a writable event
            // and the registered Seen value stays live until listener teardown.
            let (seen, event) = unsafe { (&mut *(data as *mut Seen), &mut *event) };
            seen.attempts += 1;
            event.flags |= DIVUI_EVENT_FLAG_DEFAULT_PREVENTED;
        }
        unsafe extern "C" fn observe(event: *mut DivUiEvent, data: *mut c_void) {
            // SAFETY: these pointers obey the same test callback lifetime.
            let (seen, event) = unsafe { (&mut *(data as *mut Seen), &*event) };
            seen.later_flags.push(event.flags);
        }
        let document = create_document(160, 100);
        let mut root = ptr::null_mut();
        assert_eq!(divui_document_root(document, &mut root), DivUiStatus::Ok);
        let input = create_element(document, 23, root);
        let mut seen = Seen::default();
        let data = (&mut seen as *mut Seen).cast::<c_void>();
        let mut listeners = Vec::new();
        for callback in [cancel as DivUiEventCallback, observe as DivUiEventCallback] {
            let mut listener = ptr::null_mut();
            assert_eq!(
                divui_element_add_event_listener(input, 16, 0, Some(callback), data, &mut listener),
                DivUiStatus::Ok
            );
            listeners.push(listener);
        }
        assert_eq!(divui_element_focus(input), DivUiStatus::Ok);
        assert_eq!(
            divui_document_dispatch_text_input_v1(document, text("A")),
            DivUiStatus::Ok
        );
        let mut bytes = [0; 16];
        let mut length = 0;
        assert_eq!(
            divui_element_copy_control_value(input, bytes.as_mut_ptr(), bytes.len(), &mut length),
            DivUiStatus::Ok
        );
        assert_eq!(&bytes[..length], b"A");
        assert_eq!(seen.attempts, 1);
        assert_eq!(seen.later_flags, [0]);
        // Explicit facade notifications use the same cancellation policy,
        // including an incoming descriptor that tries to mark input canceled.
        let mut event = synthesized_event(16, empty_utf8());
        event.flags = DIVUI_EVENT_FLAG_DEFAULT_PREVENTED;
        assert_eq!(
            divui_document_dispatch_event(document, input, &mut event),
            DivUiStatus::Ok
        );
        assert_eq!(event.flags, 0);
        assert_eq!(seen.attempts, 2);
        assert_eq!(seen.later_flags, [0, 0]);
        for listener in listeners {
            assert_eq!(divui_listener_destroy(listener), DivUiStatus::Ok);
        }
        assert_eq!(divui_element_destroy(input), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(root), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
    }

    #[test]
    fn normalized_c_keyboard_and_text_share_cancelable_document_defaults() {
        struct Observations {
            target: *mut DivUiElement,
            cancel_key: bool,
            cancel_text: bool,
            make_read_only: bool,
            events: Vec<(u32, String, String)>,
        }
        unsafe extern "C" fn observe(event: *mut DivUiEvent, user_data: *mut c_void) {
            // SAFETY: the test owns both values through synchronous dispatch.
            let event = unsafe { &mut *event };
            let seen = unsafe { &mut *user_data.cast::<Observations>() };
            let mut value = [0; 64];
            let mut length = 0;
            assert_eq!(
                divui_element_copy_control_value(
                    seen.target,
                    value.as_mut_ptr(),
                    value.len(),
                    &mut length
                ),
                DivUiStatus::Ok
            );
            let event_text = if event.text.length == 0 {
                String::new()
            } else {
                // SAFETY: event text remains readable through this callback.
                String::from_utf8(
                    unsafe { std::slice::from_raw_parts(event.text.data, event.text.length) }
                        .to_vec(),
                )
                .unwrap()
            };
            seen.events.push((
                event.event_type,
                event_text,
                String::from_utf8(value[..length].to_vec()).unwrap(),
            ));
            if (event.event_type == 6 && seen.cancel_key)
                || (event.event_type == 18 && seen.cancel_text)
            {
                event.flags |= DIVUI_EVENT_FLAG_DEFAULT_PREVENTED;
            }
            if event.event_type == 18 && seen.make_read_only {
                assert_eq!(
                    divui_element_set_attribute(seen.target, text("readonly"), empty_utf8()),
                    DivUiStatus::Ok
                );
            }
        }
        fn value(target: *mut DivUiElement) -> String {
            let mut bytes = [0; 64];
            let mut length = 0;
            assert_eq!(
                divui_element_copy_control_value(
                    target,
                    bytes.as_mut_ptr(),
                    bytes.len(),
                    &mut length
                ),
                DivUiStatus::Ok
            );
            String::from_utf8(bytes[..length].to_vec()).unwrap()
        }
        let document = create_document(160, 100);
        let mut root = ptr::null_mut();
        assert_eq!(divui_document_root(document, &mut root), DivUiStatus::Ok);
        let textarea = create_element(document, 31, root);
        assert_eq!(
            divui_element_set_control_value(textarea, text("é👍z")),
            DivUiStatus::Ok
        );
        assert_eq!(divui_element_set_selection(textarea, 2, 6), DivUiStatus::Ok);
        assert_eq!(divui_element_focus(textarea), DivUiStatus::Ok);
        let mut seen = Box::new(Observations {
            target: textarea,
            cancel_key: false,
            cancel_text: false,
            make_read_only: false,
            events: Vec::new(),
        });
        let mut listeners = Vec::new();
        for kind in [6, 18, 16, 4] {
            let mut listener = ptr::null_mut();
            assert_eq!(
                divui_element_add_event_listener(
                    textarea,
                    kind,
                    0,
                    Some(observe),
                    (&mut *seen as *mut Observations).cast(),
                    &mut listener
                ),
                DivUiStatus::Ok
            );
            listeners.push(listener);
        }
        let mut enter = event(6, "Enter");
        enter.key_code = 13;
        assert_eq!(
            divui_document_dispatch_key_input_v1(document, &enter, text("\r")),
            DivUiStatus::Ok
        );
        assert_eq!(value(textarea), "é\nz");
        assert_eq!(
            seen.events,
            vec![
                (6, "Enter".into(), "é👍z".into()),
                (18, "\n".into(), "é👍z".into()),
                (16, "\n".into(), "é\nz".into())
            ]
        );
        let mut anchor = 0;
        let mut focus = 0;
        assert_eq!(
            divui_element_get_selection(textarea, &mut anchor, &mut focus),
            DivUiStatus::Ok
        );
        assert_eq!((anchor, focus), (3, 3));
        let mut key_up = event(7, "Enter");
        key_up.key_code = 13;
        assert_eq!(
            divui_document_dispatch_key_input_v1(document, &key_up, text("\r")),
            DivUiStatus::Ok
        );
        let mut shortcut = event(6, "q");
        shortcut.key_code = 81;
        for modifiers in [2, 8] {
            shortcut.modifiers = modifiers;
            assert_eq!(
                divui_document_dispatch_key_input_v1(document, &shortcut, text("q")),
                DivUiStatus::Ok
            );
            assert_eq!(value(textarea), "é\nz");
        }
        seen.events.clear();
        seen.cancel_key = true;
        assert_eq!(
            divui_document_dispatch_key_input_v1(document, &enter, text("\r")),
            DivUiStatus::Ok
        );
        assert_eq!(value(textarea), "é\nz");
        assert_eq!(seen.events.len(), 1);
        seen.cancel_key = false;
        seen.cancel_text = true;
        seen.events.clear();
        assert_eq!(
            divui_document_dispatch_key_input_v1(document, &enter, text("\r")),
            DivUiStatus::Ok
        );
        assert_eq!(value(textarea), "é\nz");
        assert_eq!(seen.events.len(), 2);
        assert_eq!(
            divui_document_dispatch_text_input_v1(document, text("blocked")),
            DivUiStatus::Ok
        );
        assert_eq!(value(textarea), "é\nz");
        seen.cancel_text = false;
        let mut undo = event(6, "z");
        undo.key_code = 90;
        undo.modifiers = 2;
        assert_eq!(
            divui_document_dispatch_key_input_v1(document, &undo, text("z")),
            DivUiStatus::Ok
        );
        assert_eq!(value(textarea), "é👍z");
        // Undo restores the value and collapses selection at the end. Establish
        // the intended replacement range through the native application API.
        assert_eq!(divui_element_set_selection(textarea, 2, 6), DivUiStatus::Ok);
        seen.events.clear();
        assert_eq!(
            divui_document_dispatch_text_input_v1(document, text("!")),
            DivUiStatus::Ok
        );
        assert_eq!(value(textarea), "é!z");
        assert_eq!(
            seen.events,
            vec![
                (18, "!".into(), "é👍z".into()),
                (16, "!".into(), "é!z".into())
            ]
        );
        seen.make_read_only = true;
        seen.events.clear();
        assert_eq!(
            divui_document_dispatch_text_input_v1(document, text("blocked")),
            DivUiStatus::Ok
        );
        assert_eq!(value(textarea), "é!z");
        assert_eq!(seen.events.len(), 1);
        seen.events.clear();
        assert_eq!(
            divui_document_dispatch_text_input_v1(document, text("blocked")),
            DivUiStatus::Ok
        );
        assert!(seen.events.is_empty());
        let mut backspace = event(6, "Backspace");
        backspace.key_code = 8;
        assert_eq!(
            divui_document_dispatch_key_input_v1(document, &backspace, empty_utf8()),
            DivUiStatus::Ok
        );
        assert_eq!(value(textarea), "é!z");
        for listener in listeners {
            assert_eq!(divui_listener_destroy(listener), DivUiStatus::Ok);
        }
        assert_eq!(divui_element_destroy(textarea), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(root), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
    }

    #[test]
    fn normalized_c_input_validates_headers_utf8_and_thread_ownership() {
        let document = create_document(100, 100);
        assert_eq!(
            divui_document_dispatch_key_input_v1(document, ptr::null(), empty_utf8()),
            DivUiStatus::InvalidArgument
        );
        let short_size = 4_u32;
        assert_eq!(
            divui_document_dispatch_key_input_v1(
                document,
                (&short_size as *const u32).cast(),
                empty_utf8()
            ),
            DivUiStatus::InvalidArgument
        );
        let short_header = [8_u32, DIVUI_ABI_VERSION];
        assert_eq!(
            divui_document_dispatch_key_input_v1(
                document,
                short_header.as_ptr().cast(),
                empty_utf8()
            ),
            DivUiStatus::InvalidArgument
        );
        let mut key = event(6, "a");
        key.key_code = 65;
        key.abi_version = 1;
        assert_eq!(
            divui_document_dispatch_key_input_v1(document, &key, text("a")),
            DivUiStatus::AbiMismatch
        );
        key.abi_version = DIVUI_ABI_VERSION;
        key.event_type = 4;
        assert_eq!(
            divui_document_dispatch_key_input_v1(document, &key, empty_utf8()),
            DivUiStatus::InvalidArgument
        );
        key.event_type = 6;
        key.modifiers = 1 << 31;
        assert_eq!(
            divui_document_dispatch_key_input_v1(document, &key, empty_utf8()),
            DivUiStatus::InvalidArgument
        );
        key.modifiers = 0;
        key.flags = DIVUI_EVENT_FLAG_DEFAULT_PREVENTED;
        assert_eq!(
            divui_document_dispatch_key_input_v1(document, &key, empty_utf8()),
            DivUiStatus::InvalidArgument
        );
        key.flags = 0;
        let invalid_bytes = [0xff_u8];
        let invalid_text = DivUiUtf8 {
            data: invalid_bytes.as_ptr(),
            length: 1,
        };
        assert_eq!(
            divui_document_dispatch_key_input_v1(document, &key, invalid_text),
            DivUiStatus::InvalidArgument
        );
        assert_eq!(
            divui_document_dispatch_text_input_v1(document, invalid_text),
            DivUiStatus::InvalidArgument
        );
        key.text = invalid_text;
        assert_eq!(
            divui_document_dispatch_key_input_v1(document, &key, empty_utf8()),
            DivUiStatus::InvalidArgument
        );
        key.text = text("a");
        let address = document as usize;
        let wrong_thread = std::thread::spawn(move || {
            divui_document_dispatch_text_input_v1(address as *mut DivUiDocument, text("a"))
        })
        .join()
        .unwrap();
        assert_eq!(wrong_thread, DivUiStatus::WrongThread);
        assert_eq!(
            divui_document_dispatch_key_input_v1(document, &key, text("a")),
            DivUiStatus::Ok
        );
        assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
        assert_eq!(
            divui_document_dispatch_text_input_v1(document, empty_utf8()),
            DivUiStatus::InvalidHandle
        );
    }

    #[test]
    fn c_composition_dispatch_commits_final_text_and_restores_canceled_edits() {
        let document = create_document(100, 100);
        let mut root = ptr::null_mut();
        assert_eq!(divui_document_root(document, &mut root), DivUiStatus::Ok);
        let input = create_element(document, 23, root);
        assert_eq!(
            divui_element_set_control_value(input, text("kept")),
            DivUiStatus::Ok
        );
        assert_eq!(divui_element_set_selection(input, 0, 4), DivUiStatus::Ok);
        for (kind, value) in [(9, ""), (10, "preview"), (10, ""), (11, "漢字")] {
            let mut event = event(kind, value);
            assert_eq!(
                divui_document_dispatch_event(document, input, &mut event),
                DivUiStatus::Ok
            );
        }
        let mut bytes = vec![0; "漢字".len()];
        let mut written = 0;
        assert_eq!(
            divui_element_copy_control_value(input, bytes.as_mut_ptr(), bytes.len(), &mut written),
            DivUiStatus::Ok
        );
        assert_eq!(std::str::from_utf8(&bytes).unwrap(), "漢字");
        for (kind, value) in [(9, ""), (10, "preview"), (11, "")] {
            let mut event = event(kind, value);
            assert_eq!(
                divui_document_dispatch_event(document, input, &mut event),
                DivUiStatus::Ok
            );
        }
        assert_eq!(
            divui_element_copy_control_value(input, bytes.as_mut_ptr(), bytes.len(), &mut written),
            DivUiStatus::Ok
        );
        assert_eq!(std::str::from_utf8(&bytes).unwrap(), "漢字");
        assert_eq!(divui_element_destroy(input), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(root), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
    }

    #[test]
    fn c_accessibility_updates_actions_and_validation_share_engine_state() {
        let document = create_document(100, 100);
        let mut root = ptr::null_mut();
        assert_eq!(divui_document_root(document, &mut root), DivUiStatus::Ok);
        let checkbox = create_element(document, 23, root);
        assert_eq!(set_length(checkbox, 4, 40.0), DivUiStatus::Ok);
        assert_eq!(set_length(checkbox, 5, 40.0), DivUiStatus::Ok);
        assert_eq!(
            divui_element_set_attribute(checkbox, text("type"), text("checkbox")),
            DivUiStatus::Ok
        );
        assert_eq!(
            divui_element_set_accessibility_label(checkbox, text("Ship")),
            DivUiStatus::Ok
        );
        assert_eq!(
            divui_element_set_accessibility_role(checkbox, 99),
            DivUiStatus::InvalidArgument
        );
        let mut log = Vec::new();
        let mut click_data = CallbackData {
            code: 4,
            log: &mut log,
            mutate: ptr::null_mut(),
        };
        let mut input_data = CallbackData {
            code: 6,
            log: &mut log,
            mutate: ptr::null_mut(),
        };
        let mut change_data = CallbackData {
            code: 7,
            log: &mut log,
            mutate: ptr::null_mut(),
        };
        let mut click_listener = ptr::null_mut();
        let mut input_listener = ptr::null_mut();
        let mut change_listener = ptr::null_mut();
        assert_eq!(
            divui_element_add_event_listener(
                checkbox,
                4,
                0,
                Some(record_event),
                &mut click_data as *mut _ as *mut c_void,
                &mut click_listener,
            ),
            DivUiStatus::Ok
        );
        assert_eq!(
            divui_element_add_event_listener(
                checkbox,
                16,
                0,
                Some(record_event),
                &mut input_data as *mut _ as *mut c_void,
                &mut input_listener,
            ),
            DivUiStatus::Ok
        );
        assert_eq!(
            divui_element_add_event_listener(
                checkbox,
                17,
                0,
                Some(record_event),
                &mut change_data as *mut _ as *mut c_void,
                &mut change_listener,
            ),
            DivUiStatus::Ok
        );
        let mut id = 0;
        assert_eq!(
            divui_element_get_accessibility_id(checkbox, &mut id),
            DivUiStatus::Ok
        );
        assert_ne!(id, 0);
        let mut update = DivUiAccessibilityUpdate {
            struct_size: size_of::<DivUiAccessibilityUpdate>() as u32,
            abi_version: DIVUI_ABI_VERSION,
            generation: 0,
            updated_nodes: 0,
            focus_id: 0,
            full_tree: 0,
            reduced_motion: 0,
            reserved: 0,
        };
        assert_eq!(
            divui_document_accessibility_update(document, &mut update),
            DivUiStatus::Ok
        );
        assert_eq!(update.full_tree, 1);
        assert!(update.updated_nodes >= 2);
        let mut first_snapshot = ptr::null_mut();
        assert_eq!(
            accessibility_snapshot::divui_document_accessibility_snapshot(
                document,
                ptr::null(),
                &mut first_snapshot,
            ),
            DivUiStatus::Ok
        );
        let mut state = DivUiAccessibilityNodeState {
            struct_size: size_of::<DivUiAccessibilityNodeState>() as u32,
            abi_version: DIVUI_ABI_VERSION,
            ..Default::default()
        };
        assert_eq!(
            accessibility_snapshot::divui_accessibility_snapshot_get_node_state(
                first_snapshot,
                id,
                &mut state,
            ),
            DivUiStatus::Ok
        );
        assert_ne!(state.flags & (1 << 5), 0);
        assert_eq!(state.flags & (1 << 6), 0);
        assert_eq!(
            divui_element_perform_accessibility_action(checkbox, 0, empty_utf8(), 0, 0),
            DivUiStatus::Ok
        );
        assert_eq!(log, [42, 62, 72]);
        let mut second_snapshot = ptr::null_mut();
        assert_eq!(
            accessibility_snapshot::divui_document_accessibility_snapshot(
                document,
                first_snapshot,
                &mut second_snapshot,
            ),
            DivUiStatus::Ok
        );
        assert_eq!(
            accessibility_snapshot::divui_accessibility_snapshot_get_node_state(
                second_snapshot,
                id,
                &mut state,
            ),
            DivUiStatus::Ok
        );
        assert_ne!(state.flags & (1 << 6), 0);
        assert_eq!(
            divui_document_accessibility_update(document, &mut update),
            DivUiStatus::Ok
        );
        assert_eq!(update.full_tree, 0);
        assert_eq!(update.updated_nodes, 1);
        assert_eq!(
            divui_document_set_reduced_motion(document, 1),
            DivUiStatus::Ok
        );
        assert_eq!(
            divui_document_accessibility_update(document, &mut update),
            DivUiStatus::Ok
        );
        assert_eq!(update.reduced_motion, 1);

        assert_eq!(
            accessibility_snapshot::divui_accessibility_snapshot_destroy(second_snapshot),
            DivUiStatus::Ok
        );
        assert_eq!(
            accessibility_snapshot::divui_accessibility_snapshot_destroy(first_snapshot),
            DivUiStatus::Ok
        );

        assert_eq!(divui_listener_destroy(click_listener), DivUiStatus::Ok);
        assert_eq!(divui_listener_destroy(input_listener), DivUiStatus::Ok);
        assert_eq!(divui_listener_destroy(change_listener), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(checkbox), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(root), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
    }

    #[test]
    fn c_accessibility_snapshot_rejects_wrong_document_and_outlives_its_document() {
        let first_document = create_document(40, 40);
        let second_document = create_document(40, 40);
        let mut first_snapshot = ptr::null_mut();
        assert_eq!(
            accessibility_snapshot::divui_document_accessibility_snapshot(
                first_document,
                ptr::null(),
                &mut first_snapshot,
            ),
            DivUiStatus::Ok
        );
        let mut unrelated_snapshot = ptr::null_mut();
        assert_eq!(
            accessibility_snapshot::divui_document_accessibility_snapshot(
                second_document,
                first_snapshot,
                &mut unrelated_snapshot,
            ),
            DivUiStatus::WrongDocument
        );
        assert!(unrelated_snapshot.is_null());
        let mut info = DivUiAccessibilitySnapshotInfo {
            struct_size: size_of::<DivUiAccessibilitySnapshotInfo>() as u32,
            abi_version: DIVUI_ABI_VERSION + 1,
            ..Default::default()
        };
        assert_eq!(
            accessibility_snapshot::divui_accessibility_snapshot_get_info(
                first_snapshot,
                &mut info
            ),
            DivUiStatus::AbiMismatch
        );
        assert_eq!(divui_document_destroy(first_document), DivUiStatus::Ok);
        info.abi_version = DIVUI_ABI_VERSION;
        assert_eq!(
            accessibility_snapshot::divui_accessibility_snapshot_get_info(
                first_snapshot,
                &mut info
            ),
            DivUiStatus::Ok
        );
        assert!(info.node_count >= 1);
        assert_eq!(
            accessibility_snapshot::divui_accessibility_snapshot_destroy(first_snapshot),
            DivUiStatus::Ok
        );
        assert_eq!(
            accessibility_snapshot::divui_accessibility_snapshot_get_info(
                first_snapshot,
                &mut info
            ),
            DivUiStatus::InvalidHandle
        );
        assert_eq!(divui_document_destroy(second_document), DivUiStatus::Ok);
    }

    #[test]
    fn handles_are_thread_affine_without_dereferencing_foreign_tokens() {
        let document = create_document(16, 16);
        let address = document as usize;
        let status =
            std::thread::spawn(move || divui_document_update(address as *mut DivUiDocument))
                .join()
                .unwrap();
        assert_eq!(status, DivUiStatus::WrongThread);
        assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
    }

    #[test]
    fn panics_are_contained() {
        assert_eq!(
            registry::ffi(|| -> Result<(), ApiError> { panic!("contained") }),
            DivUiStatus::Internal
        );
    }

    #[test]
    fn c_typography_literal_values_are_typed_and_owned() {
        let document = create_document(64, 64);
        let mut root = ptr::null_mut();
        assert_eq!(divui_document_root(document, &mut root), DivUiStatus::Ok);

        let mut writing_mode = std::mem::MaybeUninit::<DivUiStyleValue>::uninit();
        assert_eq!(
            divui_style_value_parse(
                StyleProperty::WritingMode as i32,
                text("vertical-rl"),
                writing_mode.as_mut_ptr(),
            ),
            DivUiStatus::Ok
        );
        // SAFETY: successful parsing initialized the output record.
        let writing_mode = unsafe { writing_mode.assume_init() };
        assert_eq!(writing_mode.tag, 6);
        assert_eq!(
            divui_element_set_property(root, StyleProperty::WritingMode as i32, &writing_mode),
            DivUiStatus::Ok
        );
        // The element stores an owned clone, so the transport handle may be
        // destroyed immediately after submission.
        assert_eq!(
            divui_style_compound_destroy(unsafe { writing_mode.data.compound } as *mut _),
            DivUiStatus::Ok
        );

        let mut spacing = std::mem::MaybeUninit::<DivUiStyleValue>::uninit();
        assert_eq!(
            divui_style_value_parse(
                StyleProperty::LetterSpacing as i32,
                text("2px"),
                spacing.as_mut_ptr(),
            ),
            DivUiStatus::Ok
        );
        // SAFETY: successful parsing initialized the output record.
        let spacing = unsafe { spacing.assume_init() };
        assert_eq!(spacing.tag, 2);
        assert_eq!(unsafe { spacing.data.number }, 2.0);

        assert_eq!(divui_element_destroy(root), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(document), DivUiStatus::Ok);
    }

    #[test]
    fn native_scalar_extensions_keep_owned_property_identity_and_full_values() {
        use div_style::{OverflowAlignment, StyleColor};
        let document_handle = create_document(64, 64);
        let element_handle = create_element(document_handle, 0, ptr::null_mut());
        for (property, literal) in [
            (StyleProperty::AlignSelf, "safe center"),
            (StyleProperty::AlignContent, "unsafe end"),
            (StyleProperty::BorderBottomColor, "currentcolor"),
            (StyleProperty::ScrollbarTrackColor, "auto"),
            (StyleProperty::Orphans, "4294967295"),
        ] {
            let mut parsed = std::mem::MaybeUninit::<DivUiStyleValue>::uninit();
            assert_eq!(
                divui_style_value_parse(property as i32, text(literal), parsed.as_mut_ptr()),
                DivUiStatus::Ok
            );
            // SAFETY: successful parsing initialized the output and selected its payload.
            let parsed = unsafe { parsed.assume_init() };
            assert_eq!(parsed.tag, 6);
            let compound = unsafe { parsed.data.compound } as usize;
            assert_eq!(
                divui_element_set_property(element_handle, property as i32, &parsed),
                DivUiStatus::Ok
            );
            let reference = element(element_handle as usize).unwrap();
            let state = element_document(&reference).unwrap();
            let snapshot = borrow_engine(&state)
                .unwrap()
                .computed_style(reference.node)
                .unwrap()
                .clone();
            match property {
                StyleProperty::AlignSelf => {
                    assert_eq!(snapshot.align_self.overflow, OverflowAlignment::Safe)
                }
                StyleProperty::AlignContent => {
                    assert_eq!(snapshot.align_content.overflow, OverflowAlignment::Unsafe)
                }
                StyleProperty::BorderBottomColor => {
                    assert_eq!(snapshot.border_bottom_color, StyleColor::CurrentColor)
                }
                StyleProperty::ScrollbarTrackColor => {
                    assert_eq!(snapshot.scrollbar_track_color, None)
                }
                StyleProperty::Orphans => assert_eq!(snapshot.orphans, u32::MAX),
                _ => unreachable!(),
            }
            assert_eq!(
                divui_element_set_property(element_handle, StyleProperty::Width as i32, &parsed),
                DivUiStatus::WrongValueType
            );
            assert_eq!(
                divui_element_set_property(
                    element_handle,
                    StyleProperty::WritingMode as i32,
                    &parsed
                ),
                DivUiStatus::WrongValueType
            );
            let mut reserved = parsed;
            reserved.reserved = 1;
            assert_eq!(
                divui_element_set_property(element_handle, property as i32, &reserved),
                DivUiStatus::WrongValueType
            );
            assert_eq!(
                format!("{snapshot:?}"),
                format!(
                    "{:?}",
                    borrow_engine(&state)
                        .unwrap()
                        .computed_style(reference.node)
                        .unwrap()
                )
            );
            std::thread::spawn(move || {
                let own_document = create_document(16, 16);
                let own_element = create_element(own_document, 0, ptr::null_mut());
                let foreign = DivUiStyleValue {
                    tag: 6,
                    reserved: 0,
                    data: DivUiStylePayload {
                        compound: compound as *const DivUiStyleCompound,
                    },
                };
                assert_eq!(
                    divui_element_set_property(own_element, property as i32, &foreign),
                    DivUiStatus::WrongThread
                );
                assert_eq!(
                    divui_style_compound_destroy(compound as *mut DivUiStyleCompound),
                    DivUiStatus::WrongThread
                );
                assert_eq!(divui_element_destroy(own_element), DivUiStatus::Ok);
                assert_eq!(divui_document_destroy(own_document), DivUiStatus::Ok);
            })
            .join()
            .unwrap();
            assert_eq!(
                divui_style_compound_destroy(compound as *mut DivUiStyleCompound),
                DivUiStatus::Ok
            );
            assert_eq!(
                divui_element_set_property(element_handle, property as i32, &parsed),
                DivUiStatus::InvalidHandle
            );
            // Submitting cloned the value into retained state before its carrier was released.
            assert_eq!(
                format!("{snapshot:?}"),
                format!(
                    "{:?}",
                    borrow_engine(&state)
                        .unwrap()
                        .computed_style(reference.node)
                        .unwrap()
                )
            );
        }
        assert_eq!(divui_element_destroy(element_handle), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(document_handle), DivUiStatus::Ok);
    }

    #[test]
    fn native_float_colors_preserve_precision_property_identity_and_ownership() {
        use div_style::StyleColor;
        let document_handle = create_document(64, 64);
        let element_handle = create_element(document_handle, 0, ptr::null_mut());
        let color = Color::from_rgba_f32(0.123456, 0.234567, 0.345678, 0.5);
        let properties = [
            StyleProperty::BackgroundColor,
            StyleProperty::Color,
            StyleProperty::BorderTopColor,
            StyleProperty::BorderRightColor,
            StyleProperty::BorderBottomColor,
            StyleProperty::BorderLeftColor,
            StyleProperty::ColumnRuleColor,
            StyleProperty::OutlineColor,
            StyleProperty::ScrollbarTrackColor,
            StyleProperty::ScrollbarThumbColor,
            StyleProperty::TextDecorationColor,
            StyleProperty::TextEmphasisColor,
            StyleProperty::WebkitTextFillColor,
        ];
        for property in properties {
            let mut output = std::mem::MaybeUninit::<DivUiStyleValue>::uninit();
            assert_eq!(
                divui_style_value_color_f32_v1(
                    property as i32,
                    color.r,
                    color.g,
                    color.b,
                    color.a,
                    output.as_mut_ptr()
                ),
                DivUiStatus::Ok
            );
            // SAFETY: success initialized the tagged record and compound payload.
            let output = unsafe { output.assume_init() };
            assert_eq!((output.tag, output.reserved), (6, 0));
            assert_eq!(
                divui_element_set_property(element_handle, property as i32, &output),
                DivUiStatus::Ok
            );
            let reference = element(element_handle as usize).unwrap();
            let state = element_document(&reference).unwrap();
            let snapshot = borrow_engine(&state)
                .unwrap()
                .computed_style(reference.node)
                .unwrap()
                .clone();
            let resolved = match property {
                StyleProperty::BackgroundColor => snapshot.background_color,
                StyleProperty::Color => snapshot.color,
                StyleProperty::BorderTopColor => snapshot.border_top_color.resolve(&color),
                StyleProperty::BorderRightColor => snapshot.border_right_color.resolve(&color),
                StyleProperty::BorderBottomColor => snapshot.border_bottom_color.resolve(&color),
                StyleProperty::BorderLeftColor => snapshot.border_left_color.resolve(&color),
                StyleProperty::ColumnRuleColor => snapshot.column_rule_color.resolve(&color),
                StyleProperty::OutlineColor => snapshot.outline_color.resolve(&color),
                StyleProperty::ScrollbarTrackColor => snapshot.scrollbar_track_color.unwrap(),
                StyleProperty::ScrollbarThumbColor => snapshot.scrollbar_thumb_color.unwrap(),
                StyleProperty::TextDecorationColor => {
                    assert_eq!(snapshot.text_decoration_color, StyleColor::Resolved(color));
                    snapshot.text_decoration_color.resolve(&color)
                }
                StyleProperty::TextEmphasisColor => {
                    assert_eq!(snapshot.text_emphasis_color, StyleColor::Resolved(color));
                    snapshot.text_emphasis_color.resolve(&color)
                }
                StyleProperty::WebkitTextFillColor => {
                    assert_eq!(snapshot.text_fill_color, StyleColor::Resolved(color));
                    snapshot.effective_text_fill_color()
                }
                _ => unreachable!(),
            };
            assert_eq!(resolved, color);
            assert_ne!(resolved.a, 128.0 / 255.0);
            assert_eq!(
                divui_element_set_property(element_handle, StyleProperty::Width as i32, &output),
                DivUiStatus::WrongValueType
            );
            let other_color = if property == StyleProperty::Color {
                StyleProperty::BackgroundColor
            } else {
                StyleProperty::Color
            };
            assert_eq!(
                divui_element_set_property(element_handle, other_color as i32, &output),
                DivUiStatus::WrongValueType
            );
            let compound = unsafe { output.data.compound } as usize;
            std::thread::spawn(move || {
                assert_eq!(
                    divui_style_compound_destroy(compound as *mut DivUiStyleCompound),
                    DivUiStatus::WrongThread
                );
            })
            .join()
            .unwrap();
            assert_eq!(
                divui_style_compound_destroy(compound as *mut DivUiStyleCompound),
                DivUiStatus::Ok
            );
            assert_eq!(
                divui_element_set_property(element_handle, property as i32, &output),
                DivUiStatus::InvalidHandle
            );
            assert_eq!(
                format!("{snapshot:?}"),
                format!(
                    "{:?}",
                    borrow_engine(&state)
                        .unwrap()
                        .computed_style(reference.node)
                        .unwrap()
                )
            );
        }
        assert_eq!(divui_element_destroy(element_handle), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(document_handle), DivUiStatus::Ok);
    }

    #[test]
    fn invalid_float_colors_leave_output_unchanged() {
        for property in [StyleProperty::Color, StyleProperty::WebkitTextFillColor] {
            for index in 0..4 {
                for invalid_channel in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.01, 1.01] {
                    let mut channels = [0.5; 4];
                    channels[index] = invalid_channel;
                    let mut output = DivUiStyleValue {
                        tag: 77,
                        reserved: 42,
                        data: DivUiStylePayload { integer: 123 },
                    };
                    assert_eq!(
                        divui_style_value_color_f32_v1(
                            property as i32,
                            channels[0],
                            channels[1],
                            channels[2],
                            channels[3],
                            &mut output
                        ),
                        DivUiStatus::InvalidArgument
                    );
                    assert_eq!(
                        (output.tag, output.reserved, unsafe { output.data.integer }),
                        (77, 42, 123)
                    );
                }
            }
        }
        for (property, expected) in [
            (i32::MAX, DivUiStatus::InvalidArgument),
            (StyleProperty::Width as i32, DivUiStatus::WrongValueType),
        ] {
            let mut output = DivUiStyleValue {
                tag: 77,
                reserved: 42,
                data: DivUiStylePayload { integer: 123 },
            };
            assert_eq!(
                divui_style_value_color_f32_v1(property, 0.0, 0.0, 0.0, 1.0, &mut output),
                expected
            );
            assert_eq!(
                (output.tag, output.reserved, unsafe { output.data.integer }),
                (77, 42, 123)
            );
        }
        assert_eq!(
            divui_style_value_color_f32_v1(
                StyleProperty::Color as i32,
                0.0,
                0.0,
                0.0,
                1.0,
                ptr::null_mut()
            ),
            DivUiStatus::InvalidArgument
        );
    }

    #[test]
    fn native_fragment_keywords_reach_engine_and_keep_owned_property_identity() {
        use div_style::{
            BoxDecorationBreak, BreakInside, BreakValue, ColumnFill, ColumnSpan, ColumnWrap,
            RendererStyleValue as R,
        };
        let document_handle = create_document(64, 48);
        let element_handle = create_element(document_handle, 0, ptr::null_mut());
        for (property, literal, expected) in [
            (
                StyleProperty::ColumnFill,
                "auto",
                R::ColumnFill(ColumnFill::Auto),
            ),
            (
                StyleProperty::BreakInside,
                "avoid",
                R::BreakInside(BreakInside::Avoid),
            ),
            (
                StyleProperty::BreakBefore,
                "column",
                R::BreakBefore(BreakValue::Column),
            ),
            (
                StyleProperty::BreakAfter,
                "avoid-page",
                R::BreakAfter(BreakValue::AvoidPage),
            ),
            (
                StyleProperty::ColumnSpan,
                "all",
                R::ColumnSpan(ColumnSpan::All),
            ),
            (
                StyleProperty::ColumnWrap,
                "nowrap",
                R::ColumnWrap(ColumnWrap::NoWrap),
            ),
            (
                StyleProperty::BoxDecorationBreak,
                "clone",
                R::BoxDecorationBreak(BoxDecorationBreak::Clone),
            ),
            (
                StyleProperty::BorderTopStyle,
                "outset",
                R::BorderTopStyle(BorderStyle::Outset),
            ),
            (
                StyleProperty::BorderRightStyle,
                "inset",
                R::BorderRightStyle(BorderStyle::Inset),
            ),
            (
                StyleProperty::BorderBottomStyle,
                "ridge",
                R::BorderBottomStyle(BorderStyle::Ridge),
            ),
            (
                StyleProperty::BorderLeftStyle,
                "groove",
                R::BorderLeftStyle(BorderStyle::Groove),
            ),
            (
                StyleProperty::ColumnRuleStyle,
                "double",
                R::ColumnRuleStyle(BorderStyle::Double),
            ),
            (
                StyleProperty::OutlineStyle,
                "dashed",
                R::OutlineStyle(BorderStyle::Dashed),
            ),
        ] {
            let mut parsed = std::mem::MaybeUninit::<DivUiStyleValue>::uninit();
            assert_eq!(
                divui_style_value_parse(property as i32, text(literal), parsed.as_mut_ptr()),
                DivUiStatus::Ok,
                "native keyword constructor must accept {property:?} {literal}"
            );
            // SAFETY: a successful constructor initialized the tagged record.
            let parsed = unsafe { parsed.assume_init() };
            assert_eq!((parsed.tag, parsed.reserved), (6, 0));
            assert_eq!(
                divui_element_set_property(element_handle, property as i32, &parsed),
                DivUiStatus::Ok
            );
            let reference = element(element_handle as usize).unwrap();
            let state = element_document(&reference).unwrap();
            let snapshot = borrow_engine(&state)
                .unwrap()
                .computed_style(reference.node)
                .unwrap()
                .clone();
            assert_eq!(
                div_style::value_from_computed(&snapshot, property),
                StyleValue::Renderer(expected.clone())
            );
            let other = if property == StyleProperty::ColumnFill {
                StyleProperty::BreakInside
            } else {
                StyleProperty::ColumnFill
            };
            assert_eq!(
                divui_element_set_property(element_handle, other as i32, &parsed),
                DivUiStatus::WrongValueType
            );
            let mut invalid = parsed;
            invalid.reserved = 1;
            assert_eq!(
                divui_element_set_property(element_handle, property as i32, &invalid),
                DivUiStatus::WrongValueType
            );
            let compound = unsafe { parsed.data.compound } as usize;
            if property == StyleProperty::ColumnFill {
                std::thread::spawn(move || {
                    let own_document = create_document(16, 16);
                    let own_element = create_element(own_document, 0, ptr::null_mut());
                    let foreign = DivUiStyleValue {
                        tag: 6,
                        reserved: 0,
                        data: DivUiStylePayload {
                            compound: compound as *const DivUiStyleCompound,
                        },
                    };
                    assert_eq!(
                        divui_element_set_property(own_element, property as i32, &foreign),
                        DivUiStatus::WrongThread
                    );
                    assert_eq!(
                        divui_style_compound_destroy(compound as *mut DivUiStyleCompound),
                        DivUiStatus::WrongThread
                    );
                    assert_eq!(divui_element_destroy(own_element), DivUiStatus::Ok);
                    assert_eq!(divui_document_destroy(own_document), DivUiStatus::Ok);
                })
                .join()
                .unwrap();
            }
            assert_eq!(
                divui_style_compound_destroy(compound as *mut DivUiStyleCompound),
                DivUiStatus::Ok
            );
            assert_eq!(
                divui_element_set_property(element_handle, property as i32, &parsed),
                DivUiStatus::InvalidHandle
            );
            assert_eq!(
                div_style::value_from_computed(
                    &borrow_engine(&state)
                        .unwrap()
                        .computed_style(reference.node)
                        .unwrap(),
                    property
                ),
                StyleValue::Renderer(expected)
            );
            assert_eq!(
                format!("{snapshot:?}"),
                format!(
                    "{:?}",
                    borrow_engine(&state)
                        .unwrap()
                        .computed_style(reference.node)
                        .unwrap()
                )
            );
            let mut output = DivUiStyleValue {
                tag: 77,
                reserved: 42,
                data: DivUiStylePayload { integer: 123 },
            };
            assert_eq!(
                divui_style_value_parse(property as i32, text("invalid-keyword"), &mut output),
                DivUiStatus::InvalidArgument
            );
            assert_eq!(
                (output.tag, output.reserved, unsafe { output.data.integer }),
                (77, 42, 123)
            );
        }
        assert_eq!(divui_element_destroy(element_handle), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(document_handle), DivUiStatus::Ok);
    }

    #[test]
    fn native_table_display_literals_keep_existing_scalar_encoding() {
        let document_handle = create_document(64, 48);
        let element_handle = create_element(document_handle, 0, ptr::null_mut());
        for (literal, expected) in [
            ("inline-table", div_style::Display::InlineTable),
            ("table-row-group", div_style::Display::TableRowGroup),
            ("table-header-group", div_style::Display::TableHeaderGroup),
            ("table-footer-group", div_style::Display::TableFooterGroup),
            ("table-row", div_style::Display::TableRow),
            ("table-cell", div_style::Display::TableCell),
            ("table-column-group", div_style::Display::TableColumnGroup),
            ("table-column", div_style::Display::TableColumn),
            ("table-caption", div_style::Display::TableCaption),
        ] {
            let mut parsed = std::mem::MaybeUninit::<DivUiStyleValue>::uninit();
            assert_eq!(
                divui_style_value_parse(
                    StyleProperty::Display as i32,
                    text(literal),
                    parsed.as_mut_ptr()
                ),
                DivUiStatus::Ok
            );
            let parsed = unsafe { parsed.assume_init() };
            assert_eq!(
                (parsed.tag, parsed.reserved, unsafe {
                    parsed.data.enum_value
                }),
                (5, 0, expected as i32)
            );
            assert_eq!(
                divui_element_set_property(element_handle, StyleProperty::Display as i32, &parsed),
                DivUiStatus::Ok
            );
            let reference = element(element_handle as usize).unwrap();
            let state = element_document(&reference).unwrap();
            assert_eq!(
                borrow_engine(&state)
                    .unwrap()
                    .computed_style(reference.node)
                    .unwrap()
                    .display,
                expected
            );
        }
        assert_eq!(divui_element_destroy(element_handle), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(document_handle), DivUiStatus::Ok);
    }

    #[test]
    fn invalid_native_literals_preserve_output_and_existing_scalar_encodings() {
        for (property, literal) in [
            (StyleProperty::FilterBlur, "NaN"),
            (StyleProperty::OverflowClipMargin, "inf"),
            (StyleProperty::Left, "NaNpx"),
            (StyleProperty::ColumnWidth, "infem"),
            (StyleProperty::AlignSelf, "safe stretch"),
            (StyleProperty::AlignContent, "safe space-between"),
            (StyleProperty::Orphans, "-1"),
            (StyleProperty::Widows, "4294967296"),
        ] {
            let mut output = DivUiStyleValue {
                tag: 77,
                reserved: 42,
                data: DivUiStylePayload { integer: 123 },
            };
            assert_eq!(
                divui_style_value_parse(property as i32, text(literal), &mut output),
                DivUiStatus::InvalidArgument
            );
            assert_eq!(
                (output.tag, output.reserved, unsafe { output.data.integer }),
                (77, 42, 123)
            );
        }
        for (property, literals) in [
            (
                StyleProperty::AlignItems,
                &[
                    "normal",
                    "stretch",
                    "center",
                    "start",
                    "end",
                    "flex-start",
                    "flex-end",
                    "baseline",
                    "auto",
                    "self-start",
                    "self-end",
                    "left",
                    "right",
                    "last baseline",
                    "legacy",
                ][..],
            ),
            (
                StyleProperty::JustifyContent,
                &[
                    "normal",
                    "start",
                    "end",
                    "center",
                    "flex-start",
                    "flex-end",
                    "space-between",
                    "space-around",
                    "space-evenly",
                    "stretch",
                    "baseline",
                    "last baseline",
                    "left",
                    "right",
                ][..],
            ),
        ] {
            for (number, literal) in literals.iter().enumerate() {
                let mut output = std::mem::MaybeUninit::<DivUiStyleValue>::uninit();
                assert_eq!(
                    divui_style_value_parse(property as i32, text(literal), output.as_mut_ptr()),
                    DivUiStatus::Ok
                );
                let output = unsafe { output.assume_init() };
                assert_eq!(output.tag, 5);
                assert_eq!(unsafe { output.data.enum_value }, number as i32);
                assert_eq!(
                    value::style_value(property, &output).unwrap(),
                    parse_literal(property, literal).unwrap()
                );
            }
        }
    }

    #[test]
    fn c_native_node_queries_keep_owned_aliases_and_follow_detached_ancestors() {
        let doc = create_document(64, 64);
        let mut first = ptr::null_mut();
        let mut alias = ptr::null_mut();
        assert_eq!(divui_document_root(doc, &mut first), DivUiStatus::Ok);
        assert_eq!(divui_document_root(doc, &mut alias), DivUiStatus::Ok);
        assert_ne!(first, alias);
        let parent = create_element(doc, 0, first);
        let child = create_element(doc, 0, parent);
        let mut out = 55;
        assert_eq!(
            divui_element_is_same_node_v1(first, alias, &mut out),
            DivUiStatus::Ok
        );
        assert_eq!(out, 1);
        assert_eq!(divui_element_destroy(first), DivUiStatus::Ok);
        assert_eq!(
            divui_element_is_connected_v1(alias, &mut out),
            DivUiStatus::Ok
        );
        assert_eq!(out, 1);
        assert_eq!(
            divui_element_is_same_node_v1(alias, child, &mut out),
            DivUiStatus::Ok
        );
        assert_eq!(out, 0);
        let other = create_document(64, 64);
        let mut other_root = ptr::null_mut();
        assert_eq!(divui_document_root(other, &mut other_root), DivUiStatus::Ok);
        assert_eq!(
            divui_element_is_same_node_v1(alias, other_root, &mut out),
            DivUiStatus::Ok
        );
        assert_eq!(out, 0);
        assert_eq!(
            divui_element_is_connected_v1(child, &mut out),
            DivUiStatus::Ok
        );
        assert_eq!(out, 1);
        assert_eq!(divui_element_detach(parent), DivUiStatus::Ok);
        assert_eq!(
            divui_element_is_connected_v1(child, &mut out),
            DivUiStatus::Ok
        );
        assert_eq!(out, 0);
        assert_eq!(divui_element_append_child(alias, parent), DivUiStatus::Ok);
        assert_eq!(
            divui_element_is_connected_v1(child, &mut out),
            DivUiStatus::Ok
        );
        assert_eq!(out, 1);
        for handle in [child, parent, alias, other_root] {
            assert_eq!(divui_element_destroy(handle), DivUiStatus::Ok);
        }
        for handle in [doc, other] {
            assert_eq!(divui_document_destroy(handle), DivUiStatus::Ok);
        }
    }

    #[test]
    fn c_native_node_queries_reject_invalid_stale_reentrant_and_wrong_thread_handles() {
        let doc = create_document(64, 64);
        let mut root = ptr::null_mut();
        assert_eq!(divui_document_root(doc, &mut root), DivUiStatus::Ok);
        let child = create_element(doc, 0, root);
        let mut out = 55;
        assert_eq!(
            divui_element_is_connected_v1(root, ptr::null_mut()),
            DivUiStatus::InvalidArgument
        );
        assert_eq!(
            divui_element_is_same_node_v1(root, root, ptr::null_mut()),
            DivUiStatus::InvalidArgument
        );
        assert_eq!(
            divui_element_is_connected_v1(ptr::null_mut(), &mut out),
            DivUiStatus::InvalidArgument
        );
        assert_eq!(out, 55);
        assert_eq!(
            divui_element_is_same_node_v1(root, ptr::null_mut(), &mut out),
            DivUiStatus::InvalidArgument
        );
        assert_eq!(out, 55);
        let unknown = ptr::without_provenance_mut::<DivUiElement>(usize::MAX);
        assert_eq!(
            divui_element_is_connected_v1(unknown, &mut out),
            DivUiStatus::InvalidHandle
        );
        assert_eq!(out, 55);
        assert_eq!(
            divui_element_is_same_node_v1(root, unknown, &mut out),
            DivUiStatus::InvalidHandle
        );
        assert_eq!(out, 55);
        let state = document(doc as usize).unwrap();
        let held = borrow_engine_mut(&state).unwrap();
        assert_eq!(
            divui_element_is_connected_v1(root, &mut out),
            DivUiStatus::Reentrant
        );
        assert_eq!(out, 55);
        assert_eq!(
            divui_element_is_same_node_v1(root, root, &mut out),
            DivUiStatus::Reentrant
        );
        assert_eq!(out, 55);
        drop(held);
        drop(state);
        let address = root as usize;
        std::thread::spawn(move || {
            let mut out = 55;
            let root = address as *mut DivUiElement;
            assert_eq!(
                divui_element_is_connected_v1(root, &mut out),
                DivUiStatus::WrongThread
            );
            assert_eq!(out, 55);
            assert_eq!(
                divui_element_is_same_node_v1(root, root, &mut out),
                DivUiStatus::WrongThread
            );
            assert_eq!(out, 55);
        })
        .join()
        .unwrap();
        assert_eq!(divui_element_remove(child), DivUiStatus::Ok);
        assert_eq!(
            divui_element_is_connected_v1(child, &mut out),
            DivUiStatus::StaleHandle
        );
        assert_eq!(out, 55);
        assert_eq!(
            divui_element_is_same_node_v1(root, child, &mut out),
            DivUiStatus::StaleHandle
        );
        assert_eq!(out, 55);
        assert_eq!(
            divui_element_is_same_node_v1(child, root, &mut out),
            DivUiStatus::StaleHandle
        );
        assert_eq!(out, 55);
        assert_eq!(divui_document_destroy(doc), DivUiStatus::Ok);
        assert_eq!(
            divui_element_is_connected_v1(root, &mut out),
            DivUiStatus::InvalidHandle
        );
        assert_eq!(out, 55);
        assert_eq!(divui_element_destroy(child), DivUiStatus::Ok);
        assert_eq!(divui_element_destroy(root), DivUiStatus::Ok);
    }
    #[test]
    fn c_active_query_rejects_reentrant_borrow_without_writing_output() {
        let doc = create_document(64, 64);
        let mut root = ptr::null_mut();
        assert_eq!(divui_document_root(doc, &mut root), DivUiStatus::Ok);
        let state = document(doc as usize).unwrap();
        let held = borrow_engine_mut(&state).unwrap();
        let mut out = 73;
        assert_eq!(
            divui_element_is_active_v1(root, &mut out),
            DivUiStatus::Reentrant
        );
        assert_eq!(out, 73);
        drop(held);
        assert_eq!(divui_element_is_active_v1(root, &mut out), DivUiStatus::Ok);
        assert_eq!(out, 0);
        drop(state);
        assert_eq!(divui_element_destroy(root), DivUiStatus::Ok);
        assert_eq!(divui_document_destroy(doc), DivUiStatus::Ok);
    }

    #[test]
    fn c_disabled_queries_preserve_outputs_on_invalid_stale_thread_and_borrow_errors() {
        type Query = extern "C" fn(*mut DivUiElement, *mut u32) -> DivUiStatus;
        let queries: [Query; 2] = [
            divui_element_is_own_disabled_v1,
            divui_element_is_effectively_disabled_v1,
        ];
        let doc = create_document(64, 64);
        let mut root = ptr::null_mut();
        assert_eq!(divui_document_root(doc, &mut root), DivUiStatus::Ok);
        let fieldset = create_element(doc, 27, root);
        let input = create_element(doc, 23, fieldset);
        assert_eq!(
            divui_element_set_attribute(fieldset, text("disabled"), empty_utf8()),
            DivUiStatus::Ok
        );
        let mut output = 55;
        assert_eq!(
            divui_element_is_own_disabled_v1(input, &mut output),
            DivUiStatus::Ok
        );
        assert_eq!(output, 0);
        assert_eq!(
            divui_element_is_effectively_disabled_v1(input, &mut output),
            DivUiStatus::Ok
        );
        assert_eq!(output, 1);
        let mut flags = 99;
        assert_eq!(
            divui_element_get_control_flags(input, &mut flags),
            DivUiStatus::Ok
        );
        assert_eq!(flags & 1, 0);
        for query in queries {
            output = 55;
            assert_eq!(query(input, ptr::null_mut()), DivUiStatus::InvalidArgument);
            assert_eq!(output, 55);
            assert_eq!(
                query(ptr::null_mut(), &mut output),
                DivUiStatus::InvalidArgument
            );
            assert_eq!(output, 55);
            assert_eq!(
                query(1usize as *mut DivUiElement, &mut output),
                DivUiStatus::InvalidHandle
            );
            assert_eq!(output, 55);
        }
        let state = document(doc as usize).unwrap();
        let held = borrow_engine_mut(&state).unwrap();
        for query in queries {
            output = 55;
            assert_eq!(query(input, &mut output), DivUiStatus::Reentrant);
            assert_eq!(output, 55);
        }
        drop(held);
        drop(state);
        let address = input as usize;
        std::thread::spawn(move || {
            for query in queries {
                let mut output = 55;
                assert_eq!(
                    query(address as *mut DivUiElement, &mut output),
                    DivUiStatus::WrongThread
                );
                assert_eq!(output, 55);
            }
        })
        .join()
        .unwrap();
        assert_eq!(divui_element_detach(fieldset), DivUiStatus::Ok);
        assert_eq!(
            divui_element_is_effectively_disabled_v1(input, &mut output),
            DivUiStatus::Ok
        );
        assert_eq!(output, 1);
        assert_eq!(divui_element_append_child(root, input), DivUiStatus::Ok);
        assert_eq!(
            divui_element_is_effectively_disabled_v1(input, &mut output),
            DivUiStatus::Ok
        );
        assert_eq!(output, 0);
        assert_eq!(divui_element_remove(input), DivUiStatus::Ok);
        for query in queries {
            output = 55;
            assert_eq!(query(input, &mut output), DivUiStatus::StaleHandle);
            assert_eq!(output, 55);
        }
        assert_eq!(divui_document_destroy(doc), DivUiStatus::Ok);
        for query in queries {
            output = 55;
            assert_eq!(query(root, &mut output), DivUiStatus::InvalidHandle);
            assert_eq!(output, 55);
        }
        for handle in [input, fieldset, root] {
            assert_eq!(divui_element_destroy(handle), DivUiStatus::Ok);
        }
    }
}
