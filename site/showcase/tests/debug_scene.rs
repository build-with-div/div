//! A debug build draws a whole app screen on the stack `build.rs` reserves.
//! Windows reserves 1 MiB by default, which the `app` scene overflows.

use std::process::Command;

#[test]
fn a_debug_build_draws_the_app_scene() {
    let out = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("app-scene");
    let status = Command::new(env!("CARGO_BIN_EXE_div-site-showcase"))
        .arg(&out)
        .arg("app")
        .status()
        .expect("the showcase binary runs");
    assert!(status.success(), "{status}");
    for theme in ["light", "dark"] {
        let png = std::fs::read(out.join(format!("app-{theme}.png"))).expect("a picture");
        assert!(png.starts_with(b"\x89PNG"), "{theme}");
    }
}
