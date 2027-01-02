//! Painting of the form controls the browser draws (`div_dom::BrowserControl`,
//! `StylePreset::BROWSER`): frames, labels, and the colours of each state.
//!
//! CSS leaves a control's look to the browser. The colours and shapes here are
//! fitted to pinned Chromium 147: the cases `look-*` of
//! `tests/fidelity/fixtures/ua-defaults-v1` compare every pixel.

use div_dom::BrowserControl;
use div_layout::browser_control::{
    file_button_space, file_button_style, is_list_box, label_line, label_top, DROP_DOWN_SPACE,
};

use div_text::shaping::ShapeResult;

use super::*;

/// The alpha of a disabled control's edge and of a disabled button's face.
const DISABLED_ALPHA: u8 = 77;

fn control(doc: &Document, node: NodeId) -> Option<&BrowserControl> {
    doc.node(node).browser_control.as_deref()
}

/// A control's state, as its colours distinguish it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Rest,
    Hovered,
    Pressed,
    Disabled,
}

/// The state of a control the browser draws; `Rest` for any other.
fn state(doc: &Document, node: NodeId) -> State {
    match control(doc, node) {
        None => State::Rest,
        Some(_)
            if doc.effective_form_control_disabled(node)
                && !matches!(
                    doc.node(node).form_control,
                    Some(FormControlRole::Progress | FormControlRole::Meter)
                ) =>
        {
            State::Disabled
        }
        Some(control) if control.active => State::Pressed,
        // The native hover look depends on device capability, not just a
        // pointer hit. Injected moves can still reach a number field's arrows.
        Some(control) if control.hovered && doc.mouse_available() => State::Hovered,
        Some(_) => State::Rest,
    }
}

fn gray(level: u8, alpha: u8) -> Color {
    Color::from_rgba8(level, level, level, alpha)
}

/// The user's own colours. A control has them whatever its
/// `forced-color-adjust` says, but for an accent of the page's own
/// (`forced-colors-v1`).
fn forced(doc: &Document) -> Option<div_style::ForcedColors> {
    doc.forced_colors
}

fn rgb([red, green, blue]: [u8; 3]) -> Color {
    Color::from_rgba8(red, green, blue, 255)
}

/// The colour of a control's one-pixel edge.
pub(super) fn edge_color(doc: &Document, node: NodeId) -> Color {
    if let Some(forced) = forced(doc) {
        return if state(doc, node) == State::Disabled {
            rgb(forced.gray_text)
        } else {
            rgb(forced.button_text)
        };
    }
    edge_in(dark(doc, node), state(doc, node))
}

fn edge_in(dark: bool, state: State) -> Color {
    match (state, dark) {
        (State::Rest, false) => gray(118, 255),
        (State::Hovered, false) => gray(79, 255),
        (State::Pressed, false) => gray(141, 255),
        (State::Disabled, false) => gray(118, DISABLED_ALPHA),
        (State::Rest, true) => gray(133, 255),
        (State::Hovered, true) => gray(172, 255),
        (State::Pressed, true) => gray(110, 255),
        (State::Disabled, true) => gray(98, 255),
    }
}

/// The colour of the edge of a slider's or progress bar's track.
pub(super) fn track_edge_color(doc: &Document, node: NodeId) -> Color {
    if forced(doc).is_some() {
        return edge_color(doc, node);
    }
    let state = state(doc, node);
    match (state, accent_is_dark_scheme(doc, node)) {
        (State::Rest, false) => gray(117, 128),
        (State::Disabled, false) => gray(118, DISABLED_ALPHA),
        (_, false) => Color {
            a: 128.0 / 255.0,
            ..edge_in(false, state)
        },
        (_, true) => edge_in(true, state),
    }
}

/// The colour of a button's face.
pub(super) fn button_color(doc: &Document, node: NodeId) -> Color {
    if let Some(forced) = forced(doc) {
        return rgb(forced.button_face);
    }
    match (state(doc, node), dark(doc, node)) {
        (State::Rest, true) => gray(107, 255),
        (State::Hovered, true) => gray(123, 255),
        (State::Pressed, true) => gray(97, 255),
        (State::Disabled, true) => gray(54, 255),
        (state, false) => light_face(state),
    }
}

fn light_face(state: State) -> Color {
    match state {
        State::Rest => gray(239, 255),
        State::Hovered => gray(229, 255),
        State::Pressed => gray(245, 255),
        State::Disabled => gray(239, DISABLED_ALPHA),
    }
}

/// The colour of a slider's or progress bar's track.
pub(super) fn track_color(doc: &Document, node: NodeId) -> Color {
    if let Some(forced) = forced(doc) {
        return rgb(forced.canvas);
    }
    match state(doc, node) {
        State::Disabled if accent_is_dark_scheme(doc, node) => gray(54, 255),
        _ if accent_is_dark_scheme(doc, node) => gray(DARK_FACE, 255),
        state => light_face(state),
    }
}

/// The colour inside a field, a drop-down, a checkbox or a radio button.
pub(super) fn field_color(doc: &Document, node: NodeId) -> Color {
    if let Some(forced) = forced(doc) {
        return rgb(forced.canvas);
    }
    match (dark(doc, node), state(doc, node)) {
        (true, _) => gray(DARK_FACE, 255),
        (false, State::Disabled) => gray(255, 153),
        (false, _) => gray(255, 255),
    }
}

/// The colour inside a checkbox or a radio button. One that shows its accent
/// has the colours that go with the accent, inside as well.
pub(super) fn box_color(doc: &Document, node: NodeId, checked: bool) -> Color {
    if let Some(forced) = forced(doc) {
        return rgb(forced.canvas);
    }
    if !checked || control(doc, node).is_none() || state(doc, node) == State::Disabled {
        field_color(doc, node)
    } else if accent_is_dark_scheme(doc, node) {
        gray(DARK_FACE, 255)
    } else {
        gray(255, 255)
    }
}

/// What a disabled checkbox or radio button has below its field: a grey veil,
/// or the dark field's colour once more, which shows in the round edge.
pub(super) fn disabled_ground(doc: &Document, node: NodeId) -> Color {
    if let Some(forced) = forced(doc) {
        return rgb(forced.canvas);
    }
    if dark(doc, node) {
        gray(DARK_FACE, 255)
    } else {
        gray(169, 51)
    }
}

/// The colour of a check mark: light, or dark on a light accent.
pub(super) fn mark_color(doc: &Document, node: NodeId) -> Color {
    if let Some(forced) = forced(doc) {
        return if state(doc, node) == State::Disabled {
            rgb(forced.canvas)
        } else {
            rgb(forced.highlight_text)
        };
    }
    if accent_is_dark_scheme(doc, node) {
        gray(DARK_FACE, 255)
    } else if state(doc, node) == State::Disabled {
        gray(255, 153)
    } else {
        gray(255, 255)
    }
}

/// The face of dark fields and tracks, and the dark mark.
const DARK_FACE: u8 = 59;

/// Whether the control's used `color-scheme` is dark.
pub(super) fn dark(doc: &Document, node: NodeId) -> bool {
    control(doc, node).is_some_and(|control| control.dark)
}

/// Whether what surrounds the control's accent has the dark scheme's colours:
/// the control's scheme, unless the accent stands out less than 3:1 from it. In
/// a light scheme that is a white mark or a track's grey.
fn accent_is_dark_scheme(doc: &Document, node: NodeId) -> bool {
    if control(doc, node).is_none() {
        return false;
    }
    if state(doc, node) == State::Disabled {
        // The accent is not shown.
        return dark(doc, node);
    }
    let accent = luminance(rest_accent(doc, node));
    let contrast = |color: Color| {
        let (a, b) = (accent + 0.05, luminance(color) + 0.05);
        a.max(b) / a.min(b)
    };
    if dark(doc, node) {
        contrast(gray(DARK_FACE, 255)) >= 3.0
    } else {
        let around = if has_mark(doc, node) {
            Color::WHITE
        } else {
            light_face(State::Rest)
        };
        contrast(around) < 3.0
    }
}

/// Relative luminance (WCAG 2.2).
fn luminance(color: Color) -> f32 {
    let linear = |value: f32| {
        if value <= 0.040_45 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

/// The control's `accent-color`. A translucent one lies on the canvas of the
/// control's scheme, whatever is behind the control.
fn own_accent(doc: &Document, node: NodeId) -> Option<Color> {
    let style = &doc.node(node).style;
    let color = style.accent_color.as_ref()?.resolve(&style.color);
    let canvas = if dark(doc, node) { 18.0 / 255.0 } else { 1.0 };
    let on_canvas = |value: f32| value * color.a + canvas * (1.0 - color.a);
    Some(Color {
        r: on_canvas(color.r),
        g: on_canvas(color.g),
        b: on_canvas(color.b),
        a: 1.0,
    })
}

/// Whether the control has the browser's own accent, neither the author's nor
/// the system's.
fn has_standard_accent(doc: &Document, node: NodeId) -> bool {
    own_accent(doc, node).is_none() && doc.platform_accent_color(false).is_none()
}

/// The accent of a control that nothing points at.
fn rest_accent(doc: &Document, node: NodeId) -> Color {
    let dark = dark(doc, node);
    if dark && has_standard_accent(doc, node) {
        return Color::from_rgba8(153, 200, 255, 255);
    }
    own_accent(doc, node)
        .or_else(|| {
            let accent = doc.platform_accent_color(dark)?;
            Some(if cfg!(target_os = "macos") && has_mark(doc, node) {
                below_white(accent)
            } else {
                accent
            })
        })
        .unwrap_or_else(|| doc.form_control_accent())
}

/// Whether the accent is the ground of a mark, as in a checkbox and a radio
/// button, and not the filled part of a track.
fn has_mark(doc: &Document, node: NodeId) -> bool {
    matches!(
        doc.node(node).form_control,
        Some(FormControlRole::Checkbox | FormControlRole::Radio)
    )
}

/// The system's accent as Chromium has it below a mark on macOS, in a dark
/// scheme too: with as little of a dark grey over it as makes white stand out
/// 3:1 from it (ledger F0086).
fn below_white(accent: Color) -> Color {
    const DARK: [f32; 3] = [32.0, 33.0, 36.0];
    let darker = |alpha: u8| {
        let part = f32::from(alpha) / 255.0;
        let mix = |value: f32, dark: f32| (value * 255.0 * (1.0 - part) + dark * part).round();
        Color::from_rgba8(
            mix(accent.r, DARK[0]) as u8,
            mix(accent.g, DARK[1]) as u8,
            mix(accent.b, DARK[2]) as u8,
            255,
        )
    };
    (0..=u8::MAX)
        .map(darker)
        .find(|color| 1.05 / (luminance(*color) + 0.05) >= 3.0)
        .unwrap_or(accent)
}

/// The fill of a checked box or button that is disabled.
pub(super) fn disabled_accent(doc: &Document, node: NodeId) -> Color {
    if let Some(forced) = forced(doc) {
        return rgb(forced.gray_text);
    }
    if dark(doc, node) {
        gray(117, 255)
    } else {
        gray(118, DISABLED_ALPHA)
    }
}

/// The accent of a control in its state.
pub(super) fn accent_color(doc: &Document, node: NodeId) -> Color {
    let own = doc.node(node).style.accent_color.is_some();
    if let Some(forced) = forced(doc).filter(|_| !own) {
        return if state(doc, node) == State::Disabled {
            rgb(forced.gray_text)
        } else {
            rgb(forced.highlight)
        };
    }
    let accent = rest_accent(doc, node);
    let lighter = match state(doc, node) {
        State::Disabled if doc.node(node).form_control == Some(FormControlRole::Range) => {
            return gray(if dark(doc, node) { 117 } else { 203 }, 255);
        }
        State::Rest | State::Disabled => return accent,
        State::Hovered => -0.11,
        State::Pressed => 0.11,
    };
    let lighter = if accent_is_dark_scheme(doc, node) {
        -lighter
    } else {
        lighter
    };
    if has_standard_accent(doc, node) {
        // The browser's accent has its own two shades in either scheme.
        return match (dark(doc, node), state(doc, node)) {
            (false, State::Hovered) => Color::from_rgba8(0, 92, 200, 255),
            (false, _) => Color::from_rgba8(55, 147, 255, 255),
            (true, State::Hovered) => Color::from_rgba8(209, 230, 255, 255),
            (true, _) => Color::from_rgba8(97, 169, 255, 255),
        };
    }
    with_lightness_added(accent, lighter)
}

/// `color` with `amount` added to its HSL lightness.
fn with_lightness_added(color: Color, amount: f32) -> Color {
    let channels = [color.r, color.g, color.b];
    let max = channels.into_iter().fold(0.0, f32::max);
    let min = channels.into_iter().fold(1.0, f32::min);
    let lightness = (max + min) / 2.0;
    let chroma_at = |lightness: f32| 1.0 - (2.0 * lightness - 1.0).abs();
    let saturation = if max == min {
        0.0
    } else {
        (max - min) / chroma_at(lightness)
    };
    let wanted = (lightness + amount).clamp(0.0, 1.0);
    let range = saturation * chroma_at(wanted);
    let channel = |value: f32| {
        let position = if max == min {
            0.0
        } else {
            (value - min) / (max - min)
        };
        wanted - range / 2.0 + position * range
    };
    Color {
        r: channel(color.r),
        g: channel(color.g),
        b: channel(color.b),
        ..color
    }
}

fn fill_paint(color: &Color, opacity: f32, smooth: bool) -> Paint {
    let mut paint = Paint::default();
    paint.set_style(PaintStyle::Fill);
    paint.set_anti_alias(smooth);
    set_paint_css_color_with_alpha(&mut paint, color, opacity);
    paint
}

/// A frame with a one-pixel edge and corners of radius 2. A field's edge is
/// not smoothed.
struct Frame {
    face: Color,
    edge: Color,
    smooth: bool,
    disabled: bool,
    /// The CSS `zoom` at the control, which scales the edge and the corners.
    zoom: f32,
}

impl Frame {
    fn draw(&self, canvas: &Canvas, doc: &Document, bounds: Rect, opacity: f32) {
        let line = (line_width(doc) * self.zoom).floor().max(1.0);
        let radius = doc.zoomed(2.0) * self.zoom;
        let middle = bounds.with_inset((line / 2.0, line / 2.0));
        if middle.is_empty() {
            return;
        }
        if self.disabled {
            let paint = fill_paint(&gray(169, 51), opacity, true);
            canvas.draw_round_rect(middle, radius, radius, &paint);
        }
        let mut paint = fill_paint(&self.face, opacity, self.smooth);
        canvas.draw_round_rect(middle, radius, radius, &paint);
        paint.set_style(PaintStyle::Stroke);
        paint.set_stroke_width(line);
        set_paint_css_color_with_alpha(&mut paint, &self.edge, opacity);
        canvas.draw_round_rect(middle, radius, radius, &paint);
    }
}

fn button_frame(doc: &Document, node: NodeId) -> Frame {
    let face = button_color(doc, node);
    Frame {
        zoom: doc.element_zoom(node) as f32,
        face,
        // A dark button has no edge of its own colour.
        edge: if dark(doc, node) && forced(doc).is_none() {
            face
        } else {
            edge_color(doc, node)
        },
        smooth: true,
        disabled: state(doc, node) == State::Disabled && !dark(doc, node) && forced(doc).is_none(),
    }
}

fn snapped(fragment: &Fragment, offset: PhysicalOffset) -> Rect {
    Rect::from_ltrb(
        offset.left.round().to_f32(),
        offset.top.round().to_f32(),
        (offset.left + fragment.size.width).round().to_f32(),
        (offset.top + fragment.size.height).round().to_f32(),
    )
}

/// Where a bar the browser draws starts: on a whole pixel.
pub(super) fn snapped_origin(
    doc: &Document,
    node: NodeId,
    offset: PhysicalOffset,
) -> PhysicalOffset {
    if draws(doc, node) {
        PhysicalOffset::new(offset.left.round(), offset.top.round())
    } else {
        offset
    }
}

/// The edge of a progress bar's `track`, kept inside it.
pub(super) fn paint_track_edge(
    canvas: &Canvas,
    doc: &Document,
    node: NodeId,
    track: Rect,
    opacity: f32,
) {
    let line = line_width(doc);
    let mut paint = fill_paint(&track_edge_color(doc, node), opacity, true);
    paint.set_style(PaintStyle::Stroke);
    paint.set_stroke_width(line);
    let radius = track.height() / 2.0;
    let middle = track.with_inset((line / 2.0, line / 2.0));
    let inner = radius - line / 2.0;
    canvas.save();
    canvas.clip_rrect(
        RRect::new_rect_xy(track, radius, radius),
        ClipOp::Intersect,
        true,
    );
    canvas.draw_round_rect(middle, inner, inner, &paint);
    canvas.restore();
}

/// Whether the browser draws this control, so that the painting for controls
/// styled to look native stays out.
pub(super) fn draws(doc: &Document, node: NodeId) -> bool {
    !node.is_none() && control(doc, node).is_some()
}

/// Whether `paint_frame` replaces the control's CSS background and border.
pub(super) fn replaces_decoration(doc: &Document, fragment: &Fragment) -> bool {
    let node = doc.node(fragment.node_id);
    if !draws(doc, fragment.node_id)
        || !fragment.owns_element_box()
        || !node.form_control_native_appearance
    {
        return false;
    }
    match node.form_control {
        Some(
            FormControlRole::Button
            | FormControlRole::TextInput
            | FormControlRole::TextArea
            | FormControlRole::DateInput
            | FormControlRole::ColorInput,
        ) => node.style.native_frame,
        Some(FormControlRole::Select) => {
            node.style.native_frame && !is_list_box(doc, fragment.node_id)
        }
        // These take neither from an author.
        Some(FormControlRole::Checkbox | FormControlRole::Radio | FormControlRole::Range) => true,
        _ => false,
    }
}

/// The corner radius of the focus ring around a control that has the
/// browser's own look. A select's ring is an ordinary box's.
pub(crate) fn native_ring_radius(doc: &Document, id: NodeId) -> Option<f32> {
    let node = doc.node(id);
    if !draws(doc, id) || !node.form_control_native_appearance {
        return None;
    }
    match node.form_control {
        Some(
            FormControlRole::Button
            | FormControlRole::TextInput
            | FormControlRole::TextArea
            | FormControlRole::DateInput
            | FormControlRole::ColorInput,
        ) if node.style.native_frame => Some(doc.zoomed(2.0)),
        Some(FormControlRole::Checkbox) => Some(doc.zoomed(2.0)),
        // As round as it can be.
        Some(FormControlRole::Radio) => Some(f32::MAX),
        _ => None,
    }
}

/// `style` without the background and border a native look replaces.
pub(super) fn undecorated(style: &ComputedStyle) -> ComputedStyle {
    style.derive(|style| {
        style.background_color = Color::TRANSPARENT;
        style.background_layers.clear();
        style.background_linear_gradient = None;
        style.border_top_style = BorderStyle::None;
        style.border_right_style = BorderStyle::None;
        style.border_bottom_style = BorderStyle::None;
        style.border_left_style = BorderStyle::None;
    })
}

/// The frame of a control that keeps its native look.
pub(super) fn paint_frame(
    canvas: &Canvas,
    fragment: &Fragment,
    doc: &Document,
    offset: PhysicalOffset,
    opacity: f32,
) {
    let bounds = snapped(fragment, offset);
    let node = fragment.node_id;
    match doc.node(node).form_control {
        Some(FormControlRole::Button | FormControlRole::ColorInput) => {
            button_frame(doc, node).draw(canvas, doc, bounds, opacity);
        }
        Some(
            FormControlRole::TextInput
            | FormControlRole::TextArea
            | FormControlRole::DateInput
            | FormControlRole::Select,
        ) => {
            let disabled = state(doc, node) == State::Disabled && !dark(doc, node);
            let one_line = matches!(
                doc.node(node).form_control,
                Some(FormControlRole::TextInput | FormControlRole::DateInput)
            );
            let edge = match state(doc, node) {
                // A single-line field has a pressed edge that shows when
                // the focus ring is suppressed (native-popups-v1, `spins`).
                State::Pressed if one_line => edge_color(doc, node),
                // A pressed field shows its focus ring, not another edge.
                State::Pressed => edge_in(dark(doc, node), State::Rest),
                _ => edge_color(doc, node),
            };
            Frame {
                zoom: doc.element_zoom(node) as f32,
                face: field_color(doc, node),
                edge,
                smooth: false,
                disabled,
            }
            .draw(canvas, doc, bounds, opacity);
        }
        _ => {}
    }
}

/// What a control the browser draws shows inside its frame. `false` leaves
/// the control to the painting it shares with the other presets.
pub(super) fn paint_contents(
    canvas: &Canvas,
    fragment: &Fragment,
    doc: &Document,
    offset: PhysicalOffset,
    opacity: f32,
) -> bool {
    let Some(control) = control(doc, fragment.node_id) else {
        return false;
    };
    let node = doc.node(fragment.node_id);
    match node.form_control {
        Some(FormControlRole::Button) => {
            if let Some(label) = &control.label {
                paint_label(canvas, fragment, doc, offset, opacity, label);
            }
            true
        }
        Some(FormControlRole::Select) => {
            let native = node.form_control_native_appearance;
            if let Some(label) = &control.label {
                let (before, after, _) = DROP_DOWN_SPACE;
                let (left, right) = if native { (before, after) } else { (0.0, 0.0) };
                let (left, right) = (doc.zoomed(left), doc.zoomed(right));
                paint_drop_down_label(canvas, fragment, doc, offset, opacity, label, (left, right));
                if native {
                    paint_arrow(canvas, fragment, doc, offset, opacity);
                }
            }
            true
        }
        Some(FormControlRole::FileInput) => {
            paint_file_field(canvas, fragment, doc, offset, opacity);
            true
        }
        Some(FormControlRole::ColorInput) => {
            paint_swatch(canvas, fragment, doc, offset, opacity);
            true
        }
        Some(FormControlRole::Progress) if !node.style.native_frame => {
            paint_plain_progress(canvas, fragment, doc, offset, opacity);
            true
        }
        Some(FormControlRole::Meter) if !node.style.native_frame => {
            paint_plain_meter(canvas, fragment, doc, offset, opacity);
            true
        }
        _ => false,
    }
}

/// The content box of a control.
pub(super) fn content_box(fragment: &Fragment, offset: PhysicalOffset) -> Rect {
    let (border, padding) = (&fragment.border, &fragment.padding);
    let (width, height) = (fragment.size.width, fragment.size.height);
    Rect::from_ltrb(
        (offset.left + border.left + padding.left).to_f32(),
        (offset.top + border.top + padding.top).to_f32(),
        (offset.left + width - border.right - padding.right).to_f32(),
        (offset.top + height - border.bottom - padding.bottom).to_f32(),
    )
}

/// `style` for a label: its colours under `opacity`, on one normal line.
pub(super) fn label_style(style: &ComputedStyle, opacity: f32) -> ComputedStyle {
    style.derive(|style| {
        style.color.a *= opacity;
        if let div_style::StyleColor::Resolved(color) = &mut style.text_fill_color {
            color.a *= opacity;
        }
    })
}

pub(super) fn shaped(doc: &Document, style: &ComputedStyle, text: &str) -> ShapeResult {
    let font = doc.resolve_font(crate::text_painter::style_to_font_description(style));
    let direction = if style.direction == Direction::Rtl {
        TextDirection::Rtl
    } else {
        TextDirection::Ltr
    };
    TextShaper::new().shape(text, &font, direction)
}

/// The lines of a button's label, each centred in the content box; text that
/// doesn't fit starts at its edge.
fn paint_label(
    canvas: &Canvas,
    fragment: &Fragment,
    doc: &Document,
    offset: PhysicalOffset,
    opacity: f32,
    label: &str,
) {
    let Some(top) = label_top(doc, fragment) else {
        return;
    };
    let style = label_style(&doc.node(fragment.node_id).style, opacity);
    let (ascent, height) = label_line(doc, &style);
    let content = content_box(fragment, offset);
    let mut baseline = (offset.top + top).to_f32() + ascent;
    canvas.save();
    let padding_box = Rect::from_ltrb(
        content.left - fragment.padding.left.to_f32(),
        content.top - fragment.padding.top.to_f32(),
        content.right + fragment.padding.right.to_f32(),
        content.bottom + fragment.padding.bottom.to_f32(),
    );
    canvas.clip_rect(padding_box, ClipOp::Intersect, true);
    for line in label.split('\n') {
        let shape = shaped(doc, &style, line);
        let space = (content.width() - shape.width()).max(0.0);
        let left = content.left + space / 2.0;
        crate::text_painter::paint_text_tracked(canvas, &shape, (left, baseline), &style);
        baseline += height;
    }
    canvas.restore();
}

/// A drop-down's chosen option, at the start of its text space.
fn paint_drop_down_label(
    canvas: &Canvas,
    fragment: &Fragment,
    doc: &Document,
    offset: PhysicalOffset,
    opacity: f32,
    label: &str,
    (before, after): (f32, f32),
) {
    let Some(top) = label_top(doc, fragment) else {
        return;
    };
    let style = label_style(&doc.node(fragment.node_id).style, opacity);
    let (ascent, _) = label_line(doc, &style);
    let mut space = content_box(fragment, offset);
    let rtl = style.direction == Direction::Rtl;
    let (left, right) = if rtl {
        (after, before)
    } else {
        (before, after)
    };
    space.left += left;
    space.right -= right;
    if space.is_empty() {
        return;
    }
    let shape = shaped(doc, &style, label);
    let left = if rtl {
        space.right - shape.width()
    } else {
        space.left
    };
    canvas.save();
    canvas.clip_rect(space, ClipOp::Intersect, true);
    let baseline = (offset.top + top).to_f32() + ascent;
    crate::text_painter::paint_text_tracked(canvas, &shape, (left, baseline), &style);
    canvas.restore();
}

/// A drop-down's arrow: a stroke eight pixels wide and four high, twelve
/// pixels before the padding edge.
fn paint_arrow(
    canvas: &Canvas,
    fragment: &Fragment,
    doc: &Document,
    offset: PhysicalOffset,
    opacity: f32,
) {
    let bounds = snapped(fragment, offset);
    let style = &doc.node(fragment.node_id).style;
    let px = |size: f32| doc.zoomed(size);
    let left = if style.direction == Direction::Rtl {
        bounds.left + fragment.border.left.to_f32().floor() + px(4.0)
    } else {
        bounds.right - fragment.border.right.to_f32().floor() - px(12.0)
    };
    let top = bounds.top + (bounds.height() / 2.0).floor() - px(2.0);
    let mut path = PathBuilder::new();
    path.move_to(Point::new(left, top));
    path.line_to(Point::new(left + px(4.0), top + px(4.0)));
    path.line_to(Point::new(left + px(8.0), top));
    let mut paint = fill_paint(&style.color, opacity, true);
    paint.set_style(PaintStyle::Stroke);
    paint.set_stroke_width(px(2.0));
    canvas.draw_path(&path.detach(), &paint);
}

/// A colour field's colour, in its own edge.
fn paint_swatch(
    canvas: &Canvas,
    fragment: &Fragment,
    doc: &Document,
    offset: PhysicalOffset,
    opacity: f32,
) {
    let line = line_width(doc);
    let bounds = content_box(fragment, offset);
    let swatch = bounds.with_inset((doc.zoomed(2.0), doc.zoomed(4.0)));
    let inside = swatch.with_inset((line, line));
    if inside.is_empty() {
        return;
    }
    // HTML section 4.10.5.1.14: a value that is no simple colour is black.
    let color = doc
        .attribute(fragment.node_id, "value")
        .and_then(simple_color)
        .unwrap_or(Color::BLACK);
    let edge = forced(doc).map_or(gray(119, 255), |forced| forced.canvas_text_color());
    canvas.draw_rect(swatch, &fill_paint(&edge, opacity, false));
    canvas.draw_rect(inside, &fill_paint(&color, opacity, false));
}

/// HTML's "simple colour": `#` and six hexadecimal digits.
fn simple_color(value: &str) -> Option<Color> {
    let digits = value.strip_prefix('#').filter(|digits| digits.len() == 6)?;
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
    Some(Color::from_rgba8(
        channel(0)?,
        channel(2)?,
        channel(4)?,
        255,
    ))
}

/// A file field: its button, and the chosen file's name four pixels after it.
fn paint_file_field(
    canvas: &Canvas,
    fragment: &Fragment,
    doc: &Document,
    offset: PhysicalOffset,
    opacity: f32,
) {
    let id = fragment.node_id;
    let node = doc.node(id);
    let style = label_style(&node.style, opacity);
    let button_style = file_button_style(&style);
    let several = doc.attribute(id, "multiple").is_some();
    let button = shaped(
        doc,
        &button_style,
        if several {
            "Choose Files"
        } else {
            "Choose File"
        },
    );
    let (ascent, line) = label_line(doc, &button_style);
    let content = content_box(fragment, offset);
    let (across, down) = file_button_space(doc);
    let bounds = Rect::from_ltrb(
        content.left.round(),
        content.top.round(),
        (content.left + button.width() + 2.0 * across).round(),
        (content.top + line + 2.0 * down).round(),
    );
    canvas.save();
    canvas.clip_rect(content, ClipOp::Intersect, true);
    button_frame(doc, id).draw(canvas, doc, bounds, opacity);
    let baseline = content.top + down + ascent;
    let disabled = doc.effective_form_control_disabled(id);
    let label_color = match forced(doc) {
        Some(forced) if disabled => Some(rgb(forced.gray_text)),
        Some(forced) => Some(rgb(forced.button_text)),
        None => disabled.then(|| Color::from_rgba8(16, 16, 16, DISABLED_ALPHA)),
    };
    let button_style = match label_color {
        Some(color) => button_style.derive(|style| style.color = color),
        None => button_style,
    };
    crate::text_painter::paint_text_tracked(
        canvas,
        &button,
        (content.left + across, baseline),
        &button_style,
    );
    let name = control(doc, id).and_then(|control| control.label.as_deref());
    let name = shaped(doc, &style, name.unwrap_or_default());
    let left = content.left + button.width() + 2.0 * across + doc.zoomed(4.0);
    crate::text_painter::paint_text_tracked(canvas, &name, (left, baseline), &style);
    canvas.restore();
}

/// A progress bar whose native look an author's background or border took:
/// a green bar on a gray one.
fn paint_plain_progress(
    canvas: &Canvas,
    fragment: &Fragment,
    doc: &Document,
    offset: PhysicalOffset,
    opacity: f32,
) {
    let track = content_box(fragment, offset).round();
    let track = Rect::from_irect(track);
    if let Some(theme) = theme_of_bars(doc, fragment.node_id) {
        // Both parts take the ground's colour, so Chromium shows no bar.
        canvas.draw_rect(track, &fill_paint(&theme.canvas_color(), opacity, false));
        return;
    }
    canvas.draw_rect(track, &fill_paint(&gray(128, 255), opacity, false));
    if let Some(fraction) = progress_fraction(doc, fragment.node_id) {
        let width = (track.width() * fraction).round();
        canvas.draw_rect(
            started_part(doc, fragment.node_id, track, width),
            &fill_paint(&Color::from_rgba8(0, 128, 0, 255), opacity, false),
        );
    }
}

/// The user's own colours for the parts of a bar without its native look,
/// which are boxes and follow `forced-color-adjust` as such.
fn theme_of_bars(doc: &Document, node: NodeId) -> Option<div_style::ForcedColors> {
    let adjust = doc.node(node).style.forced_color_adjust;
    forced(doc).filter(|_| adjust == div_style::ForcedColorAdjust::Auto)
}

/// The part of a bar `width` long, from the side its text starts on.
pub(super) fn started_part(doc: &Document, node: NodeId, track: Rect, width: f32) -> Rect {
    if doc.node(node).style.direction == div_style::Direction::Rtl {
        Rect::from_ltrb(track.right - width, track.top, track.right, track.bottom)
    } else {
        Rect::from_ltrb(track.left, track.top, track.left + width, track.bottom)
    }
}

/// A meter without its native look: a bar half as high as its content box,
/// shaded from top to bottom.
fn paint_plain_meter(
    canvas: &Canvas,
    fragment: &Fragment,
    doc: &Document,
    offset: PhysicalOffset,
    opacity: f32,
) {
    let content = content_box(fragment, offset);
    let height = content.height() / 2.0;
    let top = content.top + height / 2.0;
    let track = Rect::from_ltrb(content.left, top, content.right, top + height);
    let track = Rect::from_irect(track.round());
    let (fraction, rank) = meter_value(doc, fragment.node_id);
    let width = (track.width() * fraction).round();
    let value = started_part(doc, fragment.node_id, track, width);
    if let Some(theme) = theme_of_bars(doc, fragment.node_id) {
        canvas.draw_rect(track, &fill_paint(&theme.canvas_color(), opacity, false));
        canvas.draw_rect(value, &fill_paint(&theme.highlight_color(), opacity, false));
        return;
    }
    let (edge, light, middle) = match rank {
        MeterRank::Good => ((170, 221, 119), (204, 238, 170), (119, 170, 51)),
        MeterRank::Fair => ((255, 238, 119), (255, 255, 204), (221, 187, 51)),
        MeterRank::Poor => ((255, 119, 119), (255, 204, 204), (221, 68, 68)),
    };
    let empty = ((221, 221, 221), (238, 238, 238), (204, 204, 204));
    for (rect, (edge, light, middle)) in [(track, empty), (value, (edge, light, middle))] {
        let color = |(r, g, b): (u8, u8, u8)| {
            let color = Color::from_rgba8(r, g, b, 255);
            Color4f::new(color.r, color.g, color.b, opacity)
        };
        let colors = [edge, light, middle, middle, edge].map(color);
        let mut paint = Paint::default();
        paint.set_dither(true);
        let stops = [0.0, 0.2, 0.45, 0.55, 1.0];
        let gradient = skia_safe::gradient::Gradient::new(
            skia_safe::gradient::Colors::new(
                &colors,
                Some(stops.as_slice()),
                skia_safe::TileMode::Clamp,
                None,
            ),
            skia_safe::gradient::Interpolation::default(),
        );
        paint.set_shader(skia_safe::gradient::shaders::linear_gradient(
            (
                Point::new(rect.left, rect.top),
                Point::new(rect.left, rect.bottom),
            ),
            &gradient,
            None,
        ));
        canvas.draw_rect(rect, &paint);
    }
}

/// How good a meter's value is (HTML section 4.10.14).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MeterRank {
    Good,
    Fair,
    Poor,
}

/// The colours of a meter's edge and of the part without a value.
pub(super) fn meter_colors(doc: &Document, node: NodeId) -> (Color, Color) {
    if let Some(forced) = forced(doc) {
        return (forced.canvas_text_color(), forced.canvas_color());
    }
    if dark(doc, node) {
        (gray(133, 255), gray(DARK_FACE, 255))
    } else {
        (gray(203, 255), gray(239, 255))
    }
}

/// The colour of a native meter's value.
pub(super) fn meter_color(doc: &Document, node: NodeId, rank: MeterRank) -> Color {
    if let Some(forced) = forced(doc) {
        // `Highlight`, as opaque as the colour it takes the place of.
        return Color {
            a: 1.0,
            ..forced.highlight_color()
        };
    }
    if dark(doc, node) {
        return match rank {
            MeterRank::Good => Color::from_rgba8(116, 179, 116, 255),
            MeterRank::Fair => Color::from_rgba8(242, 200, 18, 255),
            MeterRank::Poor => Color::from_rgba8(233, 143, 109, 255),
        };
    }
    match rank {
        MeterRank::Good => Color::from_rgba8(16, 124, 16, 255),
        MeterRank::Fair => Color::from_rgba8(255, 185, 0, 255),
        MeterRank::Poor => Color::from_rgba8(216, 59, 1, 255),
    }
}

/// How far a meter's value is between its bounds, and how good it is, as HTML
/// section 4.10.14 bounds and compares its attributes.
pub(super) fn meter_value(doc: &Document, node: NodeId) -> (f32, MeterRank) {
    let number = |name: &str| {
        let value = doc.attribute(node, name)?.trim().parse::<f32>().ok()?;
        value.is_finite().then_some(value)
    };
    let min = number("min").unwrap_or(0.0);
    let max = number("max").unwrap_or(1.0).max(min);
    let bounded = |value: f32, low: f32| value.max(low).min(max);
    let value = bounded(number("value").unwrap_or(0.0), min);
    let low = number("low").map_or(min, |low| bounded(low, min));
    let high = number("high").map_or(max, |high| bounded(high, low));
    let optimum = number("optimum").map_or((min + max) / 2.0, |optimum| bounded(optimum, min));
    let rank = if optimum < low {
        if value <= low {
            MeterRank::Good
        } else if value <= high {
            MeterRank::Fair
        } else {
            MeterRank::Poor
        }
    } else if optimum > high {
        if value >= high {
            MeterRank::Good
        } else if value >= low {
            MeterRank::Fair
        } else {
            MeterRank::Poor
        }
    } else if (low..=high).contains(&value) {
        MeterRank::Good
    } else {
        MeterRank::Fair
    };
    let fraction = if max > min {
        (value - min) / (max - min)
    } else {
        0.0
    };
    (fraction, rank)
}

/// The moving bar of a progress element without a value: a fifth of the
/// track, with round ends, on whole pixels.
pub(super) fn moving_bar(doc: &Document, node: NodeId, track: Rect) -> Option<RRect> {
    let moving = control(doc, node)?.moving?;
    let width = track.width() / 5.0;
    let gone = div_dom::moving_bar_start(moving, track.width() - width);
    let start = if doc.node(node).style.direction == div_style::Direction::Rtl {
        track.right - gone - width
    } else {
        track.left + gone
    };
    let radius = track.height() / 2.0;
    let bar = Rect::from_xywh(start, track.top, width, track.height());
    Some(RRect::new_rect_xy(bar, radius, radius))
}

/// How far a progress bar is, or `None` without a `value` (HTML section
/// 4.10.13).
pub(super) fn progress_fraction(doc: &Document, node: NodeId) -> Option<f32> {
    let number = |name: &str| {
        let value = doc.attribute(node, name)?.trim().parse::<f32>().ok()?;
        value.is_finite().then_some(value)
    };
    let max = number("max").filter(|max| *max > 0.0).unwrap_or(1.0);
    doc.attribute(node, "value")?;
    Some((number("value").unwrap_or(0.0) / max).clamp(0.0, 1.0))
}
