//! Background and mask layers that do more than cover the ones below:
//! `background-blend-mode` (Compositing 1, section 5.3) and
//! `mask-composite` (CSS Masking 1, section 7.8).

use div_dom::Document;
use div_layout::Fragment;
use div_style::{BackgroundLayer, ComputedStyle, MaskComposite};
use skia_safe::{canvas::SaveLayerFlags, BlendMode, ClipOp, Paint, RRect, Rect};

use crate::paint_record::PaintCanvas;
use crate::painter::{
    background_box_rect, background_clip_radii, paint_background_layers,
    set_paint_css_color_with_alpha,
};

type Canvas = dyn PaintCanvas;

/// `style` with `layer` as its only background layer.
fn with_layer(style: &ComputedStyle, layer: &BackgroundLayer) -> ComputedStyle {
    style.derive(|fields| {
        fields.background_layers = vec![layer.clone()];
        fields.background_blend_modes.clear();
    })
}

/// Paint the colour and the layers of a background whose layers blend: with
/// each other and the colour, and with nothing behind the element. The
/// corners are cut from the result.
pub(crate) fn paint_background(
    canvas: &Canvas,
    doc: &Document,
    fragment: &Fragment,
    style: &ComputedStyle,
    border_box: Rect,
    opacity: f32,
) {
    let colored = background_box_rect(style.background_clip, border_box, Some(fragment));
    canvas.save();
    if style.has_border_radius() {
        let area = match style
            .background_layers
            .iter()
            .any(|layer| layer.clip != style.background_clip)
        {
            true => border_box,
            false => colored,
        };
        let radii = background_clip_radii(style, Some(fragment), border_box, area);
        canvas.clip_rrect(RRect::new_rect_radii(area, &radii), ClipOp::Intersect, true);
    }
    canvas.save_layer_owned(None, None, SaveLayerFlags::empty());
    let mut fill = Paint::default();
    set_paint_css_color_with_alpha(&mut fill, &style.background_color, opacity);
    canvas.draw_rect(colored, &fill);
    let square = style.derive(|fields| {
        fields.border_top_left_radius = Default::default();
        fields.border_top_right_radius = Default::default();
        fields.border_bottom_right_radius = Default::default();
        fields.border_bottom_left_radius = Default::default();
        fields.border_radius_percent = Default::default();
        fields.border_radius_lengths = Default::default();
    });
    paint_blended(
        canvas,
        doc,
        Some(fragment),
        &square,
        border_box,
        opacity,
        None,
        false,
    );
    canvas.restore();
    canvas.restore();
}

/// Paint each layer through its blend mode, the last one first. The caller
/// has a group open, with the background's colour in it. `false` when no
/// layer blends.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_blended(
    canvas: &Canvas,
    doc: &Document,
    fragment: Option<&Fragment>,
    style: &ComputedStyle,
    border_box: Rect,
    opacity: f32,
    clip: Option<Rect>,
    canvas_background: bool,
) -> bool {
    let modes = style.background_layer_blends();
    if modes.is_empty() {
        return false;
    }
    for (layer, mode) in style.background_layers.iter().zip(modes).rev() {
        let mut blend = Paint::default();
        blend.set_blend_mode(crate::effects::blend_mode(mode));
        canvas.save_layer_owned(None, Some(&blend), SaveLayerFlags::empty());
        paint_background_layers(
            canvas,
            doc,
            fragment,
            &with_layer(style, layer),
            border_box,
            opacity,
            clip,
            canvas_background,
        );
        canvas.restore();
    }
    true
}

/// Paint the layers of a mask, which `style` has as its background layers.
/// `operators` is empty when all of them add up.
pub(crate) fn paint_mask(
    canvas: &Canvas,
    doc: &Document,
    fragment: &Fragment,
    style: &ComputedStyle,
    border_box: Rect,
    operators: &[MaskComposite],
) {
    let paint = |style: &ComputedStyle| {
        paint_background_layers(
            canvas,
            doc,
            Some(fragment),
            style,
            border_box,
            1.0,
            None,
            false,
        );
    };
    if operators.is_empty() {
        return paint(style);
    }
    crate::damage::samples::mask(canvas, style, fragment, border_box, operators);
    let last = operators.len() - 1;
    for (index, (layer, operator)) in style
        .background_layers
        .iter()
        .zip(operators)
        .enumerate()
        .rev()
    {
        // The last layer has none below it to join.
        let mut blend = Paint::default();
        blend.set_blend_mode(match operator {
            _ if index == last => BlendMode::SrcOver,
            MaskComposite::Add => BlendMode::SrcOver,
            MaskComposite::Subtract => BlendMode::SrcOut,
            MaskComposite::Intersect => BlendMode::SrcIn,
            MaskComposite::Exclude => BlendMode::Xor,
        });
        canvas.save_layer_owned(None, Some(&blend), SaveLayerFlags::empty());
        paint(&with_layer(style, layer));
        canvas.restore();
    }
}
