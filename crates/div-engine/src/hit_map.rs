//! The three views of a layout used by point queries and client geometry.
//! A visual update invalidates them together. Many updates have no reader
//! before the next one, for example during a programmatic scroll.

use crate::{client_geometry, BoxRects, Engine, Fragment, HitEntry, NodeTable, WorldTransform};
use std::cell::{Cell, OnceCell};

#[derive(Default)]
pub(super) struct Map {
    pub(super) entries: Vec<HitEntry>,
    pub(super) rects: NodeTable<BoxRects>,
    pub(super) worlds: NodeTable<WorldTransform>,
}

#[derive(Default)]
pub(super) struct HitMap {
    current: OnceCell<Map>,
    // Keep the allocations for the next walk. Only one of these two
    // cells holds a map at a time.
    spare: Cell<Map>,
}

impl Engine {
    pub(super) fn hit_map(&self) -> &Map {
        self.hits.current.get_or_init(|| {
            let Some(fragment) = &self.latest_fragment else {
                return Map::default();
            };
            let map = self.collect_hit_map(fragment, self.hits.spare.take());
            self.finish_hit_map(fragment, map)
        })
    }

    pub(super) fn invalidate_hit_map(&mut self, fragment: &Fragment, temporary_styles: bool) {
        if let Some(mut old) = self.hits.current.take() {
            old.entries.clear();
            old.rects = old.rects.emptied();
            old.worlds = old.worlds.emptied();
            self.hits.spare.set(old);
        }
        // Layout may temporarily replace styles. In that case visit the
        // boxes while those styles are still in effect. Embedded HTML also
        // needs its overrides during the walk, including after scrolling.
        let saved = self.use_svg_html_styles();
        if temporary_styles || !saved.is_empty() || !self.svg_html_boxes().is_empty() {
            let map = self.collect_hit_map(fragment, self.hits.spare.take());
            self.restore_svg_html_styles(saved);
            self.hits.current = OnceCell::from(self.finish_hit_map(fragment, map));
        }
    }

    fn finish_hit_map(&self, fragment: &Fragment, mut map: Map) -> Map {
        map.entries = self.order_top_layer_hits(map.entries);
        // Client quads use the source boxes. Pointer entries and clips
        // retain the physical fragment matrices from the walk.
        for (node, rects) in client_geometry::fragment_client_rects(&self.document, fragment) {
            *map.rects.place(node) = Some(BoxRects::Any(rects));
        }
        map
    }
}

#[cfg(test)]
mod tests {
    use crate::{ElementTag, Engine, NodeHandle, ViewportMetrics};

    fn child(engine: &mut Engine, parent: NodeHandle, style: &str) -> NodeHandle {
        let node = engine.create_native_element(ElementTag::Div).unwrap();
        engine.set_attribute(node, "style", style).unwrap();
        engine.append_child(parent, node).unwrap();
        node
    }

    #[test]
    fn scrolls_without_readers_skip_the_walk_and_queries_see_the_last_frame() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(200., 200., 1.).unwrap()).unwrap();
        let root = engine.root();
        let port = child(&mut engine, root, "width:100px;height:60px;overflow:hidden");
        let first = child(&mut engine, port, "height:80px");
        let second = child(&mut engine, port, "height:80px");
        engine.scene().unwrap();
        assert!(engine.hits.current.get().is_none());
        assert_eq!(engine.hit_test(25., 25.).unwrap(), Some(first));
        assert!(engine.hits.current.get().is_some());
        for offset in [10., 20., 80.] {
            engine.scroll_to(port, 0., offset).unwrap();
            engine.scene().unwrap();
            assert!(engine.hits.current.get().is_none());
        }
        assert_eq!(engine.client_rects(second).unwrap()[0].y, 0.);
        assert_eq!(engine.hit_test(25., 25.).unwrap(), Some(second));
        engine.scroll_to(port, 0., 0.).unwrap();
        assert_eq!(engine.hit_test(25., 25.).unwrap(), Some(first));
        engine
            .set_attribute(first, "style", "height:80px;transform:translateX(50px)")
            .unwrap();
        assert_ne!(engine.hit_test(25., 25.).unwrap(), Some(first));
        assert_eq!(engine.bounds(first).unwrap().unwrap().x, 50.);
        engine.set_attribute(first, "style", "height:10px").unwrap();
        assert_eq!(engine.hit_test(25., 25.).unwrap(), Some(second));
        assert_eq!(engine.bounds(second).unwrap().unwrap().y, 10.);
    }
}
