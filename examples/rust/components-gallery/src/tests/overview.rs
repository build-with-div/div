use super::*;

mod meeting;

#[test]
fn overview_fits_the_window() {
    for (width, height) in [(900, 640), (900, 700), (1280, 800)] {
        for (theme, name) in [
            (Themes::Both, "both"),
            (Themes::Light, "light"),
            (Themes::Dark, "dark"),
        ] {
            let metrics =
                ViewportMetrics::from_logical_size(width as f64, height as f64, 1.0).unwrap();
            let mut app = HeadlessApp::new(metrics).unwrap();
            app.mount(move || gallery(crate::overview::INDEX, theme))
                .unwrap();
            if let Some(folder) = std::env::var_os("DIV_GALLERY_PICTURES") {
                let path = std::path::PathBuf::from(folder)
                    .join(format!("gallery-{name}-{width}x{height}.png"));
                app.render_png_to(0.0, path.to_str().unwrap()).unwrap();
            }
            let document = app.document();
            document.update_all().unwrap();
            for panel_name in ["Light", "Dark"] {
                if theme != Themes::Both && !panel_name.eq_ignore_ascii_case(name) {
                    continue;
                }
                let panel = find(&document.body(), &|element| {
                    element.get_attribute("data-panel").unwrap().as_deref() == Some(panel_name)
                })
                .unwrap();
                let bounds = panel.bounding_rect().unwrap().unwrap();
                if height >= 700 {
                    assert_eq!(
                        panel.scroll_height().unwrap(),
                        panel.client_height().unwrap(),
                        "{width} {name} {panel_name}"
                    );
                }
                assert_eq!(panel.scroll_width().unwrap(), panel.client_width().unwrap());
                for slot in crate::overview::PAGE.slots {
                    let mut elements = Vec::new();
                    all_slots(&panel, slot, &mut elements);
                    assert!(!elements.is_empty(), "missing {slot}");
                    for element in elements {
                        let rect = element.bounding_rect().unwrap().unwrap();
                        assert!(
                            rect.x >= bounds.x
                                && rect.x + rect.width <= bounds.x + bounds.width
                                && rect.y >= 0.0
                                && rect.y + rect.height <= height as f32
                                && rect.width > 0.0
                                && rect.height > 0.0,
                            "{width} {name} {panel_name} {slot} {rect:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn reminder_and_notes_respond_to_input() {
    let metrics = ViewportMetrics::from_logical_size(900.0, 640.0, 1.0).unwrap();
    let mut app = HeadlessApp::new(metrics).unwrap();
    app.mount(application_view).unwrap();
    let document = app.document();
    document.update_all().unwrap();
    let body = document.body();
    let switch = first_slot(&body, "switch").unwrap();
    let slider = first_slot(&body, "slider").unwrap();
    let thumb = first_slot(&body, "slider-thumb").unwrap();
    let minutes = || thumb.get_attribute("aria-valuenow").unwrap().unwrap();
    assert_eq!(minutes(), "20");
    click(document, &switch);
    assert!(slot_with_text(&body, "badge", "Off").is_some());
    click(document, &slider);
    assert_eq!(minutes(), "20");
    click(document, &switch);
    assert!(slot_with_text(&body, "badge", "Off").is_none());
    click(document, &slider);
    assert_ne!(minutes(), "20");
    let mut badges = Vec::new();
    all_slots(&body, "badge", &mut badges);
    assert_eq!(
        badges
            .iter()
            .filter(|badge| badge.text_content().unwrap() == "20 min before")
            .count(),
        1
    );
    click(document, &first_slot(&body, "textarea").unwrap());
    document.dispatch_text_input("Review").unwrap();
    document.update_all().unwrap();
    assert!(body.text_content().unwrap().contains("1 word"));
    document.dispatch_text_input(" at lunch").unwrap();
    document.update_all().unwrap();
    assert!(body.text_content().unwrap().contains("3 words"));
    click(
        document,
        &slot_with_text(&body, "gallery-theme", "Dark").unwrap(),
    );
    click(
        document,
        &slot_with_text(&body, "gallery-theme", "Light").unwrap(),
    );
    assert!(body.text_content().unwrap().contains("3 words"));
    assert_eq!(
        first_slot(&body, "textarea")
            .unwrap()
            .control_value()
            .unwrap()
            .as_deref(),
        Some("Review at lunch")
    );
}

#[test]
fn overview_opens_in_both_themes_and_links_back_from_the_list() {
    let mut app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(900.0, 640.0, 1.0).unwrap()).unwrap();
    app.mount(application_view).unwrap();
    let document = app.document();
    document.update_all().unwrap();
    let body = document.body();
    let mut bars = Vec::new();
    all_slots(&body, "progress", &mut bars);
    assert_eq!(bars.len(), 2, "a checklist in each theme");
    let progress = |index: usize| bars[index].get_attribute("aria-valuenow").unwrap();
    let initial = progress(0);
    assert!(initial.is_some());
    click(document, &first_slot(&body, "label").unwrap());
    assert_ne!(progress(0), initial);
    assert_eq!(progress(1), initial);
    click(
        document,
        &slot_with_text(&body, "button", "Finish all").unwrap(),
    );
    assert_eq!(progress(0).as_deref(), Some("100"));
    click(document, &slot_with_text(&body, "button", "Reset").unwrap());
    assert_eq!(progress(0), initial);
    click(
        document,
        &slot_with_text(&body, "gallery-nav-item", "Accordion").unwrap(),
    );
    assert!(first_slot(&body, "accordion").is_some());
    assert!(first_slot(&body, "progress").is_none());
    click(document, &first_slot(&body, "gallery-overview").unwrap());
    assert!(first_slot(&body, "progress").is_some());
}
