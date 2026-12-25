use super::*;

fn app() -> HeadlessApp {
    let mut app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0).unwrap()).unwrap();
    app.document().adopt_stylesheet(&sheet::SHEET).unwrap();
    app.mount(view).unwrap();
    app
}

fn element(app: &HeadlessApp, id: &str) -> Element {
    app.document().element_by_id(id).unwrap().unwrap()
}

fn click(app: &HeadlessApp, id: &str) {
    element(app, id).dispatch_click_event().unwrap();
}

#[test]
fn the_exit_fade_keeps_the_card_mounted_until_the_effect_finishes() {
    let app = app();
    let card = element(&app, "presence-card");
    // Web Animations § Keyframe effect and § Linear easing: halfway between
    // opacity 0 and 1 at half the 240 ms duration.
    app.advance_frame(120.0).unwrap();
    assert_eq!(card.computed_style().unwrap().opacity, 0.5);
    app.advance_frame(120.0).unwrap();
    click(&app, "presence-toggle");
    app.advance_frame(120.0).unwrap();
    assert_eq!(
        element(&app, "presence-card")
            .computed_style()
            .unwrap()
            .opacity,
        0.5
    );
    click(&app, "presence-toggle");
    assert!(card.is_same_node(&element(&app, "presence-card")).unwrap());
    app.advance_frame(240.0).unwrap();
    assert_eq!(card.computed_style().unwrap().opacity, 1.0);
    click(&app, "presence-toggle");
    app.advance_frame(240.0).unwrap();
    assert!(
        app.document()
            .element_by_id("presence-card")
            .unwrap()
            .is_none()
    );
    assert!(!app.document().has_animation_frame_callbacks());
}
