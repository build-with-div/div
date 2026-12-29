//! The line under the text that an input method composes, in editing hosts,
//! text fields and text areas, as pinned Chromium 147 draws it on Linux.

use div::{Document, Element, StylePreset};
use serde_json::Value;

/// Pictures that still differ. Chromium puts the letters of the field a pixel
/// lower, where `line-height` is not a whole number of device pixels. In the
/// half transparent host it paints all of the group one or two levels lighter;
/// the reason is not known.
const GAPS: [&str; 5] = [
    "input-loose at 1.25",
    "host-group at 1",
    "host-group at 1.25",
    "host-group at 1.5",
    "host-group at 2",
];

/// `count:rrggbb` runs, as `capture_composition_underline_oracle.py` writes them.
fn pixels(runs: &str) -> Vec<[u8; 4]> {
    runs.split(' ')
        .flat_map(|run| {
            let (count, color) = run.split_once(':').unwrap();
            let [_, r, g, b] = u32::from_str_radix(color, 16).unwrap().to_be_bytes();
            std::iter::repeat_n([r, g, b, 255], count.parse().unwrap())
        })
        .collect()
}

#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "Linux Chromium raster oracle")]
fn composed_text_is_underlined_like_in_chromium() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../tests/fidelity/fixtures/composition-underline-v1/lines-linux.json"
    ))
    .unwrap();
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let size = |name: &str| fixture[name].as_f64().unwrap();
    let mut different = Vec::new();
    let mut compared = 0;
    for (name, case) in fixture["cases"].as_object().unwrap() {
        for (scale, picture) in case["pictures"].as_object().unwrap() {
            let document = Document::with_options(
                div::ViewportMetrics::from_logical_size(
                    size("width"),
                    size("height"),
                    scale.parse().unwrap(),
                )
                .unwrap(),
                div::EngineOptions {
                    raster_configuration: div::RasterConfiguration::chromium_linux_lcd(),
                },
            )
            .unwrap();
            document.set_style_preset(StylePreset::BROWSER).unwrap();
            let ahem = include_bytes!("../../div-text/fonts/Ahem.ttf").as_slice();
            document
                .register_font_face(
                    std::sync::Arc::<[u8]>::from(ahem),
                    div::FontFaceDescriptor::new("Ahem"),
                )
                .unwrap();
            let body = document.body();
            body.set_attribute("style", &text(&fixture["body"]))
                .unwrap();
            let tag = text(&case["element"]);
            let field = Element::create(&document, &tag).unwrap();
            let style = format!("{};{}", text(&fixture["field"]), text(&case["style"]));
            field.set_attribute("style", &style).unwrap();
            let (value, caret) = (
                text(&case["text"]),
                case["caret"].as_u64().unwrap() as usize,
            );
            if tag == "div" {
                field.set_attribute("contenteditable", "true").unwrap();
                if !value.is_empty() {
                    field.append_text_node(&value).unwrap();
                }
            }
            body.append_child(&field).unwrap();
            if tag != "div" {
                field.set_control_value(&value).unwrap();
            }
            field.focus().unwrap();
            if tag != "div" {
                field
                    .set_selection_range(caret, caret, div::SelectionDirection::None)
                    .unwrap();
            } else if !value.is_empty() {
                let node = field.first_child_node().unwrap().unwrap();
                document.selection().collapse(node, caret).unwrap();
            }
            document.dispatch_composition_start().unwrap();
            document
                .dispatch_composition_update(&text(&case["compose"]))
                .unwrap();
            let bitmap = document.render_to_bitmap().unwrap();
            let expected = pixels(picture.as_str().unwrap());
            let own = bitmap.pixels();
            assert_eq!(own.len(), expected.len() * 4, "{name} at {scale}");
            let width = bitmap.width() as usize;
            let darkest = expected.iter().map(|pixel| pixel[0]).min().unwrap();
            // Chromium highlights the text here, in a colour as red as the
            // white around it. So red alone tells how much of a pixel the line
            // covers, and the other two only where it covers all of it.
            let covers = !matches!(name.as_str(), "host-clear" | "host-group" | "host-upright");
            let equal = |own: &[u8], chrome: &[u8; 4]| {
                own[0] == chrome[0] && (!covers || chrome[0] != darkest || own[..3] == chrome[..3])
            };
            let wrong: Vec<usize> = own
                .chunks_exact(4)
                .zip(&expected)
                .enumerate()
                .filter(|(_, (own, expected))| !equal(own, expected))
                .map(|(index, _)| index)
                .collect();
            compared += 1;
            let gap = GAPS.contains(&format!("{name} at {scale}").as_str());
            if gap && wrong.is_empty() {
                different.push(format!("{name} at {scale} is no gap any more"));
            }
            if let Some(first) = wrong.first().filter(|_| !gap) {
                let (x, y) = (first % width, first / width);
                different.push(format!(
                    "{name} at {scale}: {} pixels, first at {x},{y}: {:?}, Chrome {:?}",
                    wrong.len(),
                    &own[first * 4..first * 4 + 3],
                    &expected[*first][..3],
                ));
            }
        }
    }
    assert!(compared > 0);
    assert!(
        different.is_empty(),
        "{} of {compared}:\n{}",
        different.len(),
        different.join("\n")
    );
}
