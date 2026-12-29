//! A pointer that moves restyles what it left and entered, and all that
//! depends on their `:hover`. In these tests the engine compares the states
//! of all other elements with those their styles were made for.

use div_dom::ElementTag;
use div_engine::{Engine, FocusOrigin, NodeHandle, PointerEventKind, ViewportMetrics};
use div_style::stylesheet::StyleSheet;

const SHEET: &str = "\
    .row { height: 20px }\n\
    .row:hover { opacity: 0.5 }\n\
    .row:hover + .row { opacity: 0.25 }\n\
    .list:has(.last:hover) .first { opacity: 0.125 }\n\
    label { display: block; height: 20px }\n\
    input:hover { opacity: 0.5 }\n\
    input:focus { opacity: 0.25 }\n";

struct Page {
    engine: Engine,
    list: NodeHandle,
    rows: [NodeHandle; 4],
    label: NodeHandle,
    field: NodeHandle,
}

impl Page {
    fn new() -> Self {
        let viewport = ViewportMetrics::from_logical_size(200.0, 200.0, 1.0).unwrap();
        let mut engine = Engine::new(viewport).unwrap();
        let (sheet, report) = StyleSheet::from_css(SHEET);
        assert!(report.is_empty(), "{report}");
        engine.adopt_style_sheet(&sheet).unwrap();
        let root = engine.root();
        let mut add = |parent, tag, name, value| {
            let node = engine.create_native_element(tag).unwrap();
            engine.set_attribute(node, name, value).unwrap();
            engine.append_child(parent, node).unwrap();
            node
        };
        let list = add(root, ElementTag::Div, "class", "list");
        let rows = ["row first", "row", "row", "row last"]
            .map(|class| add(list, ElementTag::Div, "class", class));
        let field = add(root, ElementTag::Input, "id", "field");
        let label = engine.create_native_element(ElementTag::Div).unwrap();
        engine.set_qualified_name(label, None, "label").unwrap();
        engine.set_attribute(label, "for", "field").unwrap();
        engine.append_child(root, label).unwrap();
        engine.update().unwrap();
        Self {
            engine,
            list,
            rows,
            label,
            field,
        }
    }

    fn point(&mut self, at: NodeHandle) {
        let rect = self.engine.client_rects(at).unwrap()[0];
        let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        let update = self
            .engine
            .pointer_event(1, PointerEventKind::Move, x, y)
            .unwrap();
        assert_eq!(update.target, Some(at));
    }

    /// The opacity of the rows and of the field.
    fn look(&mut self) -> [f32; 5] {
        self.engine.update().unwrap();
        let [a, b, c, d] = self.rows;
        [a, b, c, d, self.field].map(|node| self.engine.computed_style(node).unwrap().opacity)
    }
}

#[test]
fn what_a_pointer_leaves_and_enters_restyles() {
    let mut page = Page::new();
    let [first, second, _, last] = page.rows;
    assert_eq!(page.look(), [1.0; 5]);
    page.point(first);
    assert_eq!(page.look(), [0.5, 0.25, 1.0, 1.0, 1.0]);
    page.point(second);
    assert_eq!(page.look(), [1.0, 0.5, 0.25, 1.0, 1.0]);
    page.point(last);
    assert_eq!(page.look(), [0.125, 1.0, 1.0, 0.5, 1.0]);
    page.point(page.label);
    assert_eq!(page.look(), [1.0, 1.0, 1.0, 1.0, 0.5]);
    page.engine.pointer_leave(1);
    assert_eq!(page.look(), [1.0; 5]);
}

#[test]
fn moves_between_two_frames_and_other_changes_add_up() {
    let mut page = Page::new();
    let [first, second, third, last] = page.rows;
    // Two moves before the next frame.
    page.point(first);
    page.point(third);
    assert_eq!(page.look(), [1.0, 1.0, 0.5, 0.25, 1.0]);
    // A state that is not the pointer's, before and after a move.
    let focus = |page: &mut Page| {
        let engine = &mut page.engine;
        engine
            .focus_with_origin(page.field, FocusOrigin::Script)
            .unwrap();
    };
    focus(&mut page);
    page.point(second);
    assert_eq!(page.look(), [1.0, 0.5, 0.25, 1.0, 0.25]);
    page.engine.blur(page.field).unwrap();
    page.point(first);
    assert_eq!(page.look(), [0.5, 0.25, 1.0, 1.0, 1.0]);
    page.point(last);
    focus(&mut page);
    assert_eq!(page.look(), [0.125, 1.0, 1.0, 0.5, 0.25]);
    // What the pointer left is gone before the next frame.
    page.point(second);
    page.engine.remove(last).unwrap();
    assert_eq!(page.engine.children(page.list).unwrap().len(), 3);
    page.engine.update().unwrap();
    let opacity = |node| page.engine.computed_style(node).unwrap().opacity;
    assert_eq!([first, second, third].map(opacity), [1.0, 0.5, 0.25]);
}

#[test]
fn a_move_that_changes_no_style_draws_nothing() {
    let mut page = Page::new();
    // The sheet has rules for `:hover`, but none for a label or its list.
    page.engine.set_attribute(page.label, "for", "").unwrap();
    let drawn = page.engine.scene().unwrap().generation();
    page.point(page.label);
    assert_eq!(page.look(), [1.0; 5]);
    assert!(page.engine.is_scene_current(drawn));
    page.point(page.rows[0]);
    assert_eq!(page.look(), [0.5, 0.25, 1.0, 1.0, 1.0]);
    assert!(!page.engine.is_scene_current(drawn));
}
