use super::*;
#[path = "accessibility_tests.rs"]
mod accessibility;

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
    // vanishes and displacement reverses with its amplitude scaled by e^-2.
    assert_eq!(x(), (f64::from(end) * (1.0 + (-2.0_f64).exp())) as f32);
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

#[test]
fn rotating_and_resizing_keep_row_identity_and_visual_position() {
    let app = app();
    let row = element(&app, "row-a");
    let bounding = || row.bounding_rect().unwrap().unwrap();
    let first = bounding();
    let other = element(&app, "row-c").bounding_rect().unwrap().unwrap();
    click(&app, "rotate-list");
    assert!(row.is_same_node(&element(&app, "row-a")).unwrap());
    assert_eq!(bounding(), first);
    app.advance_frame(layout::DURATION_MS / 2.0).unwrap();
    // CSS Transforms § Interpolation of transforms: matching translates
    // interpolate componentwise. CSSOM View § getBoundingClientRect applies it.
    assert_eq!(bounding().y, (first.y + other.y) / 2.0);
    let mid = bounding();
    click(&app, "resize-list");
    assert_eq!(bounding(), mid);
    app.advance_frame(layout::DURATION_MS).unwrap();
    assert_eq!(bounding().y, other.y);
    assert_eq!(bounding().width, 240.0);
}

#[test]
fn keyframe_sequence_plays_both_tracks_and_can_replay() {
    let app = app();
    let mark = element(&app, "sequence-mark");
    click(&app, "play-sequence");
    app.advance_frame(180.0).unwrap();
    let style = mark.computed_style().unwrap();
    // Web Animations § The effect value of a keyframe effect: at .375,
    // both tracks are halfway between the keyframes at .25 and .5.
    assert_eq!(style.transform.e, 28.0);
    assert_eq!(style.opacity, 0.75);
    click(&app, "play-sequence");
    assert_eq!(mark.computed_style().unwrap().transform.e, 28.0);
    app.advance_frame(480.0).unwrap();
    assert_eq!(mark.computed_style().unwrap().transform.e, 0.0);
    assert_eq!(mark.computed_style().unwrap().opacity, 1.0);
}

#[test]
fn reduced_motion_keeps_the_controls_working_without_an_effect() {
    let app = app();
    let doc = app.document();
    doc.set_prefers_reduced_motion(true).unwrap();
    click(&app, "presence-toggle");
    assert!(doc.element_by_id("presence-card").unwrap().is_none());
    click(&app, "spring-toggle");
    let knob = element(&app, "spring-knob");
    assert_eq!(knob.computed_style().unwrap().transform.e, 184.0);
    click(&app, "rotate-list");
    assert_eq!(
        element(&app, "row-a").computed_style().unwrap().transform,
        Transform2D::IDENTITY
    );
    click(&app, "play-sequence");
    assert!(!doc.is_animating().unwrap());
    assert!(!doc.has_animation_frame_callbacks());
}

#[test]
fn cancelled_touch_drag_releases_capture_and_returns_to_the_committed_side() {
    let app = app();
    let doc = app.document();
    let knob = element(&app, "spring-knob");
    let rect = knob.bounding_rect().unwrap().unwrap();
    let pointer = PointerId(2);
    let dispatch = |kind, dx| {
        doc.dispatch_pointer_input(PointerInput::touch(
            pointer,
            kind,
            rect.x + 8.0 + dx,
            rect.y + 8.0,
        ))
        .unwrap();
    };
    dispatch(PointerInputKind::Down, 0.0);
    assert!(knob.has_pointer_capture(pointer).unwrap());
    dispatch(PointerInputKind::Move, 120.0);
    assert_eq!(knob.computed_style().unwrap().transform.e, 120.0);
    // Pointer Events Level 3 § Implicit release of pointer capture releases
    // capture after pointercancel; the sample restores the prior endpoint.
    dispatch(PointerInputKind::Cancel, 120.0);
    assert!(!knob.has_pointer_capture(pointer).unwrap());
    app.advance_frame(spring::DURATION_MS).unwrap();
    assert_eq!(knob.computed_style().unwrap().transform.e, 0.0);
}

#[test]
fn the_authored_title_keyframes_run_on_the_same_document_clock() {
    let app = app();
    let title = element(&app, "motion-title");
    // CSS Animations Level 1 § Keyframes: linearly interpolate opacity from
    // .5 to 1 over 240ms, leaving the unanimated value after the active interval.
    app.advance_frame(0.0).unwrap();
    app.advance_frame(120.0).unwrap();
    assert_eq!(title.computed_style().unwrap().opacity, 0.75);
    app.advance_frame(120.0).unwrap();
    assert_eq!(title.computed_style().unwrap().opacity, 1.0);
}
