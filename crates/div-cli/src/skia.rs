//! The Skia build profile apps must use to render like the qualified engine.
//!
//! Div's pixels depend on how Skia is compiled. CI builds it from source
//! with these variables (`.github/workflows/ci.yml`); a test below fails if
//! the two drift apart. Apps get them through `.cargo/config.toml`, so plain
//! `cargo build` produces the same Skia as `div dev` and `div build`.

use std::path::{Path, PathBuf};

use crate::skia_route::Skia;

#[cfg(test)]
mod vulkan;

// div-text calls HarfBuzz, which Skia's PDF module brings: rust-skia's own
// switch for HarfBuzz, the feature `textlayout`, would add ICU.
macro_rules! gn_args {
    ($extra:literal) => {
        concat!(
            "skia_pdf_subset_harfbuzz=true skia_use_system_harfbuzz=false ",
            r#"extra_cflags += [ "-DSK_SUPPORT_LEGACY_CONIC_CHOP", "-DSK_USE_VMA", "#,
            r#""-DSK_ENABLE_LEGACY_SHADERCONTEXT", "-USK_ENABLE_AVX512_OPTS", "#,
            r#""-DSK_AVOID_SLOW_RASTER_PIPELINE_BLURS", "-DSK_SUPPORT_LEGACY_ANISOTROPIC_MIPMAP_SCALE", "#,
            r#""-DSK_SUPPORT_LEGACY_RRECT_TRANSFORM", "-DSK_LEGACY_INITWITHPREV_LAYER_SIZING", "#,
            r#""-DSK_USE_FREETYPE_EMBOLDEN", "-DSK_GAMMA_EXPONENT=1.2", "#,
            r#""-DSK_GAMMA_CONTRAST=0.2", "-USK_GAMMA_APPLY_TO_A8", "-fno-strict-aliasing""#,
            $extra,
            r#" ]"#,
        )
    };
}

/// Compile-time Skia options, as in CI's `SKIA_GN_ARGS` on Linux.
///
/// The last flag, `-O2`, is the optimization level Chromium compiles Skia
/// with. Off Windows, rust-skia passes Cargo's `OPT_LEVEL` to the compiler as
/// `-O<level>` after Skia's own `-O3`, so a dev build would compile Skia at
/// `-O0`; this later flag wins in every profile.
pub const GN_ARGS: &str = gn_args!(r#", "-msse3", "-O2""#);

/// Windows' Skia options: the same options without `-O2`, plus Chromium's
/// `/clang:-ffp-contract=off` (`build/config/compiler/BUILD.gn` at
/// 147.0.7727.50).
///
/// rust-skia passes no optimization level on Windows, where Skia's release
/// configuration already compiles with `/O2`. rust-skia compiles Skia with
/// clang-cl, which otherwise fuses multiply-adds in Skia's AVX2 code; Skia's
/// own GN turns contraction off for clang on other platforms only. clang on
/// Linux would read the `/clang:` flag as a file name, so it is Windows' alone.
pub const WINDOWS_GN_ARGS: &str = gn_args!(r#", "-msse3", "/clang:-ffp-contract=off""#);

/// macOS' Skia options: Linux' without `-msse3`, which only x86 compilers
/// know. Their text gamma and contrast do nothing there: `div-geometry` gives
/// text on macOS its own, recorded in Chromium.
pub const MACOS_GN_ARGS: &str = gn_args!(r#", "-O2""#);

mod arm;

/// Variables every platform sets.
pub const ENV: &[(&str, &str)] = &[
    ("FORCE_SKIA_BUILD", "1"),
    ("SKIA_NINJA_COMMAND", "ninja"),
    // Deep layouts need more than libtest's and std's 2 MiB thread stacks.
    ("RUST_MIN_STACK", "4194304"),
];

/// Linux CI compiles Skia with clang rather than the system C compiler.
pub const LINUX_ENV: &[(&str, &str)] = &[
    ("SKIA_GN_ARGS", GN_ARGS),
    ("CC", "clang"),
    ("CXX", "clang++"),
    ("CLANGCC", "clang"),
    ("CLANGCXX", "clang++"),
];

/// Windows CI's Skia options.
pub const WINDOWS_ENV: &[(&str, &str)] = &[("SKIA_GN_ARGS", WINDOWS_GN_ARGS)];

/// The first macOS that apps run on: the first for Apple silicon, as in Rust.
pub const OLDEST_MACOS: &str = "11.0";

/// What tells compilers the first macOS to build for. Without it C++ code is
/// built for the macOS of this machine and calls what earlier ones lack.
const MACOS_TARGET: (&str, &str) = ("MACOSX_DEPLOYMENT_TARGET", OLDEST_MACOS);

/// The macOS workflow's Skia options. Xcode's clang is the default compiler.
pub const MACOS_ENV: &[(&str, &str)] = &[("SKIA_GN_ARGS", MACOS_GN_ARGS), MACOS_TARGET];

/// Other platforms: the Linux options, without Linux's compilers.
const OTHER_ENV: &[(&str, &str)] = &[("SKIA_GN_ARGS", GN_ARGS)];

/// The arguments in `GN_ARGS` that bring HarfBuzz into Skia.
const HARFBUZZ_ARGS: &str = "skia_pdf_subset_harfbuzz=true skia_use_system_harfbuzz=false";

/// How every generated `.cargo/config.toml` starts.
pub const MARKER: &str = "# Written by `div new`";

/// The systems whose files differ.
const SYSTEMS: [&str; 3] = ["linux", "windows", "macos"];

/// `.cargo/config.toml` for an app created on `os` (`std::env::consts::OS`)
/// that compiles Skia from source.
pub fn cargo_config(os: &str) -> String {
    source_config(os, crate::host::architecture())
}

fn source_config(os: &str, arch: &str) -> String {
    let mut config = String::from(MARKER);
    config.push_str(
        ". Div's pixels depend on how Skia is\n\
         # compiled; these match the framework's CI on the system that wrote this\n\
         # file. After moving the project to another system run `div dev` or\n\
         # `div build` once, which rewrites it; plain `cargo build` does not.\n\
         # Variables already set in the environment take precedence.\n\
         [env]\n",
    );
    let platform = arm::profile(os, arch);
    for (name, value) in ENV.iter().chain(platform) {
        // TOML literal strings keep the quotes in GN_ARGS as they are.
        debug_assert!(!value.contains('\''));
        config.push_str(&format!("{name} = '{value}'\n"));
    }
    config
}

/// The same for an app whose Skia rust-skia installs from the archive at
/// `address`. The options stay in the file for a look at what is in the
/// archive; the Linux compilers do not, because then a system without clang
/// would lack them for other crates.
pub fn finished_config(os: &str, address: &str) -> String {
    archive_config(os, crate::host::architecture(), address)
}

fn archive_config(os: &str, arch: &str, address: &str) -> String {
    let mut config = String::from(MARKER);
    config.push_str(
        ". Div's pixels depend on how Skia is\n\
         # compiled. Cargo installs a finished Skia here, which `div` has downloaded\n\
         # to the folder `div-skia` in Cargo's home folder and checked. On another PC\n\
         # run `div skia`, `div dev` or `div build` once: it gets the archive there,\n\
         # or sets this file to compile Skia from source. Plain `cargo` does neither.\n\
         # Variables already set in the environment take precedence.\n\
         [env]\n",
    );
    // Git checkouts need the forced route. With registry bindings that
    // switch asks Git for a revision and skips the packaged binary key.
    if !address.starts_with("file://../../../../div-skia/") {
        config.push_str("FORCE_SKIA_BINARIES_DOWNLOAD = '1'\n");
    }
    for (name, value) in [
        ("SKIA_BINARIES_URL", address),
        ("RUST_MIN_STACK", "4194304"),
        ("SKIA_GN_ARGS", gn_args_on(os, arch)),
    ] {
        debug_assert!(!value.contains('\''));
        config.push_str(&format!("{name} = '{value}'\n"));
    }
    if os == "macos" {
        // For the C code of other crates.
        let (name, value) = MACOS_TARGET;
        config.push_str(&format!("{name} = '{value}'\n"));
    }
    config
}

/// Skia's options for one native build.
pub fn gn_args_on(os: &str, arch: &str) -> &'static str {
    arm::profile(os, arch)[0].1
}

/// Whether `text` is a file as `div` writes it, for any system and archive.
pub fn is_generated(text: &str) -> bool {
    let address = text.lines().find_map(|line| {
        line.strip_prefix("SKIA_BINARIES_URL = '")?
            .strip_suffix('\'')
    });
    SYSTEMS.iter().any(|os| {
        ["x86_64", "aarch64"].iter().any(|arch| match address {
            Some(address) => text == archive_config(os, arch, address),
            None => text == source_config(os, arch),
        })
    })
}

/// The configuration files cargo reads for `app`, the one that wins first:
/// those of the app's folder and the folders around it, then cargo's own.
pub fn configs(app: &Path) -> Vec<(PathBuf, String)> {
    let home = crate::cargo::home();
    app.ancestors()
        .map(|folder| folder.join(".cargo"))
        .chain(home)
        .flat_map(|folder| [folder.join("config"), folder.join("config.toml")])
        .filter_map(|path| {
            let text = std::fs::read_to_string(&path).ok()?;
            Some((path, text))
        })
        .collect()
}

/// Stop a build that cannot link, because Skia's options do not bring
/// HarfBuzz. Only then `skia` is asked how the app uses Skia.
pub fn require_harfbuzz(
    configs: &[(PathBuf, String)],
    environment: Option<&str>,
    skia: impl FnOnce() -> Result<Skia, String>,
) -> Result<(), String> {
    match without_harfbuzz(configs, environment) {
        Some(remedy) if skia()? == Skia::WithoutIcu => {
            Err(format!("{remedy}: without it the app does not link"))
        }
        _ => Ok(()),
    }
}

/// What to do if Skia's options do not bring HarfBuzz. They come from the
/// `environment`, else from the first of the `configs` that has them.
fn without_harfbuzz(configs: &[(PathBuf, String)], environment: Option<&str>) -> Option<String> {
    let place = match environment {
        Some(options) if has_harfbuzz(options) => return None,
        Some(_) => "the environment variable SKIA_GN_ARGS".into(),
        None => match configs.iter().find(|(_, text)| sets_gn_args(text)) {
            Some((_, text)) if has_harfbuzz(text) => return None,
            Some((path, _)) => format!("SKIA_GN_ARGS in {}", path.display()),
            // A file can include others, which this does not follow.
            None if configs
                .iter()
                .any(|(_, text)| settings(text).contains("include=")) =>
            {
                return None;
            }
            None => {
                return Some(format!(
                    "run `div skia --init` if the app has no Cargo config, or set SKIA_GN_ARGS to `{HARFBUZZ_ARGS}`"
                ));
            }
        },
    };
    Some(format!(
        "add `{HARFBUZZ_ARGS}` at the start of the value of {place}"
    ))
}

/// What the lines of `text` that are no comments say, without spaces: GN
/// allows them around `=`, and so does TOML.
pub fn settings(text: &str) -> String {
    text.lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .flat_map(str::split_whitespace)
        .collect()
}

fn sets_gn_args(config: &str) -> bool {
    settings(config).contains("SKIA_GN_ARGS")
}

/// Whether Skia's options, or a file with them, bring HarfBuzz. Those from
/// before Div built Skia without ICU do not.
fn has_harfbuzz(options: &str) -> bool {
    let settings = settings(options);
    HARFBUZZ_ARGS
        .split(' ')
        .all(|argument| settings.contains(argument))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CI: &str = include_str!("../../../.github/workflows/ci.yml");
    const MACOS: &str = include_str!("../../../.github/workflows/macos.yml");

    /// The `env:` block of a workflow's job, as `(name, value)` pairs, with
    /// folded (`>-`) values joined by spaces as YAML does.
    fn job_env(workflow: &str, job: &str) -> Vec<(String, String)> {
        let start = workflow
            .find(&format!("\n  {job}:\n"))
            .unwrap_or_else(|| panic!("CI job {job} not found"));
        let lines: Vec<&str> = workflow[start..].lines().skip(2).collect();
        let env_at = lines
            .iter()
            .position(|line| *line == "    env:")
            .expect("job has an env block");
        let mut env = Vec::new();
        let mut index = env_at + 1;
        while let Some(line) = lines.get(index) {
            if !line.starts_with("      ") {
                break;
            }
            index += 1;
            let entry = line.trim();
            if entry.starts_with('#') {
                continue;
            }
            let (name, value) = entry.split_once(':').expect("env entry");
            let value = value.trim();
            let value = if value == ">-" {
                let mut folded = Vec::new();
                while let Some(next) = lines.get(index) {
                    if !next.starts_with("        ") {
                        break;
                    }
                    folded.push(next.trim());
                    index += 1;
                }
                folded.join(" ")
            } else {
                value.trim_matches('"').to_owned()
            };
            env.push((name.to_owned(), value));
        }
        env
    }

    pub(super) fn assert_job_sets(workflow: &str, job: &str, expected: &[(&str, &str)]) {
        let env = job_env(workflow, job);
        for (name, value) in expected {
            let actual = env
                .iter()
                .find(|(key, _)| key == name)
                .unwrap_or_else(|| panic!("CI job {job} does not set {name}"));
            assert_eq!(actual.1, *value, "{name} differs from CI job {job}");
        }
    }

    #[test]
    fn profile_matches_both_ci_platforms() {
        assert_job_sets(CI, "rust-parity", ENV);
        assert_job_sets(CI, "rust-parity", LINUX_ENV);
        assert_job_sets(CI, "windows-msvc", ENV);
        assert_job_sets(CI, "windows-msvc", WINDOWS_ENV);
    }

    #[test]
    fn profile_matches_the_macos_workflow() {
        assert_job_sets(MACOS, "tests", ENV);
        assert_job_sets(MACOS, "tests", MACOS_ENV);
    }

    #[test]
    fn platforms_differ_only_in_their_last_flag() {
        let shared = GN_ARGS
            .strip_suffix(r#", "-O2" ]"#)
            .expect("the Linux options end with -O2");
        assert!(shared.ends_with(r#""-fno-strict-aliasing", "-msse3""#));
        assert_eq!(
            WINDOWS_GN_ARGS,
            format!(r#"{shared}, "/clang:-ffp-contract=off" ]"#)
        );
        // An ARM compiler has no SSE.
        let any_cpu = shared.strip_suffix(r#", "-msse3""#).unwrap();
        assert_eq!(MACOS_GN_ARGS, format!(r#"{any_cpu}, "-O2" ]"#));
    }

    #[test]
    fn cargo_config_sets_the_profile_as_literal_strings() {
        let windows = source_config("windows", "x86_64");
        assert!(windows.starts_with("# Written by `div new`"));
        assert!(windows.contains(&format!("SKIA_GN_ARGS = '{WINDOWS_GN_ARGS}'\n")));
        assert!(!windows.contains("CC = "));
        let linux = source_config("linux", "x86_64");
        assert!(linux.contains(&format!("SKIA_GN_ARGS = '{GN_ARGS}'\n")));
        assert!(linux.contains("CC = 'clang'\nCXX = 'clang++'\n"));
        let macos = cargo_config("macos");
        assert!(macos.contains(&format!("SKIA_GN_ARGS = '{MACOS_GN_ARGS}'\n")));
        assert!(!macos.contains("CC = "));
    }

    #[test]
    fn an_older_config_says_what_to_add() {
        let configs = |texts: &[&str]| -> Vec<(PathBuf, String)> {
            let named =
                |(index, text): (usize, &&str)| (format!("{index}.toml").into(), text.to_string());
            texts.iter().enumerate().map(named).collect()
        };
        let check = |texts: &[&str], environment| {
            require_harfbuzz(&configs(texts), environment, || Ok(Skia::WithoutIcu))
        };
        let add = |place: &str| {
            Err(format!(
                "add `skia_pdf_subset_harfbuzz=true skia_use_system_harfbuzz=false` at the start of \
                 the value of {place}: without it the app does not link"
            ))
        };
        for os in ["linux", "windows", "macos"] {
            let config = cargo_config(os);
            assert_eq!(check(&[&config], None), Ok(()));
            let old = config.replace(&format!("'{HARFBUZZ_ARGS} "), "'");
            assert_ne!(old, config);
            assert_eq!(check(&[&old], None), add("SKIA_GN_ARGS in 0.toml"));
            // What the message asks for is enough, however it is spaced.
            let mended = old.replace(
                "SKIA_GN_ARGS = '",
                "SKIA_GN_ARGS = 'skia_pdf_subset_harfbuzz = true skia_use_system_harfbuzz = false ",
            );
            assert_eq!(check(&[&mended], None), Ok(()));
            // The first file that sets the options decides.
            assert_eq!(check(&["[build]", &config, &old], None), Ok(()));
            assert_eq!(
                check(&["[build]", &old, &config], None),
                add("SKIA_GN_ARGS in 1.toml")
            );
            // The environment replaces the files.
            assert_eq!(check(&[&old], Some(GN_ARGS)), Ok(()));
            assert_eq!(
                check(&[&config], Some("is_official_build=true")),
                add("the environment variable SKIA_GN_ARGS")
            );
            // An app that needs no options: with an older Div, or without Skia.
            for skia in [Skia::WithIcu, Skia::Unused] {
                assert_eq!(
                    require_harfbuzz(&configs(&[&old]), None, || Ok(skia)),
                    Ok(())
                );
                assert_eq!(require_harfbuzz(&[], None, || Ok(skia)), Ok(()));
            }
        }
        assert_eq!(
            check(&["[env.SKIA_GN_ARGS]\nvalue = ''\n"], None),
            add("SKIA_GN_ARGS in 0.toml")
        );
        // Nothing sets the options.
        for texts in [
            &[][..],
            &["[build]\njobs = 2\n"],
            &["[env]\n# SKIA_GN_ARGS = ''\n"],
        ] {
            assert_eq!(
                check(texts, None).unwrap_err(),
                "run `div skia --init` if the app has no Cargo config, or set SKIA_GN_ARGS to \
                 `skia_pdf_subset_harfbuzz=true skia_use_system_harfbuzz=false`: \
                 without it the app does not link"
            );
        }
        assert_eq!(check(&["include = ['skia.toml']\n"], None), Ok(()));
    }

    /// Someone who clones the repository and runs an example sets nothing.
    #[test]
    fn a_plain_clone_gets_harfbuzz_too() {
        let config = include_str!("../../../.cargo/config.toml");
        assert!(sets_gn_args(config) && has_harfbuzz(config));
    }

    #[test]
    fn the_nearest_config_comes_first() {
        let outer = std::env::temp_dir().join(format!("div-cli-configs-{}", std::process::id()));
        let app = outer.join("app");
        for folder in [&outer, &app] {
            std::fs::create_dir_all(folder.join(".cargo")).unwrap();
        }
        std::fs::write(outer.join(".cargo/config.toml"), "outer").unwrap();
        std::fs::write(app.join(".cargo/config.toml"), "inner").unwrap();
        let texts: Vec<String> = configs(&app).into_iter().map(|(_, text)| text).collect();
        assert_eq!(texts[..2], ["inner", "outer"]);
    }

    #[test]
    fn registry_archives_use_the_packaged_key_instead_of_asking_git() {
        let address = "file://../../../../div-skia/0123/skia-binaries-{key}.tar.gz";
        for os in SYSTEMS {
            let config = finished_config(os, address);
            assert!(config.contains(address));
            assert!(!config.contains("FORCE_SKIA_"));
            assert!(is_generated(&config));
        }
    }

    #[test]
    fn a_file_for_a_finished_skia_names_it_and_no_compiler() {
        let address = "file://../../../../../div-skia/0123/skia-binaries-{key}.tar.gz";
        for os in SYSTEMS {
            let config = finished_config(os, address);
            assert!(config.contains(&format!("SKIA_BINARIES_URL = '{address}'\n")));
            assert!(config.contains("FORCE_SKIA_BINARIES_DOWNLOAD = '1'"));
            assert!(!config.contains("FORCE_SKIA_BUILD") && !config.contains("CC = "));
            assert!(has_harfbuzz(&config));
            assert!(is_generated(&config) && is_generated(&cargo_config(os)));
            for edited in [
                config.clone() + "EXTRA = '1'\n",
                config.replace("[env]\n", "[env]\nFORCE_SKIA_BUILD = '1'\n"),
                cargo_config(os) + "SKIA_BINARIES_URL = 'https://example.com'\n",
            ] {
                assert!(!is_generated(&edited), "{edited}");
            }
        }
        assert_ne!(
            finished_config("linux", address),
            finished_config("windows", address)
        );
    }
}
