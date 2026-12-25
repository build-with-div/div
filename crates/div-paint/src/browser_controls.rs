//! Painting of the form controls the browser draws (`div_dom::BrowserControl`,
//! `StylePreset::BROWSER`): frames, labels, and the colours of each state.
//!
//! CSS leaves a control's look to the browser. The colours and shapes here are
//! fitted to pinned Chromium 147: the cases `look-*` of
//! `tests/fidelity/fixtures/ua-defaults-v1` compare every pixel.

use div_dom::BrowserControl;
use div_layout::browser_control::{is_list_box, label_line, label_top, DROP_DOWN_SPACE};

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
        Some(control) if control.hovered => State::Hovered,
        Some(_) => State::Rest,
    }
}

fn gray(level: u8, alpha: u8) -> Color {
    Color::from_rgba8(level, level, level, alpha)
}

/// The colour of a control's one-pixel edge.
pub(super) fn edge_color(doc: &Document, node: NodeId) -> Color {
    match state(doc, node) {
        State::Rest => gray(118, 255),
        State::Hovered => gray(79, 255),
        State::Pressed => gray(141, 255),
        State::Disabled => gray(118, DISABLED_ALPHA),
    }
}

/// The colour of the edge of a slider's or progress bar's track.
pub(super) fn track_edge_color(doc: &Document, node: NodeId) -> Color {
    match state(doc, node) {
        State::Rest => gray(117, 128),
        State::Disabled => gray(118, DISABLED_ALPHA),
        _ => Color {
            a: 128.0 / 255.0,
            ..edge_color(doc, node)
        },
    }
}

/// The colour of a button's face and of a track.
pub(super) fn face_color(doc: &Document, node: NodeId) -> Color {
    match state(doc, node) {
        State::Rest => gray(239, 255),
        State::Hovered => gray(229, 255),
        State::Pressed => gray(245, 255),
        State::Disabled => gray(239, DISABLED_ALPHA),
    }
}

/// The accent of a control in its state.
pub(super) fn accent_color(doc: &Document, node: NodeId) -> Color {
    let style = &doc.node(node).style;
    let own = style.accent_color.as_ref().map(|color| match color {
        div_style::StyleColor::Resolved(color) => *color,
        div_style::StyleColor::CurrentColor => style.color,
    });
    let accent = own.unwrap_or_else(|| doc.form_control_accent());
    let lighter = match state(doc, node) {
        State::Disabled if doc.node(node).form_control == Some(FormControlRole::Range) => {
            return gray(203, 255);
        }
        State::Rest | State::Disabled => return accent,
        State::Hovered => -0.11,
        State::Pressed => 0.11,
    };
    if own.is_none() && doc.platform_accent_color().is_none() {
        // The default accent has its own two shades.
        return if lighter < 0.0 {
            Color::from_rgba8(0, 92, 200, 255)
        } else {
            Color::from_rgba8(55, 147, 255, 255)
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
}

impl Frame {
    fn draw(&self, canvas: &Canvas, doc: &Document, bounds: Rect, opacity: f32) {
        let line = line_width(doc);
        let radius = doc.zoomed(2.0);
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
    Frame {
        face: face_color(doc, node),
        edge: edge_color(doc, node),
        smooth: true,
        disabled: state(doc, node) == State::Disabled,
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
pub(super) fn snapped_origin(doc: &Document, node: NodeId, offset: PhysicalOffset) -> PhysicalOffset {
    if draws(doc, node) {
        PhysicalOffset::new(offset.left.round(), offset.top.round())
    } else {
        offset
    }
}

/// The grip of a resizable text area, two diagonal lines each with a light
/// line below, in the corner its border leaves.
pub(super) fn paint_grip(canvas: &Canvas, (right, bottom): (f32, f32), opacity: f32) {
    for (level, first, length) in [(0, 8, 7), (255, 7, 6), (0, 4, 3), (255, 3, 2)] {
        let paint = fill_paint(&gray(level, 153), opacity, false);
        for step in 0..length {
            let step = step as f32;
            let at = (right - 2.0 - step, bottom - first as f32 + step);
            canvas.draw_rect(Rect::from_xywh(at.0, at.1, 1.0, 1.0), &paint);
        }
    }
}

/// Whether the browser draws this control, so that the painting for controls
/// styled to look native stays out.
pub(super) fn draws(doc: &Document, node: NodeId) -> bool {
    !node.is_none() && control(doc, node).is_some()
}

/// Whether `paint_frame` replaces the control's CSS background and border.
pub(super) fn replaces_decoration(doc: &Document, fragment: &Fragment) -> bool {
    let node = doc.node(fragment.node_id);
    if !draws(doc, fragment.node_id) || !fragment.owns_element_box() || !node.form_control_native_appearance {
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
            let disabled = state(doc, node) == State::Disabled;
            let edge = match state(doc, node) {
                // A pressed field shows its focus ring, not another edge.
                State::Pressed => gray(118, 255),
                _ => edge_color(doc, node),
            };
            Frame {
                face: gray(255, if disabled { 153 } else { 255 }),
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
        _ => false,
    }
}

/// The content box of a control.
fn content_box(fragment: &Fragment, offset: PhysicalOffset) -> Rect {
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
fn label_style(style: &ComputedStyle, opacity: f32) -> ComputedStyle {
    style.derive(|style| {
        style.color.a *= opacity;
        if let div_style::StyleColor::Resolved(color) = &mut style.text_fill_color {
            color.a *= opacity;
        }
    })
}

fn shaped(doc: &Document, style: &ComputedStyle, text: &str) -> ShapeResult {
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
    let (left, right) = if rtl { (after, before) } else { (before, after) };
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
    canvas.draw_rect(swatch, &fill_paint(&gray(119, 255), opacity, false));
    canvas.draw_rect(inside, &fill_paint(&color, opacity, false));
}

/// HTML's "simple colour": `#` and six hexadecimal digits.
fn simple_color(value: &str) -> Option<Color> {
    let digits = value.strip_prefix('#').filter(|digits| digits.len() == 6)?;
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
    Some(Color::from_rgba8(channel(0)?, channel(2)?, channel(4)?, 255))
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
    let button = shaped(doc, &style, "Choose File");
    let (ascent, line) = label_line(doc, &style);
    let content = content_box(fragment, offset);
    let (across, down) = (doc.zoomed(8.0), doc.zoomed(3.0));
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
    let button_style = if doc.effective_form_control_disabled(id) {
        style.derive(|style| style.color = Color::from_rgba8(16, 16, 16, DISABLED_ALPHA))
    } else {
        style.clone()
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
    let track = content_box(fragment, offset);
    let track = Rect::from_ltrb(
        track.left.round(),
        track.top.round(),
        track.right.round(),
        track.bottom.round(),
    );
    canvas.draw_rect(track, &fill_paint(&gray(128, 255), opacity, false));
    if let Some(fraction) = progress_fraction(doc, fragment.node_id) {
        let right = (track.left + track.width() * fraction).round();
        canvas.draw_rect(
            Rect::from_ltrb(track.left, track.top, right, track.bottom),
            &fill_paint(&Color::from_rgba8(0, 128, 0, 255), opacity, false),
        );
    }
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
