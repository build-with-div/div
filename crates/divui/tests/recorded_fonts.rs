//! `support/recorded_fonts.rs`: a test that compares with a recording has the
//! fonts of the recording, whatever the machine or its user has set.
#![cfg(target_os = "linux")]

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::{Document, Element};

/// The width of a text in `family` at 100px.
fn width(document: &Document, family: &str) -> f32 {
    let line = Element::create(document, "div").unwrap();
    line.set_attribute(
        "style",
        &format!("position: absolute; font: 100px {family}"),
    )
    .unwrap();
    line.set_text("Wide, narrow: ill 0123").unwrap();
    document.body().append_child(&line).unwrap();
    line.bounding_rect().unwrap().unwrap().width
}

#[test]
fn the_families_are_the_faces_of_the_recordings() {
    let document = Document::new(4000, 2000).unwrap();
    let width = |family: &str| width(&document, family);
    let [sans, serif, mono] = ["'DejaVu Sans'", "'DejaVu Serif'", "'DejaVu Sans Mono'"].map(width);
    assert!(sans != serif && serif != mono && mono != sans);
    assert_eq!(width("sans-serif"), sans);
    assert_eq!(width("serif"), serif);
    assert_eq!(width("monospace"), mono);
    // Not there, so the next family counts: no other font takes their place.
    for family in ["Arial", "'Liberation Sans'", "'Times New Roman'", "Ubuntu"] {
        assert_eq!(width(&format!("{family}, monospace")), mono, "{family}");
    }
}

#[test]
fn the_settings_of_the_user_do_not_count() {
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "the_families_are_the_faces_of_the_recordings"])
        .env("FONTCONFIG_FILE", "/dev/null")
        .env("FONTCONFIG_SYSROOT", "/nowhere")
        .env("FC_LANG", "ar")
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn a_missing_face_is_named_with_its_package() {
    assert_eq!(recorded_fonts::check(recorded_fonts::RULES), Ok(()));
    let message = recorded_fonts::check(
        "<dir>/usr/nowhere</dir>\n<glob>*</glob>\n  <glob>*/DejaVuSerif.ttf</glob>\n",
    )
    .unwrap_err();
    for part in ["no DejaVuSerif.ttf", "fonts-dejavu-core", "/usr/nowhere"] {
        assert!(message.contains(part), "{message}");
    }
}
