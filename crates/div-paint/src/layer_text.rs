//! A transparent layer has no page pixels to blend subpixel glyph masks
//! against. Record the group around the entire box, including its shadow,
//! so the shadow and the text both blend against the same backing.

use div_dom::Document;
use div_layout::Fragment;
use div_style::{ComputedStyle, Position, Visibility};

/// Use the same boundary when scanning the page's opacity groups and
/// recording the box. Only viewport-fixed boxes need a shadow check.
#[inline]
pub(crate) fn transparent_layer(
    fragment: &Fragment,
    style: &ComputedStyle,
    doc: &Document,
) -> bool {
    fragment.owns_element_box()
        && (style.will_change_transform
            || (style.position == Position::Fixed
                && fragment.ignores_root_scroll(doc)
                && exposed_shadow(fragment, style, doc)))
}

// A fixed positioning wrapper can leave its entire decoration to a child.
// Follow transparent wrappers, stopping at a background, a clip or another
// independent layer. An inset shadow stays inside the painted box.
fn exposed_shadow(fragment: &Fragment, style: &ComputedStyle, doc: &Document) -> bool {
    if style.opacity <= 0.0 {
        return false;
    }
    if style.visibility == Visibility::Visible
        && style.box_shadow.iter().any(|shadow| {
            !shadow.inset && shadow.blur_radius > 0.0 && !shadow.color.is_transparent()
        })
    {
        return true;
    }
    if !style.background_color.is_transparent() || crate::clips_overflow(fragment, style, doc) {
        return false;
    }
    fragment.children.iter().any(|child| {
        if !child.owns_element_box() {
            return false;
        }
        let inner = &doc.node(child.node_id).style;
        !inner.will_change_transform
            && inner.position != Position::Fixed
            && exposed_shadow(child, inner, doc)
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
    fn fixed_shadow_changes_only_its_own_text_and_survives_replay() {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            check_recordings(scale);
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
            assert!(lcd(&pixels(retained.surface())[split..]));
            for shown in [true, false] {
                doc.update_resolved_style(panel, |s| {
                    s.box_shadow = if shown { vec![shadow()] } else { vec![] };
                });
                let (fragment, current) = record_document(&doc, viewport).unwrap();
                assert!(current.uses_lcd_surface());
                let fresh = pixels(&mut rasterize_picture(&current).unwrap());
                assert!(lcd(&fresh[..split]));
                assert_eq!(
                    lcd(&fresh[split..]),
                    !shown || position != Position::Fixed,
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
