//! Build one user-agent sheet in source order. The per-file author sheets
//! stay uninitialized even when several documents use this preset.

use div_style::stylesheet::{CascadeOrigin, StyleSheet};
use std::sync::LazyLock;

crate::stylesheet!(html_rules, "src/user_agent/html.css");
crate::stylesheet!(list_rules, "src/user_agent/lists.css");
crate::stylesheet!(table_rules, "src/user_agent/tables.css");
crate::stylesheet!(form_rules, "src/user_agent/forms.css");
#[cfg(target_os = "macos")]
crate::stylesheet!(macos_rules, "src/user_agent/macos.css");
#[cfg(target_os = "windows")]
crate::stylesheet!(windows_rules, "src/user_agent/windows.css");
crate::stylesheet!(forced_color_rules, "src/user_agent/forced_colors.css");

pub(super) static SHEET: LazyLock<StyleSheet> = LazyLock::new(|| {
    let mut sheet = StyleSheet::new(CascadeOrigin::UserAgent);
    html_rules::__append_to(&mut sheet);
    list_rules::__append_to(&mut sheet);
    table_rules::__append_to(&mut sheet);
    form_rules::__append_to(&mut sheet);
    #[cfg(target_os = "macos")]
    macos_rules::__append_to(&mut sheet);
    #[cfg(target_os = "windows")]
    windows_rules::__append_to(&mut sheet);
    forced_color_rules::__append_to(&mut sheet);
    sheet
});

#[test]
fn single_sheet_matches_the_rules_of_every_part_in_order() {
    let mut expected = StyleSheet::new(CascadeOrigin::UserAgent);
    for part in [
        &html_rules::SHEET,
        &list_rules::SHEET,
        &table_rules::SHEET,
        &form_rules::SHEET,
        #[cfg(target_os = "macos")]
        &macos_rules::SHEET,
        #[cfg(target_os = "windows")]
        &windows_rules::SHEET,
        &forced_color_rules::SHEET,
    ] {
        for rule in part.rules() {
            expected.push(rule.clone());
        }
    }
    assert_eq!(*SHEET, expected);
}
