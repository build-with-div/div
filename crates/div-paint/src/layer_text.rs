//! Text is eligible for subpixel coverage only when the raster backing
//! already contains its background. The page has that backing by default.
//! Independent layers have to establish it again.

use crate::paint_record::{LcdTextLayerScope, PaintCanvas};
use div_dom::Document;
use div_geometry::{PhysicalOffset, PhysicalRect};
use div_layout::{Fragment, FragmentKind};
use div_style::{ComputedStyle, Overflow, Position, Visibility};
use skia_safe::canvas::SaveLayerFlags;

mod scrolling;

/// Snap the line in the layer's coordinate system before translating it.
/// With a half-row baseline, even a quarter-row upward translation changes
/// which row wins if both offsets are rounded together. The centered panel
/// captures at 1.25x exercise that case with an integer title baseline and
/// half-row baselines for both the description and the footer.
pub(crate) fn translated_origin(
    origin: (f32, f32),
    device: &skia_safe::Matrix,
    lcd: bool,
    edging: div_geometry::TextEdging,
) -> (f32, f32) {
    if !lcd
        && edging == div_geometry::TextEdging::SubpixelAntiAlias
        && device.is_translate()
        && device.translate_y().fract() != 0.0
    {
        (origin.0, (origin.1 + 0.5).floor())
    } else {
        origin
    }
}

pub(crate) fn blob(
    canvas: &dyn PaintCanvas,
    shape: &div_text::shaping::ShapeResult,
) -> Option<skia_safe::TextBlob> {
    let lcd = crate::paint_record::allows_lcd_masks(canvas.raw_tracking_target());
    shape.to_text_blob_on_layer(
        None,
        div_text::shaping::TextRasterPolicy::Skia,
        1.0,
        None,
        lcd,
    )
}

pub(crate) fn adjusted_font(
    canvas: &dyn PaintCanvas,
    font: &skia_safe::Font,
) -> Option<skia_safe::Font> {
    use skia_safe::font::Edging;
    if font.edging() != Edging::SubpixelAntiAlias
        || crate::paint_record::allows_lcd_masks(canvas.raw_tracking_target())
    {
        return None;
    }
    let mut grey = font.clone();
    grey.set_edging(Edging::AntiAlias);
    Some(grey)
}

pub(crate) fn backdrop_flags(canvas: &dyn PaintCanvas) -> SaveLayerFlags {
    if crate::paint_record::layer_uses_lcd_surface(canvas.raw_tracking_target()) {
        SaveLayerFlags::PRESERVE_LCD_TEXT
    } else {
        SaveLayerFlags::empty()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Layer {
    Shared,
    Opaque,
    Transparent,
    TransparentContents,
}

impl Layer {
    // Composite the decoration and contents once. A backdrop filter needs
    // access to the parent pixels and already opens its own group. Keep
    // the surface geometry for opaque descendants, without copying the
    // parent pixels. The run masks decide which text can use that geometry.
    pub(crate) fn begin_group(
        self,
        canvas: &dyn PaintCanvas,
        style: &ComputedStyle,
        fragment: &Fragment,
        suppress_transform: bool,
    ) -> bool {
        if self != Self::Transparent
            || !style.backdrop_filter.is_empty()
            || suppress_transform
            || crate::top_layer::shared_backdrop::includes(fragment)
            || !canvas.local_to_device_as_3x3().rect_stays_rect()
        {
            return false;
        }
        canvas.save_layer_owned(None, None, SaveLayerFlags::PRESERVE_LCD_TEXT);
        true
    }

    pub(crate) fn enter(
        self,
        canvas: &dyn PaintCanvas,
        fragment: &Fragment,
        doc: &Document,
    ) -> Option<LcdTextLayerScope> {
        match self {
            Self::Shared => None,
            Self::Transparent | Self::TransparentContents => Some(
                LcdTextLayerScope::without_lcd_text(canvas.raw_tracking_target()),
            ),
            Self::Opaque => {
                let target = canvas.raw_tracking_target();
                let contents = crate::painter::layer_lcd_text_contents(&fragment.children, doc);
                Some(LcdTextLayerScope::new(
                    target,
                    crate::paint_record::picture_allows_lcd(target),
                    contents.draws_text,
                    contents.has_save_layer,
                ))
            }
        }
    }
}

/// Scrollbar and text painting share the preference for LCD at low scales.
pub(crate) fn allow_transparent_scrolling(scale: f64) -> bool {
    scale >= 1.5
}

#[inline]
fn scrolls(fragment: &Fragment, style: &ComputedStyle) -> bool {
    let scrollable = |o| matches!(o, Overflow::Auto | Overflow::Scroll);
    if !scrollable(style.overflow_x) && !scrollable(style.overflow_y) {
        return false;
    }
    // The viewport's scrolling content already has the page backing.
    if fragment.viewport_scrollport.is_some() || fragment.kind == div_layout::FragmentKind::Viewport
    {
        return false;
    }
    fragment.scroll_area.is_some_and(|area| {
        let ((left, right), (top, bottom)) = area.limits();
        (scrollable(area.overflow_x) && left < right)
            || (scrollable(area.overflow_y) && top < bottom)
    })
}

#[inline]
fn positioned(fragment: &Fragment, style: &ComputedStyle, doc: &Document) -> bool {
    (style.position == Position::Fixed && fragment.ignores_root_scroll(doc))
        || (!doc.top_layer().is_empty() && doc.is_in_top_layer(fragment.node_id))
}

fn hinted(style: &ComputedStyle) -> bool {
    style
        .will_change
        .iter()
        .any(|name| matches!(name.as_str(), "opacity" | "filter" | "backdrop-filter"))
}

/// Both a separate box and a separate scroll backing stop the parent text scan.
#[inline]
pub(crate) fn independent(fragment: &Fragment, style: &ComputedStyle, doc: &Document) -> bool {
    independent_box(fragment, style, doc) || scrolling::layer(fragment, style, doc) != Layer::Shared
}

#[inline]
fn independent_box(fragment: &Fragment, style: &ComputedStyle, doc: &Document) -> bool {
    style.will_change_transform
        || style.active_transform_animation
        || style.active_opacity_animation
        || positioned(fragment, style, doc)
        || !style.backdrop_filter.is_empty()
        || (!style.will_change.is_empty() && hinted(style))
}

#[inline]
pub(crate) fn layer(fragment: &Fragment, style: &ComputedStyle, doc: &Document) -> Layer {
    if !fragment.owns_element_box() {
        return Layer::Shared;
    }
    if !independent_box(fragment, style, doc) {
        return scrolling::layer(fragment, style, doc);
    }
    // A moving backing can be resampled between device pixels. The fixed
    // backing in the captures retains its own raster coordinates throughout
    // the animation. An explicit transform hint requests a movable backing.
    if style.will_change_transform
        || (style.active_transform_animation && !positioned(fragment, style, doc))
    {
        return Layer::Transparent;
    }
    if covered(fragment, style, doc) {
        Layer::Opaque
    } else {
        Layer::Transparent
    }
}

// A repeated opaque gradient supplies the same backing as a colour.
fn opaque_background(fragment: &Fragment, style: &ComputedStyle) -> bool {
    use div_style::{BackgroundClip, BackgroundRepeat, CssImage};
    if fragment.skip_box_decoration || style.visibility != Visibility::Visible {
        return false;
    }
    if fragment
        .paint_background_color_override
        .unwrap_or(style.background_color)
        .is_opaque()
    {
        return true;
    }
    style.background_layers.iter().any(|layer| {
        if layer.clip != BackgroundClip::BorderBox
            || layer.repeat_x != BackgroundRepeat::Repeat
            || layer.repeat_y != BackgroundRepeat::Repeat
        {
            return false;
        }
        let stops = match &layer.image {
            CssImage::LinearGradient(g) => &g.stops,
            CssImage::RadialGradient(g) => &g.stops,
            CssImage::ConicGradient(g) => &g.stops,
            CssImage::Raster(_) => return false,
        };
        !stops.is_empty()
            && stops.iter().all(|stop| {
                crate::painter::gradient_stop_is_hint(stop.position)
                    || stop.color.resolve(&style.color).is_opaque()
            })
    })
}

fn contains(outer: PhysicalRect, inner: PhysicalRect) -> bool {
    outer.x() <= inner.x()
        && outer.y() <= inner.y()
        && outer.right() >= inner.right()
        && outer.bottom() >= inner.bottom()
}

// An empty wrapper can be much larger than the layer's painted contents.
// Only text still lacking a backing has to fit in an ancestor's fill.
// Coordinates are relative to the fragment, including anonymous line boxes.
fn uncovered_text(fragment: &Fragment, doc: &Document) -> PhysicalRect {
    if fragment.kind == FragmentKind::Text {
        return PhysicalRect::new(PhysicalOffset::zero(), fragment.size);
    }
    let mut needed = PhysicalRect::default();
    for child in &fragment.children {
        let mut bounds = if child.owns_element_box() {
            let style = &doc.node(child.node_id).style;
            if independent(child, style, doc) || style.opacity <= 0.0 {
                continue;
            }
            let text = if style.native_control_text {
                child.border_box_rect()
            } else {
                uncovered_text(child, doc)
            };
            if style.opacity >= 1.0
                && opaque_background(child, style)
                && !separates_background(child, style, doc)
                && !has_outset(style)
                && contains(child.border_box_rect(), text)
            {
                continue;
            }
            text
        } else {
            uncovered_text(child, doc)
        };
        bounds.offset += child.offset;
        needed = needed.unite(&bounds);
    }
    needed
}

fn separates_background(fragment: &Fragment, style: &ComputedStyle, doc: &Document) -> bool {
    style.has_filter()
        || style.has_mask()
        || (style.has_border_radius()
            && crate::painter::paint_rounded_overflow_clip_eligible(fragment, style, doc)
            // The native theme draws an opaque face under the label. Its
            // clip trims the contents without isolating the frame. A second
            // group rounds the antialiased corner pixels twice.
            && !crate::painter::uses_native_button_theme(fragment, doc))
}

fn covered(fragment: &Fragment, style: &ComputedStyle, doc: &Document) -> bool {
    if separates_background(fragment, style, doc) {
        return false;
    }
    let solid = opaque_background(fragment, style);
    if scrolls(fragment, style) {
        return solid;
    }
    if has_outset(style) {
        return false;
    }
    // A decoration that spans the backing also contributes its shadow.
    // A smaller decorated child still has the layer's own fill behind it.
    for child in &fragment.children {
        if !child.owns_element_box() {
            continue;
        }
        let inner = &doc.node(child.node_id).style;
        if inner.opacity > 0.0
            && has_outset(inner)
            && !independent(child, inner, doc)
            && contains(
                PhysicalRect::new(child.offset, child.size),
                fragment.border_box_rect(),
            )
        {
            return false;
        }
    }
    let text = uncovered_text(fragment, doc);
    if solid {
        text.is_empty() || contains(fragment.border_box_rect(), text)
    } else {
        !style.native_control_text && text.is_empty()
    }
}

// The capture distinguishes an empty shadow from an outset decoration,
// including transparent colours and blurs with negative spread.
pub(crate) fn has_outset(style: &ComputedStyle) -> bool {
    style.box_shadow.iter().any(|shadow| {
        !shadow.inset
            && (shadow.offset_x != 0.0
                || shadow.offset_y != 0.0
                || shadow.spread_radius != 0.0
                || shadow.blur_radius != 0.0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{rasterize_picture, record_document, record_fragment_with_program, RetainedRaster};
    use div_dom::{ElementTag, NodeId};
    use div_geometry::{Length, RasterConfiguration, ViewportMetrics};
    use div_style::{BoxShadow, Color, Display};
    use skia_safe::{RoundOut, Surface};

    #[test]
    fn center_translation_follows_layer_baseline_rounding() {
        use div_geometry::TextEdging::SubpixelAntiAlias as Lcd;
        let device = skia_safe::Matrix::translate((-320., -92.25));
        assert_eq!(
            translated_origin((831., 500.), &device, false, Lcd),
            (831., 500.)
        );
        let origin = (831.25, 532.5);
        assert_eq!(
            translated_origin(origin, &device, false, Lcd),
            (831.25, 533.)
        );
        assert_eq!(translated_origin(origin, &device, true, Lcd), origin);
        let scale = skia_safe::Matrix::scale((1.5, 1.5));
        assert_eq!(translated_origin(origin, &scale, false, Lcd), origin);
    }

    fn shadow() -> BoxShadow {
        BoxShadow {
            inset: false,
            offset_x: 0.0,
            offset_y: 4.0,
            blur_radius: 8.0,
            spread_radius: -2.0,
            color: Color::from_rgba8(0, 0, 0, 51),
        }
    }

    fn append(doc: &mut Document, parent: NodeId, tag: ElementTag) -> NodeId {
        let node = doc.create_node(tag);
        doc.append_child(parent, node);
        node
    }

    fn page(position: Position, wrapped: bool, scale: f64) -> (Document, NodeId) {
        let mut doc = Document::new_with_raster_configuration(
            div_text::FontCollection::system(),
            RasterConfiguration::chromium_linux_lcd(),
            scale,
        );
        let root = doc.root();
        doc.update_resolved_style(root, |s| s.display = Display::Block);
        let control = append(&mut doc, root, ElementTag::Text);
        doc.node_mut(control).text = Some("Hamburg 0123".into());
        let outer = append(&mut doc, root, ElementTag::Div);
        doc.update_resolved_style(outer, |s| {
            s.position = position;
            s.display = Display::Block;
            s.left = Length::px(40.0);
            s.top = Length::px(72.0);
            s.width = Length::px(240.0);
        });
        let panel = if wrapped {
            append(&mut doc, outer, ElementTag::Div)
        } else {
            outer
        };
        doc.update_resolved_style(panel, |s| {
            s.display = Display::Block;
            s.background_color = Color::WHITE;
            s.height = Length::px(72.0);
            s.padding_top = Length::px(16.0);
            s.padding_left = Length::px(16.0);
        });
        let line = append(&mut doc, panel, ElementTag::Text);
        doc.node_mut(line).text = Some("Hamburg 0123".into());
        (doc, panel)
    }

    fn pixels(surface: &mut Surface) -> Vec<u8> {
        let image = surface.image_snapshot();
        let info = image.image_info();
        let mut pixels = vec![0; info.compute_min_byte_size()];
        assert!(image.read_pixels(
            info,
            &mut pixels,
            info.min_row_bytes(),
            (0, 0),
            skia_safe::image::CachingHint::Allow
        ));
        pixels
    }

    fn lcd(pixels: &[u8]) -> bool {
        assert!(pixels.chunks_exact(4).any(|p| p[1] < 128), "missing text");
        pixels.chunks_exact(4).any(|p| p[0] != p[1] || p[1] != p[2])
    }

    #[test]
    fn a_fixed_native_frame_supplies_its_own_backing() {
        use div_geometry::{LayoutUnit, PhysicalSize};
        use div_style::{BorderStyle, StyleColor};
        // The fixed button in position-sticky-fixed-ancestor-iframe-child.
        for (zoom, expected) in [(1.25, 162), (1.5, 221)] {
            let mut doc = Document::new();
            doc.update_resolved_style(doc.root(), |s| s.display = Display::Block);
            let button = doc.create_node(ElementTag::Button);
            doc.append_child(doc.root(), button);
            doc.node_mut(button).form_control = Some(div_dom::FormControlRole::Button);
            doc.update_resolved_style(button, |s| {
                s.position = Position::Fixed;
                s.left = Length::px(20.);
                s.top = Length::px(20.);
                s.width = Length::px(160.);
                s.height = Length::px(24.);
                s.display = Display::InlineBlock;
                s.overflow_x = Overflow::Clip;
                s.overflow_y = Overflow::Clip;
                s.background_color = Color::from_rgba8(239, 239, 239, 255);
                s.border_top_width = 2;
                s.border_right_width = 2;
                s.border_bottom_width = 2;
                s.border_left_width = 2;
                s.border_top_style = BorderStyle::Solid;
                s.border_right_style = BorderStyle::Solid;
                s.border_bottom_style = BorderStyle::Solid;
                s.border_left_style = BorderStyle::Solid;
                let edge = StyleColor::Resolved(Color::from_rgba8(118, 118, 118, 255));
                s.border_top_color = edge;
                s.border_right_color = edge;
                s.border_bottom_color = edge;
                s.border_left_color = edge;
                s.border_top_left_radius = (2., 2.);
                s.border_bottom_left_radius = (2., 2.);
                s.border_top_right_radius = (2., 2.);
                s.border_bottom_right_radius = (2., 2.);
            });
            doc.set_zoom(RasterConfiguration::chromium_linux_lcd(), zoom);
            let mut frame = Fragment::new_box(
                button,
                PhysicalSize::new(LayoutUnit::from_i32(160), LayoutUnit::from_i32(24)),
            );
            frame.has_overflow_clip = true;
            let style = &doc.node(button).style;
            assert!(crate::painter::paint_rounded_overflow_clip_eligible(
                &frame, style, &doc
            ));
            assert!(covered(&frame, style, &doc));
            let viewport = ViewportMetrics::from_logical_size(320., 120., 1.).unwrap();
            let (_, picture) = record_document(&doc, viewport).unwrap();
            let image = pixels(&mut rasterize_picture(&picture).unwrap());
            let edge = (20. * zoom) as usize;
            assert_eq!(image[4 * (edge * 320 + edge + 1)], expected, "{zoom}x");
            doc.node_mut(button).form_control_native_appearance = false;
            assert!(!covered(&frame, &doc.node(button).style, &doc));
        }
    }

    #[test]
    fn outer_shadow_bounds_depend_on_geometry_even_if_the_color_is_transparent() {
        let mut style = ComputedStyle::initial();
        let mut decoration = shadow();
        decoration.color = Color::TRANSPARENT;
        style.update_derived(|s| s.box_shadow.push(decoration));
        assert!(has_outset(&style));
        style.update_derived(|s| s.box_shadow[0].inset = true);
        assert!(!has_outset(&style));
        style.update_derived(|s| {
            let shadow = &mut s.box_shadow[0];
            shadow.inset = false;
            shadow.blur_radius = 0.0;
            shadow.spread_radius = 0.0;
        });
        assert!(has_outset(&style));
        style.update_derived(|s| s.box_shadow[0].offset_y = 0.0);
        assert!(!has_outset(&style));
        style.update_derived(|s| s.box_shadow[0].spread_radius = 4.0);
        assert!(has_outset(&style));
    }

    #[test]
    fn fixed_shadow_changes_only_its_own_text_and_survives_replay() {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            check_recordings(scale);
        }
    }

    #[test]
    fn reusing_unchanged_descendants_keeps_the_current_layer_mask() {
        use crate::{
            record_fragment_with_reuse, RecordingChanges, RecordingReuse, RecordingReuseMode,
        };
        let viewport = ViewportMetrics::from_logical_size(640.0, 176.0, 1.25).unwrap();
        let (mut doc, panel) = page(Position::Fixed, true, 1.25);
        let (fragment, _) = record_document(&doc, viewport).unwrap();
        let mut reuse = RecordingReuse::new(RecordingReuseMode::On);
        for transparent in [false, true, false] {
            doc.update_resolved_style(panel, |style| {
                style.background_color = if transparent {
                    Color::TRANSPARENT
                } else {
                    Color::WHITE
                };
            });
            let picture = record_fragment_with_reuse(
                &doc,
                &fragment,
                viewport,
                &mut reuse,
                1,
                RecordingChanges::Nodes(vec![panel]),
            )
            .unwrap();
            let frame = pixels(&mut rasterize_picture(&picture).unwrap());
            let split = viewport.physical_width() as usize * 75 * 4;
            assert_eq!(
                lcd(&frame[split..]),
                !transparent && !cfg!(target_os = "macos")
            );
            let fresh = crate::record_fragment(&doc, &fragment, viewport).unwrap();
            assert!(frame == pixels(&mut rasterize_picture(&fresh).unwrap()));
        }
    }

    fn check_recordings(scale: f64) {
        let viewport = ViewportMetrics::from_logical_size(640.0, 176.0, scale).unwrap();
        for (position, wrapped) in [
            (Position::Absolute, true),
            (Position::Fixed, false),
            (Position::Fixed, true),
        ] {
            let (mut doc, panel) = page(position, wrapped, scale);
            let (_, mut previous) = record_document(&doc, viewport).unwrap();
            let mut retained = RetainedRaster::new(&previous).unwrap();
            let split = viewport.physical_width() as usize * (60.0 * scale) as usize * 4;
            assert_eq!(
                lcd(&pixels(retained.surface())[split..]),
                !cfg!(target_os = "macos")
            );
            // Switching a transparent shadow on and off leaves only the
            // glyphs to invalidate. The visible shadow also changes the ink.
            let mut invisible = shadow();
            invisible.color = Color::TRANSPARENT;
            for decoration in [Some(invisible), None, Some(shadow()), None] {
                let shown = decoration.is_some();
                doc.update_resolved_style(panel, |s| {
                    s.box_shadow = decoration.into_iter().collect();
                });
                let (fragment, current) = record_document(&doc, viewport).unwrap();
                assert!(current.uses_lcd_surface());
                let fresh = pixels(&mut rasterize_picture(&current).unwrap());
                assert_eq!(lcd(&fresh[..split]), !cfg!(target_os = "macos"));
                assert_eq!(
                    lcd(&fresh[split..]),
                    (!shown || position != Position::Fixed) && !cfg!(target_os = "macos"),
                    "{position:?}, wrapped {wrapped}, shadow {shown} at {scale}x"
                );
                let capture = record_fragment_with_program(&doc, &fragment, viewport).unwrap();
                let replay = capture.recording_from_program().unwrap();
                assert!(pixels(&mut rasterize_picture(&replay).unwrap()) == fresh);
                let damage = current.damage_since(&previous).unwrap();
                let rects: Vec<_> = damage
                    .into_iter()
                    .map(|rect| {
                        let [x, y, w, h] = rect.map(|value| value * scale as f32);
                        skia_safe::Rect::from_xywh(x, y, w, h).round_out()
                    })
                    .collect();
                let update = retained.update(&current, &rects, None).unwrap();
                assert!(update.tiles.is_some());
                assert!(pixels(retained.surface()) == fresh);
                previous = current;
            }
        }
    }
}
