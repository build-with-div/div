//! The Windows capture measures Arial's normal spacing for rejected
//! declarations. For those rows the portable measurement is rejection.

use super::{check_line_heights, parse_literal, StyleProperty, Value, ORACLE};

#[test]
fn declarations_and_explicit_heights_match_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let cases = oracle["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 328);
    let mut explicit = Vec::new();
    for case in cases {
        if case["declared"].as_str().unwrap().is_empty() {
            let value = case["line_height"].as_str().unwrap();
            assert!(
                parse_literal(StyleProperty::LineHeight, value).is_err(),
                "{value}"
            );
        } else {
            explicit.push(case.clone());
        }
    }
    assert_eq!(explicit.len(), 280);
    check_line_heights(&explicit);
}
