use super::{Engine, NodeId};

impl Engine {
    /// The viewport owns the outer bars even when it took its overflow
    /// from the body. An element bar hits its owner directly. A hit on
    /// a descendant can be a fixed box covering the ancestor's bar.
    pub(super) fn scroll_bar_candidates(
        &self,
        target: NodeId,
    ) -> impl Iterator<Item = NodeId> + '_ {
        let root = self.document.root();
        let viewport = self
            .latest_fragment
            .as_ref()
            .and_then(|layout| layout.viewport_scrollport)
            .filter(|port| port.horizontal_scrollbar || port.vertical_scrollbar)
            .map(|_| root);
        let element = (target != root && self.document.node(target).style.is_scroll_container())
            .then_some(target);
        viewport.into_iter().chain(element)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PointerEventKind, ViewportMetrics};
    use div_dom::ElementTag;
    use div_style::{Display, LengthValue, Overflow, StyleProperty};

    #[test]
    fn a_move_without_a_scroll_container_needs_no_scroll_box_search() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(300.0, 300.0, 1.0).unwrap()).unwrap();
        let parent = engine.create_element(ElementTag::Div).unwrap();
        let child = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), parent).unwrap();
        engine.append_child(parent, child).unwrap();
        for element in [parent, child] {
            engine
                .set_property(element, StyleProperty::Display, Display::Block.into())
                .unwrap();
            engine
                .set_property(
                    element,
                    StyleProperty::Height,
                    LengthValue::px(100.0).into(),
                )
                .unwrap();
        }
        let candidates = |engine: &mut Engine| {
            let moved = engine
                .pointer_event(1, PointerEventKind::Move, 25.0, 25.0)
                .unwrap();
            assert_eq!(moved.target, Some(child));
            engine
                .scroll_bar_candidates(engine.resolve(child).unwrap())
                .collect::<Vec<_>>()
        };
        assert!(candidates(&mut engine).is_empty());
        engine
            .set_property(parent, StyleProperty::OverflowY, Overflow::Scroll.into())
            .unwrap();
        assert!(candidates(&mut engine).is_empty());
        let parent = engine.resolve(parent).unwrap();
        assert_eq!(
            engine.scroll_bar_candidates(parent).collect::<Vec<_>>(),
            [parent]
        );
    }
}
