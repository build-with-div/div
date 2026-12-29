use super::*;
include!("focus_test.rs");

#[test]
fn rows_report_the_filtered_total_even_when_virtualized() {
    let (mut app, log, _) = open_made_up();
    for level in [0, 3] {
        log.level.set(level);
        log.filter();
        frame(&mut app);
        let total = log.shown.with(Vec::len);
        let rows = app.document().elements_with_class("row").unwrap();
        assert!(!rows.is_empty() && rows.len() < total);
        for row in rows {
            assert_eq!(
                row.get_attribute("aria-setsize").unwrap(),
                Some(total.to_string())
            );
        }
    }
    assert_eq!(
        app.by_role("searchbox", "Filter lines")
            .get_attribute("aria-label")
            .unwrap()
            .as_deref(),
        Some("Filter lines")
    );
}
