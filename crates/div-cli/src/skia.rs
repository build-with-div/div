//! The Skia build profile apps must use to render like the qualified engine.
//!
//! Div's pixels depend on how Skia is compiled. CI builds it from source
//! with these variables (`.github/workflows/ci.yml`); a test below fails if
//! the two drift apart. Apps get them through `.cargo/config.toml`, so plain
//! `cargo build` produces the same Skia as `div dev` and `div build`.

use std::path::Path;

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
            r#""-DSK_GAMMA_CONTRAST=0.2", "-USK_GAMMA_APPLY_TO_A8", "-fno-strict-aliasing", "#,
            r#""-msse3""#,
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
pub const GN_ARGS: &str = gn_args!(r#", "-O2""#);

/// Windows' Skia options: the same options without `-O2`, plus Chromium's
/// `/clang:-ffp-contract=off` (`build/config/compiler/BUILD.gn` at
/// 147.0.7727.50).
///
/// rust-skia passes no optimization level on Windows, where Skia's release
/// configuration already compiles with `/O2`. rust-skia compiles Skia with
/// clang-cl, which otherwise fuses multiply-adds in Skia's AVX2 code; Skia's
/// own GN turns contraction off for clang on other platforms only. clang on
/// Linux would read the `/clang:` flag as a file name, so it is Windows' alone.
pub const WINDOWS_GN_ARGS: &str = gn_args!(r#", "/clang:-ffp-contract=off""#);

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

/// Other platforms (macOS): the Linux options, without Linux's compilers.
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
pub fn adapt_config(app: &Path, os: &str) -> Result<(), String> {
    let path = app.join(".cargo/config.toml");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text.replace("\r\n", "\n"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
    };
    if text == cargo_config(os) {
        return Ok(());
    }
    // A variable in the environment replaces the one in the file.
    if std::env::var_os("SKIA_GN_ARGS").is_none() {
        require_harfbuzz(&path, &text)?;
    }
    if !text.starts_with(MARKER) {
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

/// Stop before a long build that cannot link: a file from before Div built
/// Skia without ICU sets Skia's options, but not those that bring HarfBuzz.
fn require_harfbuzz(path: &Path, config: &str) -> Result<(), String> {
    // GN allows spaces around `=`, and so does TOML.
    let settings: String = config
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .flat_map(str::split_whitespace)
        .collect();
    let complete = HARFBUZZ_ARGS
        .split(' ')
        .all(|argument| settings.contains(argument));
    if complete || !settings.contains("SKIA_GN_ARGS=") {
        return Ok(());
    }
    Err(format!(
        "in {}, add `{HARFBUZZ_ARGS}` at the start of the value of SKIA_GN_ARGS: without it the app does not link",
        path.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CI: &str = include_str!("../../../.github/workflows/ci.yml");

    /// The `env:` block of a CI job, as `(name, value)` pairs, with folded
    /// (`>-`) values joined by spaces as YAML does.
    fn job_env(job: &str) -> Vec<(String, String)> {
        let start = CI
            .find(&format!("\n  {job}:\n"))
            .unwrap_or_else(|| panic!("CI job {job} not found"));
        let lines: Vec<&str> = CI[start..].lines().skip(2).collect();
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

    fn assert_job_sets(job: &str, expected: &[(&str, &str)]) {
        let env = job_env(job);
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
        assert_job_sets("rust-parity", ENV);
        assert_job_sets("rust-parity", LINUX_ENV);
        assert_job_sets("windows-msvc", ENV);
        assert_job_sets("windows-msvc", WINDOWS_ENV);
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
        assert!(macos.contains(&format!("SKIA_GN_ARGS = '{GN_ARGS}'\n")));
        assert!(!macos.contains("CC = "));
    }

    #[test]
    fn an_older_config_says_what_to_add() {
        let path = Path::new("config.toml");
        for os in ["linux", "windows", "macos"] {
            let config = cargo_config(os);
            assert_eq!(require_harfbuzz(path, &config), Ok(()));
            let old = config.replace(&format!("'{HARFBUZZ_ARGS} "), "'");
            assert_ne!(old, config);
            assert_eq!(
                require_harfbuzz(path, &old).unwrap_err(),
                "in config.toml, add `skia_pdf_subset_harfbuzz=true skia_use_system_harfbuzz=false` \
                 at the start of the value of SKIA_GN_ARGS: without it the app does not link"
            );
            // What the sentence asks for is enough, however it is spaced.
            let mended = old.replace(
                "SKIA_GN_ARGS = '",
                "SKIA_GN_ARGS = 'skia_pdf_subset_harfbuzz = true skia_use_system_harfbuzz = false ",
            );
            assert_eq!(require_harfbuzz(path, &mended), Ok(()));
        }
        // A file that leaves Skia's options to something else.
        for other in ["", "[build]\njobs = 2\n", "[env]\n# SKIA_GN_ARGS = ''\n"] {
            assert_eq!(require_harfbuzz(path, other), Ok(()));
        }
    }

    #[test]
    fn another_systems_generated_config_is_rewritten_and_an_edited_one_kept() {
        let app = std::env::temp_dir().join(format!("div-cli-config-{}", std::process::id()));
        let path = app.join(".cargo/config.toml");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, cargo_config("linux").replace('\n', "\r\n")).unwrap();
        adapt_config(&app, "windows").unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            cargo_config("windows")
        );
        let edited = cargo_config("linux") + "EXTRA = '1'\n";
        std::fs::write(&path, &edited).unwrap();
        adapt_config(&app, "windows").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), edited);
    }
}
