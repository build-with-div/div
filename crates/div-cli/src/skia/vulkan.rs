//! Ganesh creates its Vulkan memory allocator only in a Skia compiled with
//! this flag.

use super::{cargo_config, settings};

const FLAG: &str = r#""-DSK_USE_VMA", "#;

#[test]
fn clone_and_generated_apps_enable_the_ganesh_allocator() {
    let workspace = include_str!("../../../../.cargo/config.toml");
    assert!(settings(workspace).contains(r#"extra_cflags_cc=["-DSK_USE_VMA"]"#));
    for os in ["linux", "windows"] {
        let profile = cargo_config(os);
        assert!(profile.contains(FLAG), "{os}");
        assert!(!profile.contains("-USK_USE_VMA"));
    }
}
