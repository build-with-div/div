//! The Skia build profile apps must use to render like the qualified engine.
//!
//! Div's pixels depend on how Skia is compiled. CI builds it from source
//! with these variables (`.github/workflows/ci.yml`); a test below fails if
//! the two drift apart. Apps get them through `.cargo/config.toml`, so plain
//! `cargo build` produces the same Skia as `div dev` and `div build`.

use std::path::{Path, PathBuf};

use serde_json::Value;

// div-text calls HarfBuzz, which Skia's PDF module brings: rust-skia's own
// switch for HarfBuzz, the feature `textlayout`, would add ICU.
macro_rules! gn_args {
    ($extra:literal) => {
        concat!(
            "skia_pdf_subset_harfbuzz=true skia_use_system_harfbuzz=false ",
            r#"extra_cflags += [ "-DSK_SUPPORT_LEGACY_CONIC_CHOP", "#,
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
/// know. The text gamma and contrast in them are Linux' too; those of
/// Chromium on macOS are not recorded yet (`docs/macos.md`).
pub const MACOS_GN_ARGS: &str = gn_args!(r#", "-O2""#);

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

/// The macOS workflow's Skia options. Xcode's clang is the default compiler.
pub const MACOS_ENV: &[(&str, &str)] = &[("SKIA_GN_ARGS", MACOS_GN_ARGS)];

/// Other platforms: the Linux options, without Linux's compilers.
const OTHER_ENV: &[(&str, &str)] = &[("SKIA_GN_ARGS", GN_ARGS)];

/// The arguments in `GN_ARGS` that bring HarfBuzz into Skia.
const HARFBUZZ_ARGS: &str = "skia_pdf_subset_harfbuzz=true skia_use_system_harfbuzz=false";

/// How every generated `.cargo/config.toml` starts.
const MARKER: &str = "# Written by `div new`";

/// `.cargo/config.toml` for an app created on `os` (`std::env::consts::OS`).
pub fn cargo_config(os: &str) -> String {
    let mut config = String::from(MARKER);
    config.push_str(
        ". Div's pixels depend on how Skia is\n\
         # compiled; these match the framework's CI on the system that wrote this\n\
         # file. After moving the project to another system run `div dev` or\n\
         # `div build` once, which rewrites it; plain `cargo build` does not.\n\
         # Variables already set in the environment take precedence.\n\
         [env]\n",
    );
    let platform = match os {
        "linux" => LINUX_ENV,
        "windows" => WINDOWS_ENV,
        "macos" => MACOS_ENV,
        _ => OTHER_ENV,
    };
    for (name, value) in ENV.iter().chain(platform) {
        // TOML literal strings keep the quotes in GN_ARGS as they are.
        debug_assert!(!value.contains('\''));
        config.push_str(&format!("{name} = '{value}'\n"));
    }
    config
}

/// Make a generated `.cargo/config.toml` fit this system before `div dev`
/// or `div build` compiles. Cargo's `[env]` has no per-system form, so a
/// project created on another system carries that system's flags. Only a
/// file still exactly as `div new` wrote it is replaced; an edited one is
/// left alone, with a warning.
///
/// Before that, it stops a build that cannot link, because Skia's options do
/// not bring HarfBuzz. Only then `skia` is asked how the app uses Skia, see
/// [`used_by`].
pub fn adapt_config(
    app: &Path,
    os: &str,
    skia: impl FnOnce() -> Result<Skia, String>,
) -> Result<(), String> {
    // A finished Skia from elsewhere was not built with these options.
    let finished = ["FORCE_SKIA_BINARIES_DOWNLOAD", "SKIA_LIBRARY_SEARCH_PATH"]
        .iter()
        .any(|name| std::env::var_os(name).is_some());
    let environment = std::env::var_os("SKIA_GN_ARGS");
    let environment = environment.as_ref().map(|value| value.to_string_lossy());
    if !finished {
        require_harfbuzz(&configs(app), environment.as_deref(), skia)?;
    }
    let path = app.join(".cargo/config.toml");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text.replace("\r\n", "\n"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
    };
    if !text.starts_with(MARKER) || text == cargo_config(os) {
        return Ok(());
    }
    if ["linux", "windows", "macos"]
        .iter()
        .any(|other| text == cargo_config(other))
    {
        std::fs::write(&path, cargo_config(os))
            .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
        println!(
            "div: rewrote {} with this system's Skia flags",
            path.display()
        );
    } else {
        eprintln!(
            "div: {} was edited; check its Skia flags fit this system",
            path.display()
        );
    }
    Ok(())
}

/// The configuration files cargo reads for `app`, the one that wins first:
/// those of the app's folder and the folders around it, then cargo's own.
fn configs(app: &Path) -> Vec<(PathBuf, String)> {
    let home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            let user = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
            Some(PathBuf::from(std::env::var_os(user)?).join(".cargo"))
        });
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

fn require_harfbuzz(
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
                    "copy .cargo/config.toml from a project of `div new`, or set SKIA_GN_ARGS to `{HARFBUZZ_ARGS}`"
                ));
            }
        },
    };
    Some(format!(
        "add `{HARFBUZZ_ARGS}` at the start of the value of {place}"
    ))
}

/// How an app uses Skia.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Skia {
    Unused,
    /// As in versions of Div from before Skia was built without ICU. The
    /// feature `textlayout` brings ICU, and HarfBuzz without further options.
    WithIcu,
    WithoutIcu,
}

/// How the app at `manifest` uses Skia, by its resolved dependencies.
pub fn used_by(manifest: &Path, locked: bool) -> Result<Skia, String> {
    let arguments: &[&str] = if locked { &["--locked"] } else { &[] };
    Ok(used_in(&crate::cargo::metadata(manifest, arguments)?))
}

fn used_in(metadata: &Value) -> Skia {
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let packages = list(&metadata["packages"]);
    let nodes = list(&metadata["resolve"]["nodes"]);
    let Some(node) = packages
        .iter()
        .filter(|package| package["name"] == "skia-bindings")
        .find_map(|package| nodes.iter().find(|node| node["id"] == package["id"]))
    else {
        return Skia::Unused;
    };
    if list(&node["features"])
        .iter()
        .any(|feature| feature == "textlayout")
    {
        Skia::WithIcu
    } else {
        Skia::WithoutIcu
    }
}

/// What the lines of `text` that are no comments say, without spaces: GN
/// allows them around `=`, and so does TOML.
fn settings(text: &str) -> String {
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

    fn assert_job_sets(workflow: &str, job: &str, expected: &[(&str, &str)]) {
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
        assert_job_sets(MACOS, "headless", ENV);
        assert_job_sets(MACOS, "headless", MACOS_ENV);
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
        let windows = cargo_config("windows");
        assert!(windows.starts_with("# Written by `div new`"));
        assert!(windows.contains(&format!("SKIA_GN_ARGS = '{WINDOWS_GN_ARGS}'\n")));
        assert!(!windows.contains("CC = "));
        let linux = cargo_config("linux");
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
                "copy .cargo/config.toml from a project of `div new`, or set SKIA_GN_ARGS to \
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
    fn skias_features_say_whether_it_has_icu() {
        let metadata = |features: &[&str]| {
            serde_json::json!({
                "packages": [{ "name": "skia-bindings", "id": "skia" }, { "name": "app", "id": "app" }],
                "resolve": { "nodes": [
                    { "id": "app", "features": ["textlayout"] },
                    { "id": "skia", "features": features },
                ] },
            })
        };
        assert_eq!(used_in(&metadata(&["pdf", "textlayout"])), Skia::WithIcu);
        assert_eq!(used_in(&metadata(&["pdf"])), Skia::WithoutIcu);
        let other = serde_json::json!({
            "packages": [{ "name": "app", "id": "app" }],
            "resolve": { "nodes": [{ "id": "app", "features": [] }] },
        });
        assert_eq!(used_in(&other), Skia::Unused);
    }

    #[test]
    fn another_systems_generated_config_is_rewritten_and_an_edited_one_kept() {
        let app = std::env::temp_dir().join(format!("div-cli-config-{}", std::process::id()));
        let path = app.join(".cargo/config.toml");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, cargo_config("linux").replace('\n', "\r\n")).unwrap();
        adapt_config(&app, "windows", || Ok(Skia::Unused)).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            cargo_config("windows")
        );
        let edited = cargo_config("linux") + "EXTRA = '1'\n";
        std::fs::write(&path, &edited).unwrap();
        adapt_config(&app, "windows", || Ok(Skia::Unused)).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), edited);
    }
}
