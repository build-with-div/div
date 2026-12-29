//! Shared rule results must leave per-element adjustments and invalidation intact.
use div_dom::ElementTag;
use div_engine::{Engine, ViewportMetrics};
use div_style::stylesheet::StyleSheet;

fn page(css: &str) -> Engine {
    let mut engine =
        Engine::new(ViewportMetrics::from_logical_size(300., 200., 1.).unwrap()).unwrap();
    let (sheet, report) = StyleSheet::from_css(css);
    assert!(report.is_empty(), "{report}");
    engine.adopt_style_sheet(&sheet).unwrap();
    engine
}

#[test]
fn placeholder_color_repaints_but_placeholder_metrics_relayout() {
    let mut engine = page(
        "::placeholder { color: currentColor }
        .red { color: red } .big::placeholder { font-size: 27px }",
    );
    let node = engine.create_native_element(ElementTag::Div).unwrap();
    engine.append_child(engine.root(), node).unwrap();
    engine.update().unwrap();
    let before = engine.stats().layouts;
    let color = engine
        .computed_style(node)
        .unwrap()
        .placeholder_style
        .as_ref()
        .unwrap()
        .color;
    engine.set_attribute(node, "class", "red").unwrap();
    engine.update().unwrap();
    let red = engine.computed_style(node).unwrap();
    assert_ne!(red.placeholder_style.as_ref().unwrap().color, color);
    assert_eq!(engine.stats().layouts, before);
    engine.set_attribute(node, "class", "red big").unwrap();
    engine.update().unwrap();
    assert_eq!(
        engine
            .computed_style(node)
            .unwrap()
            .placeholder_style
            .as_ref()
            .unwrap()
            .font_size,
        27.
    );
    assert!(engine.stats().layouts > before);
}

#[test]
fn sharing_follows_the_parent_and_the_current_sheet() {
    let mut engine = page(
        ".small { --size: 11px } .big { --size: 22px }
        .row { font-size: var(--size) } .special::first-line { font-size: 33px }",
    );
    let [a, b] = ["small", "big"].map(|class| {
        let node = engine.create_native_element(ElementTag::Div).unwrap();
        engine.set_attribute(node, "class", class).unwrap();
        engine.append_child(engine.root(), node).unwrap();
        node
    });
    let [first, second, special] = ["row", "row", "row special"].map(|class| {
        let node = engine.create_native_element(ElementTag::Div).unwrap();
        engine.set_attribute(node, "class", class).unwrap();
        engine.append_child(a, node).unwrap();
        node
    });
    let size = |engine: &Engine, node| engine.computed_style(node).unwrap().font_size;
    assert_eq!(size(&engine, first), 11.);
    assert_eq!(size(&engine, second), 11.);
    assert!(engine
        .computed_style(first)
        .unwrap()
        .first_line_style
        .is_none());
    assert_eq!(
        engine
            .computed_style(special)
            .unwrap()
            .first_line_style
            .as_ref()
            .unwrap()
            .font_size,
        33.
    );
    engine.detach(second).unwrap();
    engine.append_child(b, second).unwrap();
    assert_eq!(size(&engine, second), 22.);
    assert_eq!(size(&engine, first), 11.);
    for px in [16, 31] {
        let (sheet, report) = StyleSheet::from_css(&format!(".row {{font-size:{px}px}}"));
        assert!(report.is_empty(), "{report}");
        let id = engine.adopt_style_sheet(&sheet).unwrap();
        assert_eq!(size(&engine, first), px as f32);
        engine.remove_style_sheet(id).unwrap();
        assert_eq!(size(&engine, first), 11.);
    }
}

#[test]
fn box_resets_wait_for_content_across_sheet_changes() {
    let mut engine = page(
        "*, ::before, ::after { margin: 0; padding: 0; box-sizing: border-box; border: 0 solid } q::before { content: 'quote' }",
    );
    let node = engine.create_native_element(ElementTag::Div).unwrap();
    engine.append_child(engine.root(), node).unwrap();
    let count = engine.object_counts().live_nodes;
    engine.update().unwrap();
    assert_eq!(engine.object_counts().live_nodes, count);
    let (sheet, report) = StyleSheet::from_css("div::before { content: 'hello' }");
    assert!(report.is_empty(), "{report}");
    let id = engine.adopt_style_sheet(&sheet).unwrap();
    engine.update().unwrap();
    assert!(engine.object_counts().live_nodes > count);
    engine.remove_style_sheet(id).unwrap();
    engine.update().unwrap();
    assert_eq!(engine.object_counts().live_nodes, count);
}

#[test]
fn inline_values_and_viewport_lengths_do_not_leak_between_rows() {
    let mut engine = page(".row { font-size: 10vw }");
    let [one, two, three] = ["opacity: .25", "opacity: .75", "opacity: .25"].map(|style| {
        let node = engine.create_native_element(ElementTag::Div).unwrap();
        engine.set_attribute(node, "class", "row").unwrap();
        engine.set_attribute(node, "style", style).unwrap();
        engine.append_child(engine.root(), node).unwrap();
        node
    });
    engine.update().unwrap();
    for (node, opacity) in [(one, 0.25), (two, 0.75), (three, 0.25)] {
        let style = engine.computed_style(node).unwrap();
        assert_eq!(style.opacity, opacity);
        assert_eq!(style.font_size, 30.);
    }
    engine
        .set_viewport(ViewportMetrics::from_logical_size(500., 200., 1.).unwrap())
        .unwrap();
    engine.update().unwrap();
    assert_eq!(engine.computed_style(one).unwrap().font_size, 50.);
}
