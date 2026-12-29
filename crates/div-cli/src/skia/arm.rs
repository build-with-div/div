//! Native ARM64 builds use the same raster flags except for SSE3.
//! Recognize both architectures when a generated app moves between hosts.

use super::{LINUX_ENV, MACOS_ENV, WINDOWS_ENV};

const WINDOWS: &[(&str, &str)] = &[("SKIA_GN_ARGS", gn_args!(r#", "/clang:-ffp-contract=off""#))];
const LINUX: &[(&str, &str)] = &[
    ("SKIA_GN_ARGS", gn_args!(r#", "-O2""#)),
    ("CC", "clang"),
    ("CXX", "clang++"),
    ("CLANGCC", "clang"),
    ("CLANGCXX", "clang++"),
];

pub(super) fn profile(os: &str, arch: &str) -> &'static [(&'static str, &'static str)] {
    match (os, arch) {
        ("linux", "aarch64") => LINUX,
        ("windows", "aarch64") => WINDOWS,
        ("linux", _) => LINUX_ENV,
        ("windows", _) => WINDOWS_ENV,
        ("macos", _) => MACOS_ENV,
        _ => super::OTHER_ENV,
    }
}

#[test]
fn both_source_profiles_travel_with_an_app() {
    for os in ["linux", "windows"] {
        let x64 = super::source_config(os, "x86_64");
        let arm = super::source_config(os, "aarch64");
        assert!(x64.contains("-msse3"));
        assert_eq!(arm, x64.replace(r#""-msse3", "#, ""));
        assert!(super::is_generated(&arm) && super::is_generated(&x64));
        assert!(!super::is_generated(&(arm + "CUSTOM = '1'\n")));
        for arch in ["x86_64", "aarch64"] {
            assert!(super::is_generated(&super::archive_config(
                os,
                arch,
                "file://skia"
            )));
        }
    }
}

#[test]
fn workflow_matches_generated_options() {
    let workflow = include_str!("../../../../.github/workflows/arm.yml");
    for (os, target, flag) in [
        ("linux", "aarch64-unknown-linux-gnu", "-O2"),
        (
            "windows",
            "aarch64-pc-windows-msvc",
            "/clang:-ffp-contract=off",
        ),
    ] {
        assert!(workflow.contains(&format!("host: {target}\n            flag: {flag}")));
        let job = workflow.replace("${{ matrix.flag }}", flag);
        super::tests::assert_job_sets(&job, "tests", super::ENV);
        super::tests::assert_job_sets(&job, "tests", &profile(os, "aarch64")[..1]);
    }
}
