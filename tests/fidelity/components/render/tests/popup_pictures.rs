//! Check the renderer commands used by the two picture comparisons.
use std::{fs, path::Path, process::Command};

fn run(args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_div-components-render"))
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn the_static_picture_keeps_each_open_panel() {
    let ids = run(&["list-popups"]);
    let mut seen = 0;
    for id in ids.lines().filter(|id| id.ends_with("-open-light")) {
        let geometry = run(&["geometry", id]);
        let page: serde_json::Value = serde_json::from_str(&geometry).unwrap();
        let slot = format!(
            "{}-content",
            id.trim_start_matches("popup-")
                .trim_end_matches("-open-light")
        );
        assert!(
            page["boxes"].as_array().unwrap().iter().any(|entry| {
                entry["slot"] == slot
                    && entry["rect"][2].as_f64().is_some_and(|w| w > 0.0)
                    && entry["rect"][3].as_f64().is_some_and(|h| h > 0.0)
            }),
            "{id} has no visible {slot}"
        );
        seen += 1;
    }
    assert_eq!(seen, 10);
}

#[test]
fn static_dialog_and_focused_state_picture_are_distinct() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = root
        .join("../../../../out")
        .join(format!("popup-pictures-{}", std::process::id()));
    fs::create_dir_all(&out).unwrap();
    let picture = out.join("static.png");
    run(&[
        "render",
        "popup-dialog-open-light",
        picture.to_str().unwrap(),
    ]);
    run(&[
        "states",
        root.join("../states.json").to_str().unwrap(),
        out.to_str().unwrap(),
        "--only",
        "popup-dialog-open-focus-visible-save",
    ]);
    // The state suite explicitly focuses Cancel at rest and then Save.
    let cancel = fs::read(out.join("rest/popup/popup-dialog-open-light.png")).unwrap();
    let save = fs::read(out.join("popup-dialog-open-focus-visible-save-light.png")).unwrap();
    let unfocused = fs::read(picture).unwrap();
    assert!(unfocused != cancel && unfocused != save && cancel != save);
}
