//! Older compilers reject a constant that refers to a static LazyLock
//! through a slice (E0080). Check the actual compiler, including backports.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(div_const_preset)");
    let probe = r#"
        use std::sync::LazyLock;
        static SHEET: LazyLock<u8> = LazyLock::new(|| 0);
        static BASE: [&LazyLock<u8>; 1] = [&SHEET];
        const PRESET: &[&LazyLock<u8>] = &BASE;
    "#;
    if autocfg::new().probe_raw(probe).is_ok() {
        println!("cargo:rustc-cfg=div_const_preset");
    }
}
