use super::*;

fn picture(app: &HeadlessApp, name: &str) {
    if let Some(folder) = std::env::var_os("DIV_GALLERY_PICTURES") {
        end_motion(app.document());
        let path = std::path::PathBuf::from(folder).join(format!("gallery-{name}.png"));
        app.render_png_to(app.document().get_time().unwrap(), path.to_str().unwrap())
            .unwrap();
    }
}

#[test]
fn edits_follow_the_meeting_between_tabs_and_theme_views() {
    let mut app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(1280.0, 800.0, 1.0).unwrap()).unwrap();
    app.mount(application_view).unwrap();
    let document = app.document();
    document.update_all().unwrap();
    let body = document.body();
    let panel = find(&body, &|e| {
        e.get_attribute("data-panel").unwrap().as_deref() == Some("Light")
    })
    .unwrap();
    let tab = |name| {
        click(
            document,
            &slot_with_text(&panel, "tabs-trigger", name).unwrap(),
        );
        assert_eq!(
            panel.scroll_height().unwrap(),
            panel.client_height().unwrap(),
            "{name}"
        );
    };
    tab("Details");
    let title = first_slot(&panel, "input").unwrap();
    click(document, &title);
    key(document, div::Key::End);
    document.dispatch_text_input(" draft").unwrap();
    document.update_all().unwrap();
    assert_eq!(
        first_slot(&panel, "card-title")
            .unwrap()
            .text_content()
            .unwrap(),
        "Design review draft"
    );
    let choose_next = || {
        let trigger = first_slot(&panel, "select-trigger").unwrap();
        trigger.focus().unwrap();
        key(document, div::Key::Enter);
        key(document, div::Key::ArrowDown);
        key(document, div::Key::Enter);
        end_motion(document);
        trigger.text_content().unwrap()
    };
    assert_eq!(choose_next(), "Meeting room");
    click(
        document,
        &slot_with_text(&panel, "label", "Repeat weekly").unwrap(),
    );
    tab("Schedule");
    assert!(panel
        .text_content()
        .unwrap()
        .contains("Meeting room · Weekly"));
    assert_eq!(choose_next(), "Tomorrow");
    click(
        document,
        &slot_with_text(&panel, "toggle-group-item", "4:00 PM").unwrap(),
    );
    assert!(panel
        .text_content()
        .unwrap()
        .contains("Tomorrow at 4:00 PM"));
    picture(&app, "schedule-1280x800");
    click(
        document,
        &slot_with_text(&panel, "button", "Pick date").unwrap(),
    );
    let date = first_slot(&panel, "input").unwrap();
    assert!(date.is_picker_open().unwrap());
    picture(&app, "calendar-1280x800");
    key(document, div::Key::ArrowRight);
    key(document, div::Key::Enter);
    assert!(!date.is_picker_open().unwrap());
    let chosen = date.control_value().unwrap().unwrap();
    assert!(!chosen.is_empty());
    let scheduled = format!("{chosen} at 4:00 PM");
    assert!(panel.text_content().unwrap().contains(&scheduled));
    click(
        document,
        &slot_with_text(&body, "gallery-theme", "Light").unwrap(),
    );
    assert_eq!(
        first_slot(&panel, "input")
            .unwrap()
            .control_value()
            .unwrap()
            .as_deref(),
        Some("Design review draft")
    );
    assert!(panel
        .text_content()
        .unwrap()
        .contains("Meeting room · Weekly"));
    assert!(panel.text_content().unwrap().contains(&scheduled));
}

#[test]
fn narrow_tabs_fit_and_keep_their_fields() {
    let mut app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(900.0, 700.0, 1.0).unwrap()).unwrap();
    app.mount(application_view).unwrap();
    let doc = app.document();
    doc.update_all().unwrap();
    for (name, tab) in [("Light", "Details"), ("Dark", "Schedule")] {
        let panel = find(&doc.body(), &|e| {
            e.get_attribute("data-panel").unwrap().as_deref() == Some(name)
        })
        .unwrap();
        click(doc, &slot_with_text(&panel, "tabs-trigger", tab).unwrap());
        assert_eq!(
            panel.client_width().unwrap(),
            panel.scroll_width().unwrap(),
            "{name}"
        );
        assert_eq!(
            panel.client_height().unwrap(),
            panel.scroll_height().unwrap(),
            "{name}"
        );
    }
    picture(&app, "edit-900x700");
}

#[test]
fn team_menu_updates_the_attendance_badge() {
    let mut app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(900.0, 700.0, 1.0).unwrap()).unwrap();
    app.mount(application_view).unwrap();
    let document = app.document();
    document.update_all().unwrap();
    let body = document.body();
    let table = first_slot(&body, "table").expect("team on the start page");
    let trigger = first_slot(&table, "dropdown-menu-trigger").unwrap();
    assert_eq!(
        first_slot(&table, "badge").unwrap().text_content().unwrap(),
        "Going"
    );
    click(document, &trigger);
    picture(&app, "replies-900x700");
    click(
        document,
        &slot_with_text(&body, "dropdown-menu-item", "Maybe").unwrap(),
    );
    end_motion(document);
    assert_eq!(
        first_slot(&table, "badge").unwrap().text_content().unwrap(),
        "Maybe"
    );
    click(
        document,
        &slot_with_text(&body, "gallery-theme", "Light").unwrap(),
    );
    let team = first_slot(&body, "table").unwrap();
    assert_eq!(
        first_slot(&team, "badge").unwrap().text_content().unwrap(),
        "Maybe"
    );
    assert!(slot_with_text(&body, "badge", "1 going").is_some());
}
