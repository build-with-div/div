//! The accent colour, the highlight colour and the caret's time that a Mac's
//! user chose, compared with Chrome for Testing 147 on a Mac.
//!
//! macOS reads a setting from a program's arguments before the user's own, so
//! the test starts itself once for each setting, with the arguments that
//! Chrome had. `tools/qualification/capture_mac_accent_oracle.py` made the
//! recording. A Mac with another major version compares nothing and says so.
//! Without the feature `macos` on a Mac the test does nothing.

#[cfg(all(feature = "macos", target_os = "macos"))]
mod check {
    use div::prelude::*;
    use div::{App, LogicalSize, MouseButton, PointerInput, PointerInputKind};
    use serde_json::{json, Value};
    use std::path::{Path, PathBuf};
    use std::process::Command;

    /// The argument with which the test draws, before the setting's own.
    pub const DRAW: &str = "--draw";

    /// The elements of the recorder's page.
    fn page(document: &Document, scheme: &str) {
        let body = document.body();
        body.set_attribute(
            "style",
            &format!("margin:0;color-scheme:{scheme};background:Canvas"),
        )
        .unwrap();
        let add = |parent: &Element, tag: &str, attributes: &[(&str, &str)], own: &str| {
            let element = Element::create(document, tag).unwrap();
            for (name, value) in attributes {
                element.set_attribute(name, value).unwrap();
            }
            let all = "position:absolute;box-sizing:border-box;margin:0;left:10px;\
                       width:100px;height:20px";
            element
                .set_attribute("style", &format!("{all};{own}"))
                .unwrap();
            parent.append_child(&element).unwrap();
            element
        };
        let check = [("type", "checkbox"), ("checked", "")];
        add(&body, "input", &check, "top:10px;width:20px");
        let radio = [("type", "radio"), ("checked", "")];
        add(&body, "input", &radio, "top:10px;left:60px;width:20px");
        add(
            &body,
            "input",
            &[("type", "range"), ("value", "50")],
            "top:40px",
        );
        add(&body, "progress", &[("value", "0.5")], "top:70px");
        add(
            &body,
            "input",
            &[("id", "field")],
            "top:100px;outline-offset:4px",
        );
        let text = Element::create(document, "div").unwrap();
        text.set_attribute("id", "text").unwrap();
        body.append_child(&text).unwrap();
        for (index, color) in ["#fff", "#000", "#808080", "#c04000"].iter().enumerate() {
            let own = format!(
                "font:20px/20px Helvetica;color:transparent;top:{}px;background:{color}",
                140 + 30 * index
            );
            add(&text, "p", &[], &own)
                .append_text_node("MMMMM")
                .unwrap();
        }
    }

    fn pixels<const N: usize>(document: &Document, points: [(usize, usize); N]) -> Value {
        document.update_all().unwrap();
        let bitmap = document.render_to_bitmap().unwrap();
        let (width, pixels) = (bitmap.width() as usize, bitmap.pixels());
        json!(points
            .map(|(x, y)| {
                let at = (y * width + x) * 4;
                [pixels[at], pixels[at + 1], pixels[at + 2]]
            })
            .to_vec())
    }

    /// What the recorder measures, of Div's drawing with this process's
    /// settings.
    pub fn draw(scheme: &str) {
        let app = App::builder()
            .size(LogicalSize::new(300.0, 300.0))
            .style_preset(div::StylePreset::BROWSER)
            .build()
            .unwrap();
        let document = app.document();
        // The user's own appearance is not what is compared.
        document.set_color_scheme(div::ColorScheme::Light).unwrap();
        page(document, scheme);
        document.update_all().unwrap();
        let by_id = |id: &str| document.element_by_id(id).unwrap().unwrap();
        let mouse = |kind, x| {
            let input = PointerInput::mouse(kind, x, 20.0);
            document
                .dispatch_pointer_input(input.with_button(MouseButton::Main))
                .unwrap();
        };
        const CHECK: [(usize, usize); 2] = [(13, 15), (14, 21)];
        let rest = pixels(document, CHECK);
        let radio = pixels(document, [(70, 20), (63, 20)]);
        let slider = pixels(document, [(30, 50), (95, 50)]);
        let progress = pixels(document, [(30, 80), (95, 80)]);
        let selection = document.selection();
        selection.select_all_children(&by_id("text")).unwrap();
        let selected = pixels(document, [(60, 143), (60, 173), (60, 203), (60, 233)]);
        selection.clear().unwrap();
        by_id("field").focus().unwrap();
        let ring = pixels(document, [(50, 96)])[0].clone();
        by_id("field").blur().unwrap();
        mouse(PointerInputKind::Move, 20.0);
        let hovered = pixels(document, CHECK);
        mouse(PointerInputKind::Down, 20.0);
        let pressed = pixels(document, CHECK);
        let body = document.body();
        let system: Vec<String> = ["Highlight", "SelectedItem", "SelectedItemText"]
            .iter()
            .map(|name| {
                body.set_attribute("style", &format!("color:{name};color-scheme:{scheme}"))
                    .unwrap();
                document.update_all().unwrap();
                let color = body.computed_style().unwrap().color;
                let [r, g, b] = [color.r, color.g, color.b].map(|one| (one * 255.0).round());
                match (color.a * 10.0).round() / 10.0 {
                    1.0 => format!("rgb({r}, {g}, {b})"),
                    alpha => format!("rgba({r}, {g}, {b}, {alpha})"),
                }
            })
            .collect();
        println!(
            "{}",
            json!({
                "system": system,
                "check": [rest, hovered, pressed],
                "radio": radio,
                "slider": slider,
                "progress": progress,
                "selected": selected,
                "ring": ring,
            })
        );
    }

    fn fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fidelity/fixtures/mac-accent-v1/chromium.json")
    }

    fn same_macos(recorded: &str) -> bool {
        let version = Command::new("/usr/bin/sw_vers")
            .arg("-productVersion")
            .output()
            .unwrap();
        let here = String::from_utf8(version.stdout).unwrap();
        here.split('.').next() == recorded.split('.').next()
    }

    pub fn run() {
        let record: Value = serde_json::from_slice(&std::fs::read(fixture()).unwrap()).unwrap();
        let recorded = record["recorded"]["macos"].as_str().unwrap();
        if !same_macos(recorded) {
            println!("mac_accent_oracle: recorded on macOS {recorded}; nothing is compared here");
            return;
        }
        let output = |scheme: &str, arguments: &Value| {
            let own = arguments
                .as_array()
                .unwrap()
                .iter()
                .map(|one| one.as_str().unwrap());
            let output = Command::new(std::env::current_exe().unwrap())
                .args([DRAW, scheme])
                .args(own)
                .output()
                .unwrap();
            let errors = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{scheme} {arguments}: {errors}");
            serde_json::from_slice::<Value>(&output.stdout).unwrap()
        };
        let mut wrong = Vec::new();
        for (setting, expected) in record["settings"].as_object().unwrap() {
            for scheme in ["light", "dark"] {
                let found = output(scheme, &expected["arguments"]);
                for (part, expected) in expected[scheme].as_object().unwrap() {
                    if found[part] != *expected {
                        wrong.push(format!(
                            "{setting}, {scheme}, {part}: {} instead of {expected}",
                            found[part]
                        ));
                    }
                }
            }
        }
        for caret in record["carets"].as_array().unwrap() {
            let found = output("caret", &caret["arguments"]);
            if found != caret["milliseconds"] {
                wrong.push(format!("the caret: {found} instead of {caret}"));
            }
        }
        assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
        println!("mac_accent_oracle: ok");
    }
}

#[cfg(all(feature = "macos", target_os = "macos"))]
fn main() {
    let arguments: Vec<String> = std::env::args().collect();
    match arguments.get(1).map(String::as_str) {
        Some(check::DRAW) if arguments[2] == "caret" => {
            let interval = div_platform::caret_blink_interval();
            println!("{}", interval.unwrap_or_default().as_millis());
        }
        Some(check::DRAW) => check::draw(&arguments[2]),
        _ => check::run(),
    }
}

#[cfg(not(all(feature = "macos", target_os = "macos")))]
fn main() {}
