//! CSS pixels at the engine's boundary (RFC 0011).
//!
//! The document is laid out, hit tested and painted in the device pixels of
//! its viewport. Every public size, position and offset is in CSS pixels, so
//! the engine's public functions divide what they return by the root zoom and
//! multiply what they are given. At a device scale of 1 both are the identity.

use div_compositor::SceneRect;
use div_dom::NodeId;
use div_geometry::{LayoutUnit, ViewportMetrics};

use crate::Engine;

impl Engine {
    /// The viewport of the layout and the recording: the surface's device
    /// pixels at scale 1.
    pub(crate) fn device_viewport(&self) -> ViewportMetrics {
        if self.document.zoom() == 1.0 {
            return self.viewport;
        }
        ViewportMetrics::from_physical_size(
            self.viewport.physical_width(),
            self.viewport.physical_height(),
            1.0,
        )
        .expect("a valid viewport has a valid surface")
    }

    /// The size media queries and viewport units use, in CSS pixels.
    pub(crate) fn css_viewport(&self) -> (f32, f32) {
        (
            self.viewport.logical_width() as f32,
            self.viewport.logical_height() as f32,
        )
    }

    /// Follow a new device scale: used styles and natural sizes are derived
    /// again, and scroll offsets keep their CSS position on whole device
    /// pixels. The next layout clamps them to their new range.
    pub(crate) fn set_document_zoom(&mut self, zoom: f64) {
        let ratio = zoom / self.document.zoom();
        self.document.set_zoom(self.raster_configuration, zoom);
        let nodes: Vec<_> = self.slots.iter().filter_map(|slot| slot.node).collect();
        for node in nodes {
            let data = self.document.node_mut(node);
            data.scroll_left = (f64::from(data.scroll_left) * ratio).round() as f32;
            data.scroll_top = (f64::from(data.scroll_top) * ratio).round() as f32;
        }
        for animation in self.scroll_animations.values_mut() {
            for offset in [&mut animation.from, &mut animation.to] {
                *offset = ((offset.0 * ratio).round(), (offset.1 * ratio).round());
            }
        }
    }

    pub(crate) fn css_px(&self, device: f64) -> f64 {
        device / self.document.zoom()
    }

    /// A scroll offset in CSS pixels, at the single precision the captured
    /// offsets have.
    pub(crate) fn css_scroll(&self, device: f64) -> f64 {
        if self.document.zoom() == 1.0 {
            return device;
        }
        f64::from(self.css_px(device) as f32)
    }

    pub(crate) fn device_px(&self, css: f64) -> f64 {
        css * self.document.zoom()
    }

    /// A device-pixel point from one in CSS pixels.
    pub(crate) fn device_point(&self, x: f32, y: f32) -> (f32, f32) {
        (
            self.device_px(f64::from(x)) as f32,
            self.device_px(f64::from(y)) as f32,
        )
    }

    /// A client rectangle in CSS pixels. The captured rectangles are products
    /// with the reciprocal of the scale in single precision, not quotients.
    pub(crate) fn css_rect(&self, rect: SceneRect) -> SceneRect {
        let reciprocal = 1.0 / self.document.zoom() as f32;
        let css = |value: f32| value * reciprocal;
        SceneRect {
            x: css(rect.x),
            y: css(rect.y),
            width: css(rect.width),
            height: css(rect.height),
        }
    }

    /// A size or offset of `node` in its own CSS pixels, which its CSS `zoom`
    /// makes larger than those of the page (CSS Viewport 1, section 4).
    pub(crate) fn css_layout_unit(&self, node: NodeId, value: LayoutUnit) -> LayoutUnit {
        let zoom = self.document.zoom() * self.document.element_zoom(node);
        if zoom == 1.0 {
            return value;
        }
        LayoutUnit::from_f64(value.to_f64() / zoom)
    }
}
