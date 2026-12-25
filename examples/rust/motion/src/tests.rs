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

#[test]
fn a_retargeted_spring_keeps_position_and_overshoots_before_resting() {
    let app = app();
    let knob = element(&app, "spring-knob");
    let end = element(&app, "spring-track").width().unwrap() - knob.width().unwrap();
    let x = || knob.computed_style().unwrap().transform.e;
    assert_eq!(x(), 0.0);
    click(&app, "spring-toggle");
    app.advance_frame(100.0).unwrap();
    // First half-period of the underdamped oscillator. At π the sine term
    // vanishes and displacement reverses with its amplitude scaled by e^-1.
    assert_eq!(x(), (f64::from(end) * (1.0 + (-1.0_f64).exp())) as f32);
    let before = x();
    click(&app, "spring-toggle");
    assert_eq!(x(), before);
    app.advance_frame(spring::DURATION_MS).unwrap();
    assert_eq!(x(), 0.0);
}

#[test]
fn drag_capture_follows_the_pointer_outside_the_knob_then_snaps() {
    let app = app();
    let document = app.document();
    let knob = element(&app, "spring-knob");
    let box_ = knob.bounding_rect().unwrap().unwrap();
    let (x, y) = (box_.x + 8.0, box_.y + 8.0);
    let dispatch = |kind, x| {
        document
            .dispatch_pointer_input(PointerInput::mouse(kind, x, y))
            .unwrap()
    };
    dispatch(PointerInputKind::Down, x);
    // Pointer Events Level 3 § Process pending pointer capture: subsequent
    // pointer input is retargeted to the capture owner, even outside its box.
    assert!(knob.has_pointer_capture(PointerId::MOUSE).unwrap());
    dispatch(PointerInputKind::Move, x + 120.0);
    assert_eq!(knob.computed_style().unwrap().transform.e, 120.0);
    dispatch(PointerInputKind::Up, x + 120.0);
    assert!(!knob.has_pointer_capture(PointerId::MOUSE).unwrap());
    app.advance_frame(spring::DURATION_MS).unwrap();
    let end = element(&app, "spring-track").width().unwrap() - knob.width().unwrap();
    assert_eq!(knob.computed_style().unwrap().transform.e, end);
}
