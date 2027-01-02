//! What a list that builds only the rows in sight asks the engine: where its
//! rows are in the layout, and to move the scroll offset without stopping
//! the scroll that is going on.

use crate::{Engine, EngineError, NodeHandle};
use div_dom::NodeId;
use div_geometry::{LayoutUnit, PhysicalOffset};
use div_layout::Fragment;

/// Where a box and its children are in a scroller, in CSS pixels. Transforms
/// and the scroll offset do not count.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ListBoxes {
    /// From the top of what the scroller scrolls to the border box.
    pub top: f64,
    /// How high the content box is.
    pub height: f64,
    /// The children that have a box, in order, with their border box's top
    /// edge measured from the top of the content box.
    pub children: Vec<(NodeHandle, f64)>,
    /// How much of the scroller shows its content.
    pub port_height: f64,
    /// The largest scroll offset.
    pub end: f64,
}

/// The first fragment of `node`, and its place from the root's origin.
fn place_of(
    fragment: &Fragment,
    node: NodeId,
    origin: PhysicalOffset,
) -> Option<(&Fragment, PhysicalOffset)> {
    let here = PhysicalOffset::new(
        origin.left + fragment.offset.left,
        origin.top + fragment.offset.top,
    );
    if fragment.node_id == node && fragment.owns_element_box() {
        return Some((fragment, here));
    }
    let mut children = fragment.children.iter();
    children.find_map(|child| place_of(child, node, here))
}

impl Engine {
    /// Changes with each layout and each scroll.
    pub fn view_version(&self) -> (u64, u64) {
        (self.scroll_motion.moved, self.stats.layouts)
    }

    /// The vertical offset of `scroller` in CSS pixels as it is now, without
    /// the layout that may still limit it.
    pub fn offset_before_layout(&self, scroller: NodeHandle) -> Result<f64, EngineError> {
        let node = self.resolve(scroller)?;
        let offset = f64::from(self.document.node(node).scroll_top);
        Ok(self.css_px(offset) / self.document.element_zoom(node))
    }

    /// Lay out what is pending, then tell where the children of `list` are
    /// in `scroller`. `None` if one of them has no box.
    pub fn list_boxes(
        &mut self,
        scroller: NodeHandle,
        list: NodeHandle,
    ) -> Result<Option<ListBoxes>, EngineError> {
        let (port, node) = (self.resolve(scroller)?, self.resolve(list)?);
        let Some(metrics) = self.scroll_metrics(scroller)? else {
            return Ok(None);
        };
        let place = |root, node| place_of(root, node, PhysicalOffset::zero());
        let Some((port_box, _)) = self.layout_of(port).and_then(|root| place(root, port)) else {
            return Ok(None);
        };
        let Some((list_box, list_at)) = place(port_box, node) else {
            return Ok(None);
        };
        // `place` started at the scroller, whose own offset it added.
        let list_top = list_at.top - port_box.offset.top;
        let css =
            |value: LayoutUnit| self.css_px(value.to_f64()) / self.document.element_zoom(node);
        let inside = list_box.border.top + list_box.padding.top;
        let around = inside + list_box.border.bottom + list_box.padding.bottom;
        let children = list_box.children.iter().filter_map(|child| {
            let index = self.node_slots.get(&child.node_id)?;
            child.owns_element_box().then(|| {
                let top = child.offset.top + child.border_box_rect().offset.top - inside;
                (self.handle_for_slot(*index), css(top))
            })
        });
        Ok(Some(ListBoxes {
            top: css(list_top - port_box.border.top),
            height: css(list_box.border_box_rect().size.height - around),
            children: children.collect(),
            port_height: metrics.client_height,
            end: (metrics.scroll_height - metrics.client_height).max(0.0),
        }))
    }

    /// Move the offset of `scroller` by `dy` CSS pixels, because what it
    /// shows moved by that much: the user sees no change. A scroll that is
    /// going on goes on, by a finger, an animation or a fling.
    pub fn shift_scroll(&mut self, scroller: NodeHandle, dy: f64) -> Result<(), EngineError> {
        if !dy.is_finite() {
            return Err(EngineError::InvalidInput("scroll deltas must be finite"));
        }
        let node = self.resolve(scroller)?;
        self.update()?;
        let dy = self.device_px(dy * self.document.element_zoom(node));
        let (left, top) = {
            let data = self.document.node(node);
            (data.scroll_left, data.scroll_top)
        };
        let next = self.clamp_scroll_offset(scroller, left.into(), f64::from(top) + dy)?;
        let moved = f64::from(next.1) - f64::from(top);
        if moved == 0.0 {
            return Ok(());
        }
        for animation in self.scroll_animations.values_mut() {
            if animation.target == scroller {
                animation.from.1 += moved;
                animation.to.1 += moved;
            }
        }
        self.shift_pan(scroller, moved);
        self.document.node_mut(node).scroll_top = next.1;
        self.invalidate_scroll(node);
        self.show_overlay_bars(node, (left, top));
        self.sample_progress_animations_after_layout()
    }

    /// Where the animated scroll of `scroller` that a script started ends, in
    /// CSS pixels, if there is one.
    pub fn scroll_destination(&self, scroller: NodeHandle) -> Result<Option<f64>, EngineError> {
        let zoom = self.document.element_zoom(self.resolve(scroller)?);
        let mut animations = self.scroll_animations.values();
        let animation = animations.find(|it| it.target == scroller && it.by_script);
        Ok(animation.map(|it| self.css_px(it.to.1) / zoom))
    }

    /// Have the animated scroll of `scroller` that a script started end at
    /// `y` CSS pixels.
    pub fn set_scroll_destination(
        &mut self,
        scroller: NodeHandle,
        y: f64,
    ) -> Result<(), EngineError> {
        let zoom = self.document.element_zoom(self.resolve(scroller)?);
        let y = f64::from(
            self.clamp_scroll_offset(scroller, 0.0, self.device_px(y * zoom))?
                .1,
        );
        let mut animations = self.scroll_animations.values_mut();
        if let Some(it) = animations.find(|it| it.target == scroller && it.by_script) {
            it.to.1 = y;
        }
        Ok(())
    }
}
