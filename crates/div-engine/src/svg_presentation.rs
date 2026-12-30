//! SVG attributes that act on style and layout: presentation attributes
//! (SVG 2, section 6.6) and the outer `svg`'s natural size (section 8.12).
//!
//! A presentation attribute is a declaration in the author origin below every
//! author rule. The attributes a shape's geometry needs, such as `d` and
//! `points`, are not style; paint reads them.

use div_dom::{Namespace, NodeId, ReplacedContent, ReplacedResourceKind};
use div_paint::svg_presentation_declarations as presentation_declarations;
use div_style::{Display, Length, Overflow, OverflowClipBox};
use div_svg::length::{Axis, Length as SvgLength, LengthContext, Unit};
use div_svg::viewport::parse_view_box;

use crate::hit_geometry::WorldTransform;
use crate::{Engine, EngineError, InvalidationClass, NodeHandle, SceneRect};

/// The natural size an outer `svg` takes from its attributes: `width` and
/// `height` unless they are missing or percentages, and the ratio of the
/// two, or of `viewBox` when one of them is missing or zero
/// (`inline-svg-sizes-v1`, `zero-height`).
fn natural_size(
    width: Option<&str>,
    height: Option<&str>,
    view_box: Option<&str>,
    font_size: f32,
    root_font_size: f32,
) -> ReplacedContent {
    let context = LengthContext {
        viewport_width: 0.0,
        viewport_height: 0.0,
        font_size,
        root_font_size,
        x_height: font_size * 0.5,
    };
    let size = |text: Option<&str>, axis| {
        text.and_then(SvgLength::parse)
            .filter(|length| length.unit != Unit::Percent)
            .map(|length| length.resolve(axis, &context).max(0.0))
    };
    let intrinsic_width = size(width, Axis::Horizontal);
    let intrinsic_height = size(height, Axis::Vertical);
    let intrinsic_ratio = match (intrinsic_width, intrinsic_height) {
        (Some(width), Some(height)) if width > 0.0 && height > 0.0 => Some((width, height)),
        _ => view_box
            .and_then(parse_view_box)
            .map(|view_box| (view_box.width, view_box.height)),
    }
    .filter(|(width, height)| *width > 0.0 && *height > 0.0);
    ReplacedContent {
        resource: ReplacedResourceKind::InlineSvg,
        intrinsic_width,
        intrinsic_height,
        intrinsic_ratio,
    }
}

impl Engine {
    /// The SVG element a pointer hits inside the outer `svg` `node`, at a
    /// point in the box's own coordinates.
    pub(crate) fn svg_descendant_at(&self, node: NodeId, x: f32, y: f32) -> Option<NodeHandle> {
        let content = self.document.node(node).replaced.as_ref()?;
        if content.resource != ReplacedResourceKind::InlineSvg {
            return None;
        }
        let hit = div_paint::svg_element_at(
            &self.document,
            self.laid_out_box(node)?,
            div_geometry::PhysicalOffset::zero(),
            x,
            y,
        )?;
        let index = self.node_slots.get(&hit)?;
        Some(self.handle_for_slot(*index))
    }

    /// Whether SVG content above the `foreignObject` `html`, or a clip around
    /// it, keeps a point of the page, in layout pixels, from its content.
    pub(crate) fn svg_covers_html(&self, svg: NodeId, html: NodeId, x: f32, y: f32) -> bool {
        let world = self.hit_map().worlds.get(&svg).copied();
        let Some(inverse) = world.and_then(WorldTransform::inverse) else {
            return false;
        };
        let (x, y) = inverse.project_point(x, y);
        self.laid_out_box(svg)
            .is_some_and(|svg| !div_paint::svg_html_is_open_at(&self.document, svg, html, x, y))
    }

    /// Give an SVG element just created the user-agent style of its kind:
    /// SVG 2's style sheet hides the overflow of every element that
    /// establishes a viewport.
    pub(crate) fn initialize_svg_element(
        &mut self,
        handle: NodeHandle,
        local_name: &str,
        display: Display,
    ) -> Result<(), EngineError> {
        if matches!(
            local_name,
            "svg" | "symbol" | "image" | "marker" | "pattern" | "foreignObject"
        ) {
            self.set_native_defaults(handle, |style| {
                style.display = display;
                style.overflow_x = Overflow::Hidden;
                style.overflow_y = Overflow::Hidden;
            })?;
        }
        // SVG 2's style sheet: a transform has its origin at the user space's.
        // The outer `svg` keeps the origin of a CSS box.
        if local_name != "svg" {
            self.set_native_defaults(handle, |style| {
                style.transform_origin = (Length::px(0.0), Length::px(0.0));
            })?;
        } else {
            // HTML's user-agent style sheet clips an `svg` at its content box
            // (HTML Standard, section 15.4.1, "Embedded content").
            self.set_native_defaults(handle, |style| {
                style.overflow_clip_box = OverflowClipBox::ContentBox;
            })?;
            let node = self.resolve(handle)?;
            self.sync_svg_natural_size(node);
        }
        Ok(())
    }

    /// What follows from a change of an SVG element's attribute that has no
    /// namespace. `value` is `None` when it was removed.
    pub(crate) fn svg_attribute_changed(
        &mut self,
        handle: NodeHandle,
        name: &str,
        value: Option<&str>,
    ) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        let data = self.document.node(node);
        if data.namespace != Namespace::Svg {
            return Ok(());
        }
        let Some(element) = data.local_name().map(str::to_owned) else {
            return Ok(());
        };
        for (property, value) in presentation_declarations(&element, name, value) {
            match value {
                Some(value) => {
                    self.set_attribute_hint(handle, property, value)?;
                }
                None => {
                    self.remove_presentational_hint(handle, property)?;
                }
            }
        }
        if element == "svg" && matches!(name, "width" | "height" | "viewBox") {
            self.sync_svg_natural_size(node);
            self.mark_dirty(InvalidationClass::Intrinsic);
        }
        // Anything else an SVG element reads from its attributes is read by
        // paint. Another element may refer to this one, so the change is not
        // attributed to it alone.
        self.mark_dirty(InvalidationClass::Paint);
        Ok(())
    }

    fn sync_svg_natural_size(&mut self, node: NodeId) {
        let content = {
            let data = self.document.node(node);
            let attribute = |name| data.plain_attribute(name);
            natural_size(
                attribute("width"),
                attribute("height"),
                attribute("viewBox"),
                self.css_px(f64::from(data.style.font_size)) as f32,
                16.0,
            )
        };
        self.document.set_replaced_content(node, Some(content));
    }
}

impl Engine {
    /// The box of an SVG element inside an outer `svg`, in layout pixels of
    /// the viewport: its fill box, without strokes and markers.
    pub(crate) fn svg_descendant_rect(&self, node: NodeId) -> Option<SceneRect> {
        let is_svg = |node: NodeId| self.document.node(node).namespace == Namespace::Svg;
        if !is_svg(node) {
            return None;
        }
        let mut outer = self.document.node(node).parent;
        while !outer.is_none() && !self.hit_map().worlds.contains_key(&outer) {
            outer = self.document.node(outer).parent;
        }
        let world = self
            .hit_map()
            .worlds
            .get(&outer)
            .filter(|_| is_svg(outer))?;
        let fragment = self.laid_out_box(outer)?;
        let rect = div_paint::svg_element_rect(&self.document, fragment, node)?;
        Some(
            world
                .then(WorldTransform::translate(
                    f64::from(rect.x),
                    f64::from(rect.y),
                ))
                .map_rect(rect.width, rect.height),
        )
    }
}
