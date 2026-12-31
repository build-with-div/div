//! The three views of a layout used by point queries and client geometry.
//! A visual update invalidates them together. Many updates have no reader
//! before the next one, for example during a programmatic scroll.

use crate::{client_geometry, BoxRects, Engine, Fragment, HitEntry, NodeTable};
use std::cell::{Cell, OnceCell};

#[derive(Default)]
pub(super) struct Map {
    pub(super) queries: PointQueries,
    pub(super) entries: Vec<HitEntry>,
    pub(super) rects: NodeTable<BoxRects>,
    pub(super) worlds: crate::hit_geometry::Worlds,
}

// Repeated point queries in a scrolled list need very few of the
// entries. Retain their indices in the existing order, without touching
// the entries used for client rectangles or out-of-viewport events.
#[derive(Default)]
pub(super) struct PointQueries {
    count: Cell<u8>,
    screen: OnceCell<Option<Screen>>,
}

struct Screen {
    width: f32,
    height: f32,
    indices: Vec<usize>,
}

impl Map {
    pub(super) fn candidates(
        &self,
        x: f32,
        y: f32,
        viewport: &div_geometry::ViewportMetrics,
    ) -> Option<&[usize]> {
        if self.entries.len() < 256 {
            return None;
        }
        let queries = &self.queries;
        let seen = queries.count.get();
        // A click or scroll often needs just one hit test per map.
        if seen < 2 {
            queries.count.set(seen + 1);
            return None;
        }
        let screen = queries
            .screen
            .get_or_init(|| {
                let width = viewport.physical_width() as f32;
                let height = viewport.physical_height() as f32;
                let mut indices = Vec::new();
                for (i, entry) in self.entries.iter().enumerate().rev() {
                    // An SVG shape can be a target outside its outer box.
                    if entry.outer_svg
                        || (entry.takes_hits
                            && !self.worlds.outside_rows(
                                entry.world_to_local,
                                width,
                                height,
                                entry.height,
                            ))
                    {
                        // Avoid a second long list on dense pages.
                        if indices.len() == self.entries.len() / 4 {
                            return None;
                        }
                        indices.push(i);
                    }
                }
                Some(Screen {
                    width,
                    height,
                    indices,
                })
            })
            .as_ref()?;
        if x >= 0. && x <= screen.width && y >= 0. && y <= screen.height {
            Some(&screen.indices)
        } else {
            None
        }
    }
}

#[derive(Default)]
pub(super) struct HitMap {
    current: OnceCell<Map>,
    // Keep the allocations for the next walk. Only one of these two
    // cells holds a map at a time.
    spare: Cell<Map>,
}

impl HitMap {
    // Shrink after a large removal, including when an earlier update
    // put the old map aside and no query has needed a new one since.
    // Temporary layout styles can require an immediate rebuild. Never
    // discard that current map.
    pub(super) fn discard_spare(&mut self) {
        self.spare.set(Map::default());
    }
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
            old.queries = PointQueries::default();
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
    fn viewport_queries_match_the_complete_stack_across_scrolls() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(240., 180., 1.25).unwrap()).unwrap();
        let root = engine.root();
        let list = child(
            &mut engine,
            root,
            "height:150px;overflow:auto;perspective:600px",
        );
        for i in 0..320 {
            let style = match i % 5 {
                0 => "height:25px;transform:rotateZ(-3deg)",
                1 => "height:25px;transform:rotateY(5deg) translateZ(3px)",
                2 => "height:25px;transform:scaleY(-1)",
                3 => "height:25px;pointer-events:none",
                _ => "height:25px",
            };
            child(&mut engine, list, style);
        }
        for scroll in [0., 256., 5120., 30.] {
            engine.scroll_to(list, 0., scroll).unwrap();
            for (x, y) in [
                (0., 0.),
                (10., 3.),
                (8., 10.),
                (14., 150.),
                (240., 180.),
                (-1., 70.),
                (121., 320.),
            ] {
                let got = engine.hit_test(x, y).unwrap();
                let map = engine.hit_map();
                let (dx, dy) = engine.device_point(x, y);
                assert_eq!(got, engine.hit_from(map, dx, dy, map.entries.iter().rev()));
            }
            let map = engine.hit_map();
            let subset = map.candidates(1., 1., &engine.viewport).unwrap();
            assert!(!subset.is_empty() && subset.len() < map.entries.len() / 4);
            assert!(map.candidates(-1., 70., &engine.viewport).is_none());
            assert!(map.candidates(0., 300., &engine.viewport).is_none());
        }
    }

    #[test]
    fn removing_a_large_list_releases_unused_geometry() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(240., 180., 1.).unwrap()).unwrap();
        let root = engine.root();
        let list = child(&mut engine, root, "height:100px;overflow:hidden");
        let children: Vec<_> = (0..256)
            .map(|_| child(&mut engine, list, "height:20px"))
            .collect();
        assert_eq!(engine.hit_test(10., 25.).unwrap(), Some(children[1]));
        engine.scroll_to(list, 0., 20.).unwrap();
        engine.scene().unwrap();
        assert!(engine.hits.spare.get_mut().entries.capacity() >= 256);
        engine.remove(list).unwrap();
        engine.scene().unwrap();
        assert_eq!(engine.hits.spare.get_mut().entries.capacity(), 0);
        let next = child(&mut engine, root, "height:90px");
        assert_eq!(engine.hit_test(10., 25.).unwrap(), Some(next));
        assert!(engine.bounds(children[1]).is_err());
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
