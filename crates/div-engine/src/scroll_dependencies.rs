//! A scroll changes offsets, but cannot by itself change which boxes
//! depend on the offset. Keep one answer for consecutive steps in the
//! same scrollport, including steps of an animated scroll.

use crate::{Engine, NativeDocument};
use div_dom::NodeId;
use div_layout::Fragment;

#[derive(Default)]
pub(super) struct ScrollDependencies {
    ordinary: Option<NodeId>,
    #[cfg(test)]
    walks: usize,
}

impl Engine {
    // Check before consulting the answer (a scroll can run during an
    // update), and before clearing dirty flags at the end of a frame.
    // Even a paint change can replace a fixed background.
    pub(super) fn discard_changed_scroll_dependencies(&mut self) {
        if self.dirty.layout || self.dirty.restyled() {
            self.scroll_dependencies.ordinary = None;
        }
    }

    /// Whether the scroll moves sticky boxes or passes fixed ink.
    pub(super) fn scroll_dependencies(&mut self, node: NodeId) -> (bool, bool) {
        self.discard_changed_scroll_dependencies();
        if self.scroll_dependencies.ordinary == Some(node) {
            return (false, false);
        }
        #[cfg(test)]
        {
            self.scroll_dependencies.walks += 1;
        }
        // Sticky fragment positions currently resolve during layout. Invalidate
        // that dependency only when this scrollport owns a sticky descendant;
        // ordinary scrolling retains its existing compositor-only path.
        fn contains_sticky(fragment: &Fragment, document: &NativeDocument) -> bool {
            for child in &fragment.children {
                if child.owns_element_box()
                    && document.node(child.node_id).style.position == div_style::Position::Sticky
                {
                    return true;
                }
                if child.owns_scroll_box()
                    && child
                        .scroll_area
                        .is_some_and(|area| area.is_scroll_container())
                {
                    continue;
                }
                if contains_sticky(child, document) {
                    return true;
                }
            }
            false
        }
        let scroll_box = self
            .layout_of(node)
            .and_then(|root| root.find_scroll_box(node));
        let sticky = scroll_box.is_some_and(|box_| contains_sticky(box_, &self.document));
        // The root scroller's contents are one layer; a box fixed to the
        // viewport paints in it with the scroll offset undone, so it repaints.
        // So does a background fixed to the viewport, in every scroller.
        let holds_viewport_fixed = scroll_box.is_some_and(|box_| {
            box_.children
                .iter()
                .any(|child| child.ignores_root_scroll(&self.document))
                || self.scrolls_under_fixed_background(box_)
        });
        self.scroll_dependencies.ordinary =
            (!sticky && !holds_viewport_fixed && scroll_box.is_some()).then_some(node);
        (sticky, holds_viewport_fixed)
    }
}

#[cfg(test)]
mod tests {
    use crate::{Engine, NodeHandle, ViewportMetrics};
    use div_dom::ElementTag;

    fn append(engine: &mut Engine, parent: NodeHandle, css: &str) -> NodeHandle {
        let child = engine.create_native_element(ElementTag::Div).unwrap();
        engine.set_attribute(child, "style", css).unwrap();
        engine.append_child(parent, child).unwrap();
        child
    }

    fn page() -> (Engine, NodeHandle, NodeHandle) {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(400., 300., 1.).unwrap()).unwrap();
        let root = engine.root();
        let port = append(&mut engine, root, "height:100px; overflow:hidden");
        let header = append(&mut engine, port, "height:20px");
        append(&mut engine, port, "height:500px");
        (engine, port, header)
    }

    fn step(engine: &mut Engine, port: NodeHandle, offset: f64) {
        engine.scroll_to(port, 0., offset).unwrap();
        engine.scene().unwrap();
        assert_eq!(engine.scroll_offset(port).unwrap().1, offset);
    }

    #[test]
    fn consecutive_steps_share_one_search_until_a_header_becomes_sticky() {
        let (mut engine, port, header) = page();
        for y in 1..=100 {
            step(&mut engine, port, f64::from(y));
        }
        assert_eq!(engine.scroll_dependencies.walks, 1);
        assert_eq!(engine.bounds(header).unwrap().unwrap().y, -100.);
        engine
            .set_attribute(header, "style", "height:20px;position:sticky;top:0")
            .unwrap();
        engine.scene().unwrap();
        let layouts = engine.stats().layouts;
        step(&mut engine, port, 125.);
        assert_eq!(engine.stats().layouts, layouts + 1);
        assert_eq!(engine.bounds(header).unwrap().unwrap().y, 0.);
        assert_eq!(engine.scroll_dependencies.walks, 2);
    }

    #[test]
    fn a_fixed_background_changes_what_a_scroll_invalidates() {
        let (mut engine, port, header) = page();
        step(&mut engine, port, 1.);
        for (background, fixed) in [("linear-gradient(red,blue) fixed", true), ("none", false)] {
            engine
                .set_attribute(
                    header,
                    "style",
                    format!("height:20px;background:{background}"),
                )
                .unwrap();
            engine.scene().unwrap();
            let before = engine.dirty_generations();
            step(&mut engine, port, if fixed { 2. } else { 3. });
            let after = engine.dirty_generations();
            assert_eq!(after.paint - before.paint, u64::from(fixed));
            assert_eq!(after.compositing - before.compositing, u64::from(!fixed));
        }
    }

    #[test]
    fn adding_and_removing_a_viewport_fixed_box_changes_root_scrolling() {
        let (mut engine, _, _) = page();
        let root = engine.root();
        append(&mut engine, root, "height:700px");
        step(&mut engine, root, 10.);
        let fixed = append(
            &mut engine,
            root,
            "position:fixed;top:0;width:20px;height:20px",
        );
        engine.scene().unwrap();
        let before = engine.dirty_generations();
        step(&mut engine, root, 20.);
        assert_eq!(engine.dirty_generations().paint, before.paint + 1);
        assert_eq!(engine.bounds(fixed).unwrap().unwrap().y, 0.);
        engine.remove(fixed).unwrap();
        engine.scene().unwrap();
        let before = engine.dirty_generations();
        step(&mut engine, root, 30.);
        assert_eq!(
            engine.dirty_generations().compositing,
            before.compositing + 1
        );
        step(&mut engine, root, 40.);
        assert_eq!(engine.scroll_dependencies.walks, 3);
    }

    #[test]
    fn only_the_inner_scroller_owns_the_sticky_header() {
        let (mut engine, outer, _) = page();
        let inner = append(&mut engine, outer, "height:80px;overflow:hidden");
        append(&mut engine, inner, "position:sticky;top:0;height:10px");
        append(&mut engine, inner, "height:300px");
        step(&mut engine, outer, 10.);
        step(&mut engine, outer, 20.);
        assert_eq!(engine.scroll_dependencies.walks, 1);
        let layouts = engine.stats().layouts;
        step(&mut engine, inner, 10.);
        assert_eq!(engine.stats().layouts, layouts + 1);
        assert_eq!(engine.scroll_dependencies.walks, 2);
    }
}
