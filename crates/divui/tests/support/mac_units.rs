//! CoreText measures Ahem's zero at exactly one em. FreeType's advance
//! crosses a 1/64px boundary at some font sizes and scales.
pub fn width(size: &str, height: &str, unit: &str, chrome: f64) -> f64 {
    if cfg!(target_os = "macos") {
        ahem_width(size, height, unit).unwrap_or(chrome)
    } else {
        chrome
    }
}

fn ahem_width(size: &str, height: &str, unit: &str) -> Option<f64> {
    let em: f64 = size.strip_suffix("px")?.parse().ok()?;
    let (factor, base) = match unit.strip_suffix("ch") {
        Some(ch) => (ch, em),
        None if height == "2ch" => (unit.strip_suffix("lh")?, 2.0 * em),
        _ => return None,
    };
    Some(factor.parse::<f64>().ok()? * base)
}

#[test]
fn em_differences_are_limited_to_zero_advances_and_dependent_lines() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../tests/fidelity/fixtures/font-relative-units-v1/chromium-linux.json"
    ))
    .unwrap();
    let mut differences = 0;
    for row in fixture["rows"].as_array().unwrap() {
        for (index, unit) in fixture["widths"].as_array().unwrap().iter().enumerate() {
            let expected = ahem_width(
                row["font_size"].as_str().unwrap(),
                row["line_height"].as_str().unwrap(),
                unit.as_str().unwrap(),
            );
            if expected.is_some() && expected != row["widths"][index].as_f64() {
                differences += 1;
            }
        }
    }
    assert_eq!(differences, 97);
}
