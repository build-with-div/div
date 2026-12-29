//! What `div skia` and `div doctor` say about the Skia of an app: they may not
//! promise the finished one where Cargo would use another or compile it. The
//! app here has a package in place of the real `skia-bindings`; nothing is
//! compiled or downloaded.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const MANIFEST: &str = r#"[package]
name = "notes"
version = "0.1.0"
edition = "2021"

[workspace]

# In place of divui, which brings it.
[dependencies]
skia-bindings = { path = "skia-bindings" }
"#;

/// As `div` writes it for a finished Skia, with a change of the user's.
const CONFIG: &str = "# Written by `div new`\n[env]\nFORCE_SKIA_BINARIES_DOWNLOAD = '1'\n\
    SKIA_BINARIES_URL = 'file://../../../../../div-skia/0/skia-binaries-{key}.tar.gz'\n\
    SKIA_GN_ARGS = 'skia_pdf_subset_harfbuzz=true skia_use_system_harfbuzz=false'\n";

struct Project(PathBuf);

impl Project {
    fn new(name: &str, config: &str) -> Self {
        let outer = std::env::temp_dir().join(format!("div-skia-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&outer);
        let folder = outer.join("notes");
        for package in [folder.clone(), folder.join("skia-bindings")] {
            fs::create_dir_all(package.join("src")).unwrap();
            fs::write(package.join("src/lib.rs"), "").unwrap();
        }
        fs::write(folder.join("Cargo.toml"), MANIFEST).unwrap();
        fs::write(
            folder.join("skia-bindings/Cargo.toml"),
            "[package]\nname = \"skia-bindings\"\nversion = \"0.94.0\"\nedition = \"2021\"\n",
        )
        .unwrap();
        fs::create_dir_all(folder.join(".cargo")).unwrap();
        fs::write(folder.join(".cargo/config.toml"), config).unwrap();
        // A finished Skia for any system, so that only the app decides.
        let host = Command::new("rustc").arg("-vV").output().unwrap();
        let host = String::from_utf8(host.stdout).unwrap();
        let host = host.lines().find_map(|line| line.strip_prefix("host: "));
        fs::write(
            outer.join("lock"),
            format!(
                r#"{{ "rust_skia": "0", "archives": [{{ "target": "{}", "features": [],
                "url": "https://example.com/skia-binaries-a.tar.gz", "sha256": "{}",
                "gn_args_sha256": "" }}] }}"#,
                host.unwrap(),
                "0".repeat(64)
            ),
        )
        .unwrap();
        Self(folder)
    }

    fn outer(&self) -> &Path {
        self.0.parent().unwrap()
    }

    /// Everything `div` prints for `command` in the app's folder.
    fn div(&self, command: &str, variable: Option<(&str, &str)>) -> String {
        let mut div = Command::new(env!("CARGO_BIN_EXE_div"));
        div.arg(command)
            .current_dir(&self.0)
            .env("DIV_SKIA_LOCK", self.outer().join("lock"))
            .env("CARGO_NET_OFFLINE", "true");
        // Not those of the test's own build.
        for name in [
            "FORCE_SKIA_BUILD",
            "FORCE_SKIA_BINARIES_DOWNLOAD",
            "SKIA_BINARIES_URL",
            "SKIA_GN_ARGS",
            "SKIA_LIBRARY_SEARCH_PATH",
            "SKIA_SOURCE_DIR",
        ] {
            div.env_remove(name);
        }
        let output = div.envs(variable).output().unwrap();
        String::from_utf8_lossy(&output.stdout).into_owned()
            + &String::from_utf8_lossy(&output.stderr)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.outer());
    }
}

#[test]
fn settings_that_win_over_the_apps_file_are_the_reason_for_the_source() {
    let project = Project::new("reason", CONFIG);
    let app_only = project.div("skia", None);
    assert!(
        app_only.contains("of another version of rust-skia"),
        "{app_only}"
    );

    // rust-skia would link what is there, which nobody has checked.
    let mirror = Some(("SKIA_BINARIES_URL", "file:///srv/{key}.tar.gz"));
    let text = project.div("skia", mirror);
    assert!(
        text.contains("the environment sets SKIA_BINARIES_URL"),
        "{text}"
    );

    let around = project.outer().join(".cargo");
    fs::create_dir_all(&around).unwrap();
    fs::write(
        around.join("config.toml"),
        "[env]\nFORCE_SKIA_BUILD = '1'\n",
    )
    .unwrap();
    let text = project.div("skia", None);
    assert!(text.contains("config.toml sets FORCE_SKIA_BUILD"), "{text}");
}

#[test]
fn doctor_says_what_the_app_in_this_folder_gets() {
    let line = |text: &str| {
        let line = text.lines().find(|line| line.contains(" skia "));
        line.unwrap_or_else(|| panic!("no line about Skia in {text}"))
            .to_owned()
    };
    // `div` writes nothing into a file that is the app's own.
    let own = Project::new("own", "[env]\nFORCE_SKIA_BUILD = '1'\n");
    let text = own.div("doctor", None);
    assert!(line(&text).contains("compiled from source: "), "{text}");
    assert!(text.contains(" ninja "), "{text}");

    let own = Project::new("named", &CONFIG.replace("Written by", "Not written by"));
    let text = own.div("doctor", None);
    assert!(line(&text).contains("name a finished one"), "{text}");
    assert!(!text.contains(" ninja "), "{text}");

    // The app needs another Skia than the finished one.
    let other = Project::new("other", CONFIG);
    let resolved = Command::new("cargo")
        .args(["generate-lockfile", "--offline"])
        .current_dir(&other.0)
        .status()
        .unwrap();
    assert!(resolved.success());
    let text = other.div("doctor", None);
    assert!(
        line(&text).contains("of another version of rust-skia"),
        "{text}"
    );
}
