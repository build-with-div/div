//! A transform makes its box a stacking context, which paints its positioned
//! descendants itself, inside the transform (CSS Transforms 1, section 2). The
//! boxes around it must not take them out: `css-break/transform-008-ref.html`.

// These tests read pixels with `skia_safe` directly.
div_paint::initialize_skia_at_load!();

use div_dom::{Document, ElementTag, NodeId};
use div_geometry::{Length, ViewportMetrics};
use div_paint::render_to_surface;
use div_style::{Color, ComputedStyleFields, Display, Overflow, Position, Transform2D};
use skia_safe::IPoint;

fn add(
    doc: &mut Document,
    parent: NodeId,
    width: f32,
    style: impl FnOnce(&mut ComputedStyleFields),
) -> NodeId {
    let node = doc.create_node(ElementTag::Div);
    doc.update_resolved_style(node, |computed| {
        computed.display = Display::Block;
        computed.width = Length::px(width);
        computed.height = Length::px(40.0);
        style(computed);
    });
    doc.append_child(parent, node);
    node
}

#[test]
fn a_transform_moves_the_positioned_boxes_inside_it() {
    let positioned = |style: &mut ComputedStyleFields| style.position = Position::Relative;
    let clipping = |style: &mut ComputedStyleFields| {
        style.overflow_x = Overflow::Hidden;
        style.overflow_y = Overflow::Hidden;
    };
    let around: [&dyn Fn(&mut ComputedStyleFields); 2] = [&positioned, &clipping];
    for (case, around) in around.into_iter().enumerate() {
        let mut doc = Document::new();
        let root = doc.root();
        doc.update_resolved_style(root, |style| {
            style.display = Display::Block;
            style.background_color = Color::WHITE;
        });
        let outer = add(&mut doc, root, 80.0, |style| around(style));
        let moved = add(&mut doc, outer, 40.0, |style| {
            style.transform = Transform2D {
                e: 40.0,
                ..Transform2D::IDENTITY
            };
            style.establishes_transform_containing_block = true;
        });
        add(&mut doc, moved, 40.0, |style| {
            style.position = Position::Absolute;
            style.background_color = Color::GREEN;
        });
        let viewport = ViewportMetrics::from_logical_size(80.0, 40.0, 1.0).unwrap();
        let mut surface = render_to_surface(&doc, viewport).expect("render");
        let image = surface.image_snapshot();
        let pixels = image.peek_pixels().expect("raster pixels");
        let color = |x: i32| {
            let color = pixels.get_color(IPoint::new(x, 20));
            Color::from_rgba8(color.r(), color.g(), color.b(), color.a())
        };
        assert_eq!(
            (color(20), color(60)),
            (Color::WHITE, Color::GREEN),
            "{case}"
        );
    }
}
