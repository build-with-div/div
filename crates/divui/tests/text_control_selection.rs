//! The selection in a text field is painted in the colors of its
//! `::selection` rules, against pinned Chromium.
//!
//! `tools/qualification/capture_text_control_selection_oracle.py` recorded a
//! focused field under each set of rules. The text is in the bundled Ahem font
//! at 20px; its letters are squares, and the selected space shows the highlight.

use div::prelude::*;
use div::{
    EngineOptions, FontFaceDescriptor, RasterConfiguration, SelectionDirection, StyleSheet,
    ViewportMetrics,
};
use serde_json::Value;

const ORACLE: &str = if cfg!(target_os = "macos") {
    include_str!("../../../tests/fidelity/fixtures/text-control-selection-v1/chromium-macos.json")
} else {
    include_str!("../../../tests/fidelity/fixtures/text-control-selection-v1/chromium-linux.json")
};

div::stylesheet!(none {});
div::stylesheet!(both {
    #field::selection { background-color: rgb(255,0,0); color: rgb(0,0,255) }
});
div::stylesheet!(translucent {
    #field::selection { background-color: rgba(255,0,0,.5); color: rgb(0,0,255) }
});
div::stylesheet!(background { #field::selection { background-color: rgb(0,160,0) } });
div::stylesheet!(color { #field::selection { color: rgb(0,0,255) } });
div::stylesheet!(transparent { #field::selection { background-color: transparent } });
div::stylesheet!(empty { #field::selection { } });
div::stylesheet!(around {
    #around::selection { background-color: rgb(255,0,0); color: rgb(0,0,255) }
});
div::stylesheet!(around_and_field {
    #around::selection { background-color: rgb(255,0,0); color: rgb(0,0,255) }
    #field::selection { color: rgb(0,160,0) }
});
div::stylesheet!(everything {
    ::selection { background-color: rgb(255,0,0); color: rgb(0,0,255) }
});
div::stylesheet!(own_color {
    #field { color: rgb(160,0,160) }
    #field::selection { background-color: rgb(0,160,0) }
});
div::stylesheet!(current_color {
    #field { color: rgb(160,0,160) }
    #field::selection { background-color: currentcolor; color: rgb(0,0,255) }
});
div::stylesheet!(faded {
    #field { opacity: .5 }
    #field::selection { background-color: rgb(255,0,0); color: rgb(0,0,255) }
});
div::stylesheet!(faded_none { #field { opacity: .5 } });

fn sheet(rule: &str) -> &'static StyleSheet {
    match rule {
        "none" => &none::SHEET,
        "both" => &both::SHEET,
        "translucent" => &translucent::SHEET,
        "background" => &background::SHEET,
        "color" => &color::SHEET,
        "transparent" => &transparent::SHEET,
        "empty" => &empty::SHEET,
        "around" => &around::SHEET,
        "around-and-field" => &around_and_field::SHEET,
        "everything" => &everything::SHEET,
        "own-color" => &own_color::SHEET,
        "current-color" => &current_color::SHEET,
        "faded" => &faded::SHEET,
        "faded-none" => &faded_none::SHEET,
        other => panic!("no sheet for {other}"),
    }
}

/// The page of the capture. The rest of a field's style is inline, so that
/// the sheets hold only what each case adds.
fn page(oracle: &Value, field: &str) -> (Document, Element) {
    let size = |index: usize| oracle["viewport"][index].as_f64().unwrap();
    let viewport = ViewportMetrics::from_logical_size(size(0), size(1), 1.0).unwrap();
    let document = Document::with_options(
        viewport,
        EngineOptions {
            raster_configuration: if cfg!(target_os = "macos") {
                RasterConfiguration::macos_grayscale()
            } else {
                RasterConfiguration::default()
            },
        },
    )
    .unwrap();
    let ahem = include_bytes!("../../div-text/fonts/Ahem.ttf").as_slice();
    document
        .register_font_face(
            std::sync::Arc::<[u8]>::from(ahem),
            FontFaceDescriptor::new("Ahem"),
        )
        .unwrap();
    let around = Element::create(&document, "div").unwrap();
    around.set_id("around").unwrap();
    let element = Element::create(&document, field).unwrap();
    element.set_id("field").unwrap();
    document
        .body()
        .set_attribute("style", "margin: 0; background-color: rgb(255,255,255)")
        .unwrap();
    element
        .set_attribute(
            "style",
            "display: block; box-sizing: border-box; margin: 0; border: 0; padding: 10px; \
             width: 200px; height: 40px; font: 20px/20px Ahem; background-color: rgb(255,255,0); \
             outline: none; border-radius: 0; resize: none; overflow: hidden",
        )
        .unwrap();
    around.append_child(&element).unwrap();
    document.body().append_child(&around).unwrap();
    (document, element)
}

fn pixel(bitmap: &div::Bitmap, x: u64, y: u64) -> String {
    let at = y as usize * bitmap.stride() + x as usize * 4;
    let own = &bitmap.pixels()[at..at + 3];
    format!("#{:02x}{:02x}{:02x}", own[0], own[1], own[2])
}

#[test]
fn a_fields_selection_is_painted_in_the_colors_of_its_rules() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let mut differences = Vec::new();
    let mut compared = 0;
    for (name, case) in oracle["cases"].as_object().unwrap() {
        let (field, rule) = name.split_once('-').unwrap();
        let (document, element) = page(&oracle, field);
        document.adopt_stylesheet(sheet(rule)).unwrap();
        element.set_control_value("XX XXX").unwrap();
        element.focus().unwrap();
        // The rules' first frame has a caret, so the selection repaints.
        document.render_to_bitmap().unwrap();
        element
            .set_selection_range(1, 4, SelectionDirection::Forward)
            .unwrap();
        let bitmap = document.render_to_bitmap().unwrap();
        for row in case["rows"].as_array().unwrap() {
            let middle = (row[0].as_u64().unwrap() + row[1].as_u64().unwrap()) / 2;
            for run in row[2].as_array().unwrap() {
                let (x, width) = (run[0].as_u64().unwrap(), run[1].as_u64().unwrap());
                // Narrower runs are the smoothed edges of the letters.
                if width < 3 {
                    continue;
                }
                for x in [x + 1, x + width - 2] {
                    compared += 1;
                    let own = pixel(&bitmap, x, middle);
                    if run[2] != own.as_str() {
                        differences.push(format!("{name} at {x},{middle}: {own}, not {}", run[2]));
                    }
                }
            }
        }
    }
    assert!(compared > 28 * 16, "{compared}");
    assert!(
        differences.is_empty(),
        "{} of {compared} differ\n{}",
        differences.len(),
        differences.join("\n")
    );
}

/// The colors change with the rules that apply, while the selection stays.
#[test]
fn a_changed_rule_repaints_the_selection() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let (document, element) = page(&oracle, "input");
    element.set_control_value("XX XXX").unwrap();
    element.focus().unwrap();
    element
        .set_selection_range(1, 4, SelectionDirection::Forward)
        .unwrap();
    // The selected space.
    let shown = || pixel(&document.render_to_bitmap().unwrap(), 60, 20);
    let highlight = if cfg!(target_os = "macos") {
        "#b3d798"
    } else {
        "#33679e"
    };
    assert_eq!(shown(), highlight);
    document.adopt_stylesheet(&both::SHEET).unwrap();
    assert_eq!(shown(), "#ff0000");
    element
        .set_selection_range(1, 1, SelectionDirection::Forward)
        .unwrap();
    assert_eq!(shown(), "#ffff00");
}
