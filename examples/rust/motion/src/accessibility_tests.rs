use super::*;

#[test]
fn motion_toggles_announce_each_change() {
    let app = app();
    app.advance_frame(16.0).unwrap();
    for (id, attr, initial) in [
        ("presence-toggle", "aria-expanded", true),
        ("resize-list", "aria-pressed", false),
        ("spring-toggle", "aria-pressed", false),
    ] {
        let read = || element(&app, id).get_attribute(attr).unwrap();
        assert_eq!(read(), Some(initial.to_string()), "{id}");
        click(&app, id);
        assert_eq!(read(), Some((!initial).to_string()), "{id}");
    }
}
