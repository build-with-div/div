use super::*;

#[test]
fn gallery_has_navigation_and_one_main_landmark() {
    let mut app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(800.0, 600.0, 1.0).unwrap()).unwrap();
    app.mount(|| gallery(0, Themes::Light)).unwrap();
    let tree = app.document().accessibility_update().unwrap();
    assert!(tree
        .nodes
        .iter()
        .any(|(_, n)| n.role() == div::AccessibilityRole::Heading && n.level() == Some(2)));
    assert!(tree
        .nodes
        .iter()
        .any(|(_, n)| n.label() == Some("Accordion") && n.aria_current().is_some()));
    for role in [
        div::AccessibilityRole::Navigation,
        div::AccessibilityRole::Main,
    ] {
        assert_eq!(
            tree.nodes.iter().filter(|(_, n)| n.role() == role).count(),
            1,
            "{role:?}"
        );
    }
}

#[test]
fn gallery_labels_target_their_own_control() {
    let mut app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(640.0, 480.0, 1.0).unwrap()).unwrap();
    app.mount(|| {
        prepare_document();
        with_theme(Theme::LIGHT, || {
            view! {
                <div>
                    {field("Name", view! { <Input input_type={"text"} /> })}
                    {wide_field("Name", view! { <Input input_type={"text"} /> })}
                </div>
            }
        })
    })
    .unwrap();
    let root = app.document().body().first_child().unwrap().unwrap();
    let mut row = root.first_child().unwrap();
    let mut ids = Vec::new();
    while let Some(wrapper) = row {
        let label = wrapper.first_child().unwrap().unwrap();
        let input = label.next_sibling().unwrap().unwrap();
        let id = label.get_attribute("for").unwrap().expect("label target");
        assert!(!id.is_empty() && !ids.contains(&id));
        assert_eq!(input.get_attribute("id").unwrap(), Some(id.clone()));
        ids.push(id);
        row = wrapper.next_sibling().unwrap();
    }
    assert_eq!(ids.len(), 2);
    let tree = app.document().accessibility_update().unwrap();
    assert_eq!(
        tree.nodes
            .iter()
            .filter(|(_, node)| node.role() == div::AccessibilityRole::TextInput
                && node.label() == Some("Name"))
            .count(),
        2
    );
}
