//! The root zoom: a computed style in CSS pixels becomes a used style in
//! device pixels (RFC 0011).
//!
//! A device scale is a zoom of the whole document. Layout, text and paint
//! work in device pixels, so their rounding steps fall on real pixels.
//! [`ComputedStyle::zoomed`] is the only place where a style's lengths are
//! multiplied; the cascade, animations and style reads stay in CSS pixels.

use div_geometry::{Length, LengthType};

use crate::{
    map_transform_lengths, BackgroundLayer, BackgroundPosition, BackgroundSize, BorderImage,
    BorderImageLength, ComputedStyle, ComputedStyleFields, ContainIntrinsicLength, CssImage,
    GradientStop, GradientStopPosition, GridTrackBreadth, GridTrackComponent, GridTrackList,
    GridTrackSize, LengthValue, LineHeight, LinearGradient, ObjectPosition, RadialGradientSize,
    ResolvedTransformOperation, ShapeOutside, TabSize, TextDecorationThickness, Transform2D,
    Transform3D, TransformList, TransformMatrix, TransformOperation, VerticalAlign,
};

impl ComputedStyle {
    /// This computed style with every length in device pixels, for a document
    /// whose root zoom is `zoom` device pixels per CSS pixel.
    ///
    /// Percentages, numbers, angles and flexible sizes keep their values. The
    /// raster configuration records the zoom, because a font's hinting depends
    /// on the display scale and not only on its size.
    pub fn zoomed(&self, zoom: f64) -> Self {
        self.derive(|fields| zoom_fields(fields, zoom))
    }
}

/// A length in device pixels. The product is rounded once, to `f32`.
fn px(value: f32, zoom: f64) -> f32 {
    (f64::from(value) * zoom) as f32
}

/// A border, outline or column-rule width as whole device pixels: rounded
/// down, but at least one device pixel when it was more than zero (CSS Values
/// 4, "snap a length as a border width").
///
/// `fraction` is the width before it was rounded to CSS pixels; it counts
/// only while `value` is still what it was rounded to.
fn snapped_width(value: i32, fraction: Option<f32>, zoom: f64) -> i32 {
    let width = fraction
        .filter(|width| crate::border_literal::snap_line_width(*width) == value)
        .map_or(f64::from(value), f64::from);
    let device = (width * zoom) as f32;
    if device > 0.0 && device < 1.0 {
        1
    } else {
        device as i32
    }
}

/// `value` with its lengths multiplied by `zoom`; percentages and keywords
/// stay as they are.
#[doc(hidden)]
pub fn zoomed_length(value: Length, zoom: f64) -> Length {
    length(value, zoom)
}

fn length(value: Length, zoom: f64) -> Length {
    match value.length_type() {
        LengthType::Fixed => Length::px(px(value.value(), zoom)),
        LengthType::Calculated => {
            if let Some(tree) = value.tree() {
                let zoomed = Length::calc_tree(tree.zoomed(zoom));
                return if value.is_non_negative_calc() {
                    zoomed.with_non_negative_calc()
                } else {
                    zoomed
                };
            }
            let zoomed = Length::calc_percent_px(value.value(), px(value.calc_offset(), zoom));
            if value.is_non_negative_calc() {
                zoomed.with_non_negative_calc()
            } else {
                zoomed
            }
        }
        // `fit-content(<px>)` keeps its argument in the pixel offset.
        LengthType::FitContent if value.calc_offset() != 0.0 => {
            Length::fit_content_px(px(value.calc_offset(), zoom))
        }
        _ => value,
    }
}

fn position(value: BackgroundPosition, zoom: f64) -> BackgroundPosition {
    match value {
        BackgroundPosition::Percent(_) => value,
        BackgroundPosition::Length(offset) => BackgroundPosition::Length(length(offset, zoom)),
        BackgroundPosition::Edge { end, offset } => BackgroundPosition::Edge {
            end,
            offset: length(offset, zoom),
        },
    }
}

fn stop_position(value: GradientStopPosition, zoom: f64) -> GradientStopPosition {
    match value {
        GradientStopPosition::Auto
        | GradientStopPosition::Percent(_)
        | GradientStopPosition::HintPercent(_) => value,
        GradientStopPosition::Px(offset) => GradientStopPosition::Px(px(offset, zoom)),
        GradientStopPosition::HintPx(offset) => GradientStopPosition::HintPx(px(offset, zoom)),
        GradientStopPosition::Calc {
            percent,
            px: offset,
        } => GradientStopPosition::Calc {
            percent,
            px: px(offset, zoom),
        },
        GradientStopPosition::HintCalc {
            percent,
            px: offset,
        } => GradientStopPosition::HintCalc {
            percent,
            px: px(offset, zoom),
        },
    }
}

fn zoom_stops(stops: &mut [GradientStop], zoom: f64) {
    for stop in stops {
        stop.position = stop_position(stop.position, zoom);
    }
}

fn zoom_image(image: &mut CssImage, zoom: f64) {
    match image {
        // An image's natural size is multiplied where it is read.
        CssImage::Raster(_) => {}
        CssImage::LinearGradient(gradient) => zoom_stops(&mut gradient.stops, zoom),
        CssImage::RadialGradient(gradient) => {
            if let RadialGradientSize::Explicit(x, y) = &mut gradient.size {
                *x = length(*x, zoom);
                *y = length(*y, zoom);
            }
            gradient.center_x = position(gradient.center_x, zoom);
            gradient.center_y = position(gradient.center_y, zoom);
            zoom_stops(&mut gradient.stops, zoom);
        }
        // Conic stops are angles or percentages.
        CssImage::ConicGradient(gradient) => {
            gradient.center_x = position(gradient.center_x, zoom);
            gradient.center_y = position(gradient.center_y, zoom);
        }
    }
}

fn zoom_layers(layers: &mut [BackgroundLayer], zoom: f64) {
    for layer in layers {
        zoom_image(&mut layer.image, zoom);
        layer.position_x = position(layer.position_x, zoom);
        layer.position_y = position(layer.position_y, zoom);
        if let BackgroundSize::Explicit(width, height) = &mut layer.size {
            *width = length(*width, zoom);
            *height = length(*height, zoom);
        }
    }
}

fn zoom_linear_gradient(gradient: &mut LinearGradient, zoom: f64) {
    for stop in &mut gradient.stops {
        stop.position = stop_position(stop.position, zoom);
    }
}

/// Slices are numbers in the image's own pixels, or percentages; both stay.
fn zoom_border_image(image: &mut BorderImage, zoom: f64) {
    zoom_image(&mut image.source, zoom);
    for side in image.width.iter_mut().chain(&mut image.outset) {
        if let BorderImageLength::Length(value) = side {
            *value = length(*value, zoom);
        }
    }
}

fn track_breadth(value: GridTrackBreadth, zoom: f64) -> GridTrackBreadth {
    match value {
        GridTrackBreadth::Length(size) => GridTrackBreadth::Length(length(size, zoom)),
        GridTrackBreadth::FitContent(limit) => GridTrackBreadth::FitContent(length(limit, zoom)),
        GridTrackBreadth::Auto
        | GridTrackBreadth::MinContent
        | GridTrackBreadth::MaxContent
        | GridTrackBreadth::Flex(_) => value,
    }
}

fn zoom_track(track: &mut GridTrackSize, zoom: f64) {
    *track = match *track {
        GridTrackSize::Breadth(value) => GridTrackSize::Breadth(track_breadth(value, zoom)),
        GridTrackSize::MinMax { min, max } => GridTrackSize::MinMax {
            min: track_breadth(min, zoom),
            max: track_breadth(max, zoom),
        },
    };
}

fn zoom_track_components(components: &mut [GridTrackComponent], zoom: f64) {
    for component in components {
        match component {
            GridTrackComponent::LineNames(_) => {}
            GridTrackComponent::Track(track) => zoom_track(track, zoom),
            GridTrackComponent::Repeat { tracks, .. } => zoom_track_components(tracks, zoom),
        }
    }
}

fn zoom_track_list(list: &mut GridTrackList, zoom: f64) {
    if let GridTrackList::Tracks(components) = list {
        zoom_track_components(components, zoom);
    }
}

fn zoom_intrinsic_length(value: &mut ContainIntrinsicLength, zoom: f64) {
    if let Some(fallback) = &mut value.fallback {
        *fallback = length(*fallback, zoom);
    }
}

fn zoom_shape(shape: &mut ShapeOutside, zoom: f64) {
    match shape {
        ShapeOutside::None
        | ShapeOutside::MarginBox
        | ShapeOutside::BorderBox
        | ShapeOutside::PaddingBox
        | ShapeOutside::ContentBox => {}
        ShapeOutside::Inset { offsets, radii } => {
            for offset in offsets {
                *offset = length(*offset, zoom);
            }
            for radius in radii {
                *radius = (px(radius.0, zoom), px(radius.1, zoom));
            }
        }
        ShapeOutside::Circle {
            radius,
            center_x,
            center_y,
        } => {
            *radius = length(*radius, zoom);
            *center_x = position(*center_x, zoom);
            *center_y = position(*center_y, zoom);
        }
        ShapeOutside::Polygon(points) => {
            for (x, y) in points {
                *x = length(*x, zoom);
                *y = length(*y, zoom);
            }
        }
    }
}

/// `scale(zoom) · matrix · scale(1 / zoom)`: translations are multiplied and
/// the perspective row is divided.
fn zoom_matrix(matrix: &mut TransformMatrix, zoom: f64) {
    for index in [12, 13, 14] {
        matrix.0[index] *= zoom;
    }
    for index in [3, 7, 11] {
        matrix.0[index] /= zoom;
    }
}

fn affine(value: Transform2D, zoom: f64) -> Transform2D {
    Transform2D {
        e: px(value.e, zoom),
        f: px(value.f, zoom),
        ..value
    }
}

fn matrix_3d(value: Transform3D, zoom: f64) -> Transform3D {
    let mut matrix = TransformMatrix(value.0.map(f64::from));
    zoom_matrix(&mut matrix, zoom);
    matrix.raster_matrix()
}

/// Multiplies what [`map_transform_lengths`] does not reach: the matrices, and
/// a composed perspective depth.
fn zoom_transform_matrices(list: &mut TransformList, zoom: f64) {
    for operation in &mut list.0 {
        match operation {
            TransformOperation::Matrix(value) => *value = affine(*value, zoom),
            TransformOperation::Matrix3d(value) => *value = matrix_3d(*value, zoom),
            TransformOperation::Interpolated { from, to, .. }
            | TransformOperation::PendingInterpolation { from, to, .. } => {
                zoom_transform_matrices(from, zoom);
                zoom_transform_matrices(to, zoom);
            }
            TransformOperation::PendingAccumulation { underlying, effect } => {
                zoom_transform_matrices(underlying, zoom);
                zoom_transform_matrices(effect, zoom);
            }
            TransformOperation::Resolved(value) => match &mut **value {
                ResolvedTransformOperation::Matrix { value, .. } => zoom_matrix(value, zoom),
                ResolvedTransformOperation::Perspective(Some(depth)) => *depth *= zoom,
                ResolvedTransformOperation::Perspective(None)
                | ResolvedTransformOperation::Translate { .. }
                | ResolvedTransformOperation::Scale { .. }
                | ResolvedTransformOperation::Rotate { .. } => {}
            },
            TransformOperation::Translate(..)
            | TransformOperation::Translate3d(..)
            | TransformOperation::Scale(..)
            | TransformOperation::Scale3d(..)
            | TransformOperation::Rotate(_)
            | TransformOperation::Rotate3d { .. }
            | TransformOperation::Perspective(_) => {}
        }
    }
}

fn transform_list(list: &TransformList, zoom: f64) -> TransformList {
    let mut zoomed = map_transform_lengths(list, &|value| match value {
        LengthValue::Computed(value) => LengthValue::Computed(length(value, zoom)),
        relative => relative,
    });
    zoom_transform_matrices(&mut zoomed, zoom);
    zoomed
}

/// Multiply every length in `fields`. The pattern names every field, so a new
/// one cannot be added to the computed style without a decision here.
fn zoom_fields(fields: &mut ComputedStyleFields, zoom: f64) {
    let ComputedStyleFields {
        raster_configuration,
        device_scale_factor,
        overflow_clip_margin,
        width,
        height,
        min_width,
        min_height,
        max_width,
        max_height,
        margin_top,
        margin_right,
        margin_bottom,
        margin_left,
        top,
        right,
        bottom,
        left,
        padding_top,
        padding_right,
        padding_bottom,
        padding_left,
        border_top_width,
        border_right_width,
        border_bottom_width,
        border_left_width,
        line_width_fractions,
        outline_width,
        outline_offset,
        border_top_left_radius,
        border_top_right_radius,
        border_bottom_right_radius,
        border_bottom_left_radius,
        border_radius_percent,
        border_radius_lengths,
        background_linear_gradient,
        background_layers,
        mask_layers,
        border_image,
        box_shadow,
        row_gap,
        column_gap,
        flex_basis,
        border_spacing,
        grid_template_columns,
        grid_template_rows,
        grid_auto_columns,
        grid_auto_rows,
        contain_intrinsic_width,
        contain_intrinsic_height,
        scroll_padding_top,
        scroll_padding_right,
        scroll_padding_bottom,
        scroll_padding_left,
        scroll_margin_top,
        scroll_margin_right,
        scroll_margin_bottom,
        scroll_margin_left,
        object_position,
        transform,
        native_transform,
        transform_matrix,
        own_transform,
        transform_origin,
        filter_blur,
        clip_path_inset,
        shape_outside,
        shape_margin,
        font_size,
        line_height,
        letter_spacing,
        word_spacing,
        text_indent,
        text_decoration_thickness,
        text_underline_offset,
        vertical_align,
        text_shadow,
        tab_size,
        column_width,
        column_height,
        column_rule_width,
        first_line_style,
        first_letter_style,
        marker_style,
        placeholder_style,
        perspective,
        perspective_origin,
        text_stroke_width,
        // Not lengths.
        mask_images: _,
        mask_positions: _,
        mask_sizes: _,
        mask_repeats: _,
        mask_origins: _,
        mask_clips: _,
        mask_composites: _,
        background_blend_modes: _,
        transform_style: _,
        transform_box: _,
        backface_visibility: _,
        zoom: _,
        field_sizing: _,
        print_color_adjust: _,
        forced_color_adjust: _,
        page_color: _,
        text_stroke_color: _,
        display: _,
        list_item_is_flow_root: _,
        original_display: _,
        list_style_position: _,
        list_style_type: _,
        position: _,
        anchor_name: _,
        position_anchor: _,
        position_area: _,
        position_try_fallbacks: _,
        position_try_order: _,
        position_visibility: _,
        anchor_scope: _,
        container_axes: _,
        anchored,
        establishes_transform_containing_block: _,
        will_change_transform: _,
        transition_property: _,
        transition_duration: _,
        transition_timing_function: _,
        transition_delay: _,
        transition_behavior: _,
        animation_name: _,
        animation_duration: _,
        animation_timing_function: _,
        animation_delay: _,
        animation_iteration_count: _,
        animation_direction: _,
        animation_fill_mode: _,
        animation_play_state: _,
        animation_composition: _,
        // Their lengths are zoomed where the timelines are measured.
        animation_timeline: _,
        animation_range_start: _,
        animation_range_end: _,
        scroll_timeline_name: _,
        scroll_timeline_axis: _,
        view_timeline_name: _,
        view_timeline_axis: _,
        view_timeline_inset: _,
        timeline_scope: _,
        clip,
        float: _,
        clear: _,
        overflow_x: _,
        overflow_y: _,
        resize: _,
        scrollbar_width: _,
        scrollbar_gutter: _,
        overflow_clip_box: _,
        scrollbar_thumb_color: _,
        scrollbar_track_color: _,
        box_sizing: _,
        visibility: _,
        pointer_events: _,
        direction: _,
        border_top_style: _,
        border_right_style: _,
        border_bottom_style: _,
        border_left_style: _,
        border_top_color: _,
        border_right_color: _,
        border_bottom_color: _,
        border_left_color: _,
        outline_style: _,
        outline_color: _,
        background_color: _,
        background_current_color: _,
        background_clip: _,
        background_attachment: _,
        color: _,
        text_fill_color: _,
        opacity: _,
        z_index: _,
        flex_direction: _,
        flex_wrap: _,
        justify_content: _,
        align_items: _,
        align_content: _,
        flex_grow: _,
        flex_shrink: _,
        align_self: _,
        order: _,
        table_layout: _,
        border_collapse: _,
        caption_side: _,
        empty_cells: _,
        grid_auto_flow: _,
        grid_column: _,
        grid_row: _,
        grid_template_areas: _,
        justify_items: _,
        justify_self: _,
        margin_trim: _,
        contain: _,
        content_visibility: _,
        container_type: _,
        container_names: _,
        scroll_marker_group: _,
        scroll_target_group: _,
        scroll_snap_align: _,
        scroll_snap_axis: _,
        scroll_snap_strictness: _,
        scroll_snap_stop: _,
        scroll_snap_align_block: _,
        scroll_snap_align_inline: _,
        object_fit: _,
        filter_grayscale: _,
        filter,
        backdrop_filter,
        clip_path,
        translate,
        rotate: _,
        scale: _,
        mix_blend_mode: _,
        isolation: _,
        will_change: _,
        user_select: _,
        touch_action: _,
        appearance: _,
        color_scheme: _,
        image_rendering: _,
        caret_color: _,
        accent_color: _,
        scroll_behavior: _,
        overscroll_behavior_x: _,
        overscroll_behavior_y: _,
        tap_highlight_color: _,
        // Paint reads the composed layers.
        background_images: _,
        webkit_box_display: _,
        background_position_x: _,
        background_position_y: _,
        background_sizes: _,
        background_repeats: _,
        background_origins: _,
        background_clips: _,
        background_attachments: _,
        shape_image_threshold: _,
        animation_snapshot: _,
        active_transform_animation: _,
        active_opacity_animation: _,
        text_align: _,
        white_space: _,
        font_family: _,
        font_weight: _,
        font_style: _,
        font_stretch: _,
        font_kerning: _,
        native_control_text: _,
        embedded_document_text: _,
        native_button_text_metrics: _,
        font_variant_caps: _,
        font_variant_ligatures: _,
        font_variant_numeric: _,
        font_variant_east_asian: _,
        font_variant_position: _,
        font_variant_alternates: _,
        font_variant_emoji: _,
        font_size_adjust: _,
        font_optical_sizing: _,
        font_synthesis_weight: _,
        font_synthesis_style: _,
        font_synthesis_small_caps: _,
        font_synthesis_position: _,
        font_feature_settings: _,
        font_variation_settings: _,
        font_language_override: _,
        text_align_last: _,
        text_justify: _,
        word_break: _,
        overflow_wrap: _,
        line_break: _,
        hyphens: _,
        hyphenate_limit_chars: _,
        hyphenate_character: _,
        white_space_collapse: _,
        text_wrap_mode: _,
        text_wrap_style: _,
        text_autospace: _,
        text_spacing_trim: _,
        text_decoration_line: _,
        text_decoration_style: _,
        text_decoration_color: _,
        text_underline_position: _,
        text_decoration_skip_ink: _,
        text_transform: _,
        text_overflow: _,
        text_size_adjust: _,
        content: _,
        counter_reset: _,
        counter_set: _,
        counter_increment: _,
        quotes: _,
        line_clamp: _,
        block_ellipsis: _,
        webkit_box_orient: _,
        legacy_webkit_box: _,
        legacy_webkit_line_clamp: _,
        unicode_bidi: _,
        writing_mode: _,
        text_orientation: _,
        text_rendering: _,
        font_smoothing: _,
        hanging_punctuation: _,
        text_emphasis_mark: _,
        text_emphasis_fill: _,
        text_emphasis_position: _,
        text_emphasis_color: _,
        text_combine_upright: _,
        ruby_position: _,
        ruby_align: _,
        ruby_overhang: _,
        font_palette: _,
        locale: _,
        orphans: _,
        widows: _,
        break_before: _,
        break_after: _,
        break_inside: _,
        box_decoration_break: _,
        column_count: _,
        column_fill: _,
        column_wrap: _,
        column_span: _,
        column_rule_style: _,
        column_rule_color: _,
        aspect_ratio: _,
        is_first_letter_pseudo: _,
        text_wrap: _,
        initial_letter: _,
        text_box_edge: _,
        text_box_trim: _,
        // SVG lengths are user units; the outer `svg`'s transform has the zoom.
        fill: _,
        stroke: _,
        fill_opacity: _,
        stroke_opacity: _,
        fill_rule: _,
        clip_rule: _,
        stroke_width: _,
        stroke_linecap: _,
        stroke_linejoin: _,
        stroke_miterlimit: _,
        stroke_dasharray: _,
        stroke_dashoffset: _,
        paint_order: _,
        vector_effect: _,
        shape_rendering: _,
        svg_x: _,
        svg_y: _,
        svg_cx: _,
        svg_cy: _,
        svg_r: _,
        svg_rx: _,
        svg_ry: _,
        stop_color: _,
        stop_opacity: _,
        text_anchor: _,
        dominant_baseline: _,
        mask_image: _,
        mask_type: _,
        marker_start: _,
        marker_mid: _,
        marker_end: _,
        custom_properties: _,
        font_size_basis: _,
        outline_auto: _,
        native_frame: _,
        decorations,
    } = fields;

    *raster_configuration = raster_configuration.at_display_scale(zoom);
    *device_scale_factor = 1.0;

    for value in [
        width,
        height,
        min_width,
        min_height,
        max_width,
        max_height,
        margin_top,
        margin_right,
        margin_bottom,
        margin_left,
        top,
        right,
        bottom,
        left,
        padding_top,
        padding_right,
        padding_bottom,
        padding_left,
        flex_basis,
        scroll_padding_top,
        scroll_padding_right,
        scroll_padding_bottom,
        scroll_padding_left,
        scroll_margin_top,
        scroll_margin_right,
        scroll_margin_bottom,
        scroll_margin_left,
        shape_margin,
        text_indent,
        text_underline_offset,
    ] {
        *value = length(*value, zoom);
    }
    for value in [
        overflow_clip_margin,
        filter_blur,
        font_size,
        letter_spacing,
        word_spacing,
    ] {
        *value = px(*value, zoom);
    }
    for (value, fraction) in [
        border_top_width,
        border_right_width,
        border_bottom_width,
        border_left_width,
        outline_width,
        column_rule_width,
    ]
    .into_iter()
    .zip(line_width_fractions)
    {
        *value = snapped_width(*value, fraction.take(), zoom);
    }
    *outline_offset = snapped_width(*outline_offset, None, zoom);
    for value in [row_gap, column_gap, column_width, column_height]
        .into_iter()
        .flatten()
    {
        *value = length(*value, zoom);
    }
    for operation in filter.iter_mut().chain(backdrop_filter) {
        *operation = operation.zoomed(zoom);
    }
    // A reference is to an SVG shape, in user units.
    if let crate::SvgReference::Shape(shape) = clip_path {
        *shape = shape.zoomed(zoom);
    }
    if let Some(translate) = translate {
        translate.x = length(translate.x, zoom);
        translate.y = length(translate.y, zoom);
        translate.z = px(translate.z, zoom);
    }
    for value in [perspective, text_stroke_width] {
        *value = length(*value, zoom);
    }
    for pair in [border_spacing, transform_origin, perspective_origin] {
        *pair = (length(pair.0, zoom), length(pair.1, zoom));
    }

    // The numeric radius repeats its source length's value, which is a
    // percentage for `Percent` and `calc()`.
    let corners = [
        border_top_left_radius,
        border_top_right_radius,
        border_bottom_right_radius,
        border_bottom_left_radius,
    ];
    for ((radius, percent), lengths) in corners
        .into_iter()
        .zip(border_radius_percent)
        .zip(border_radius_lengths)
    {
        if let Some((x, y)) = lengths {
            *x = length(*x, zoom);
            *y = length(*y, zoom);
            *radius = (x.value(), y.value());
        } else {
            if !percent.0 {
                radius.0 = px(radius.0, zoom);
            }
            if !percent.1 {
                radius.1 = px(radius.1, zoom);
            }
        }
    }

    if let Some(gradient) = background_linear_gradient {
        zoom_linear_gradient(gradient, zoom);
    }
    zoom_layers(background_layers, zoom);
    zoom_layers(mask_layers, zoom);
    if let Some(image) = border_image {
        zoom_border_image(image, zoom);
    }
    for shadow in box_shadow {
        shadow.offset_x = px(shadow.offset_x, zoom);
        shadow.offset_y = px(shadow.offset_y, zoom);
        shadow.blur_radius = px(shadow.blur_radius, zoom);
        shadow.spread_radius = px(shadow.spread_radius, zoom);
    }
    for shadow in text_shadow {
        shadow.offset_x = px(shadow.offset_x, zoom);
        shadow.offset_y = px(shadow.offset_y, zoom);
        shadow.blur_radius = px(shadow.blur_radius, zoom);
    }

    zoom_track_list(grid_template_columns, zoom);
    zoom_track_list(grid_template_rows, zoom);
    for track in grid_auto_columns.iter_mut().chain(grid_auto_rows) {
        zoom_track(track, zoom);
    }
    zoom_intrinsic_length(contain_intrinsic_width, zoom);
    zoom_intrinsic_length(contain_intrinsic_height, zoom);
    *object_position = ObjectPosition {
        x: position(object_position.x, zoom),
        y: position(object_position.y, zoom),
    };

    *transform = affine(*transform, zoom);
    if let Some(list) = native_transform {
        *list = transform_list(list, zoom);
    }
    if let Some(list) = own_transform {
        *list = transform_list(list, zoom);
    }
    if let Some(matrix) = transform_matrix {
        zoom_matrix(matrix, zoom);
    }
    if let Some(rect) = clip {
        *rect = rect.zoomed(zoom);
    }
    if let Some(inset) = clip_path_inset {
        for side in inset {
            *side = length(*side, zoom);
        }
    }
    zoom_shape(shape_outside, zoom);

    if let LineHeight::Length(value) = line_height {
        *value = px(*value, zoom);
    }
    if let Some(anchored) = anchored {
        let anchored = std::sync::Arc::make_mut(anchored);
        anchored.area = anchored.area.map(|inset| inset * zoom as f32);
        anchored.shift = anchored.shift.map(|by| by * zoom as f32);
        anchored.center = anchored
            .center
            .map(|center| center.map(|center| center * zoom as f32));
    }
    *decorations = crate::decorations::zoomed(decorations, zoom as f32);
    if let TextDecorationThickness::Length(value) = text_decoration_thickness {
        *value = px(*value, zoom);
    }
    if let VerticalAlign::Length(value) = vertical_align {
        *value = px(*value, zoom);
    }
    if let TabSize::Length(value) = tab_size {
        *value = px(*value, zoom);
    }

    for style in [
        first_line_style,
        first_letter_style,
        marker_style,
        placeholder_style,
    ]
    .into_iter()
    .flatten()
    {
        **style = style.zoomed(zoom);
    }
}

#[cfg(test)]
#[path = "zoom_tests.rs"]
mod tests;
