use super::*;

#[test]
fn focus_after_removal_goes_forward_then_back_then_to_the_field() {
    let mut ui = ui();
    for (remove, target) in [
        ("Build with Div", "Ship to production"),
        ("Ship to production", "Learn Rust"),
        ("Learn Rust", ""),
    ] {
        ui.by_role("button", &format!("Remove {remove}"))
            .focus()
            .unwrap();
        ui.press(Key::Enter);
        let next = if target.is_empty() {
            ui.by_id("title")
        } else {
            ui.by_role("button", &format!("Remove {target}"))
        };
        assert!(next.has_focus().unwrap(), "after removing {remove}");
    }
}
