//! Project templates embedded in the binary, and the parts of a generated
//! `Cargo.toml` that come from the framework's own workspace.

use std::path::Path;

/// One file of a template: its path in the new project and its text, with
/// `{{placeholder}}`s.
pub struct TemplateFile {
    pub path: &'static str,
    pub text: &'static str,
}

pub struct Template {
    pub name: &'static str,
    pub description: &'static str,
    /// Extra lines for the steps `new` prints after creating the project.
    pub next_steps: &'static str,
    pub files: &'static [TemplateFile],
}

macro_rules! template_file {
    ($template:literal, $path:literal, $source:literal) => {
        TemplateFile {
            path: $path,
            text: include_str!(concat!("../templates/", $template, "/", $source)),
        }
    };
}

/// The command that records the snapshots of a project's UI tests, for POSIX
/// shells and for PowerShell and cmd, which do not know `NAME=value command`.
/// In both the variable is gone when the command ends.
macro_rules! record_snapshots {
    (posix) => {
        "DIV_UPDATE_SNAPSHOTS=1 cargo test"
    };
    (windows) => {
        r#"cmd /c "set DIV_UPDATE_SNAPSHOTS=1&& cargo test""#
    };
}

/// The step `new` prints for templates whose UI tests compare snapshots.
const SNAPSHOT_STEPS: &str = if cfg!(windows) {
    WINDOWS_SNAPSHOT_STEPS
} else {
    POSIX_SNAPSHOT_STEPS
};
const POSIX_SNAPSHOT_STEPS: &str = concat!(
    "Record the UI test's first snapshots, look at them and commit them:\n  ",
    record_snapshots!(posix)
);
/// Git Bash would read the `/c` of the first command as a path.
const WINDOWS_SNAPSHOT_STEPS: &str = concat!(
    "Record the UI test's first snapshots, look at them and commit them:\n  ",
    record_snapshots!(windows),
    "\nIn Git Bash:\n  ",
    record_snapshots!(posix)
);

pub const TEMPLATES: &[Template] = &[
    Template {
        name: "minimal",
        description: "One window with a reactive counter",
        next_steps: "",
        files: &[
            template_file!("minimal", "Cargo.toml", "Cargo.toml.tmpl"),
            template_file!("minimal", ".gitignore", "gitignore.tmpl"),
            template_file!("minimal", "build.rs", "build.rs.tmpl"),
            template_file!("minimal", "src/main.rs", "src/main.rs.tmpl"),
        ],
    },
    Template {
        name: "shadcn",
        description: "shadcn/ui components, light and dark, and UI tests",
        next_steps: SNAPSHOT_STEPS,
        files: &[
            template_file!("shadcn", "Cargo.toml", "Cargo.toml.tmpl"),
            template_file!("shadcn", "build.rs", "build.rs.tmpl"),
            template_file!("shadcn", ".gitignore", "gitignore.tmpl"),
            template_file!("shadcn", "src/main.rs", "src/main.rs.tmpl"),
            template_file!("shadcn", "src/lib.rs", "src/lib.rs.tmpl"),
            template_file!("shadcn", "src/app.rs", "src/app.rs.tmpl"),
            template_file!("shadcn", "src/app.css", "src/app.css"),
            template_file!("shadcn", "tests/ui.rs", "tests/ui.rs.tmpl"),
        ],
    },
    Template {
        name: "default",
        description: "A menu bar, file dialog, HTTP request and headless UI tests",
        next_steps: SNAPSHOT_STEPS,
        files: &[
            template_file!("default", "Cargo.toml", "Cargo.toml.tmpl"),
            template_file!("default", ".gitignore", "gitignore.tmpl"),
            template_file!("default", "build.rs", "build.rs.tmpl"),
            template_file!("default", "assets/README.md", "assets/README.md"),
            template_file!("default", "src/main.rs", "src/main.rs.tmpl"),
            template_file!("default", "src/lib.rs", "src/lib.rs.tmpl"),
            template_file!("default", "src/app.rs", "src/app.rs.tmpl"),
            template_file!("default", "src/app.css", "src/app.css"),
            template_file!("default", "src/menu.rs", "src/menu.rs.tmpl"),
            template_file!("default", "tests/ui.rs", "tests/ui.rs.tmpl"),
        ],
    },
];

pub fn find(name: &str) -> Result<&'static Template, String> {
    TEMPLATES
        .iter()
        .find(|template| template.name == name)
        .ok_or_else(|| {
            let known: Vec<_> = TEMPLATES
                .iter()
                .map(|template| format!("{} ({})", template.name, template.description))
                .collect();
            format!("unknown template `{name}`; available: {}", known.join(", "))
        })
}

/// Replace each `{{key}}` with its value. Every placeholder in the text must
/// have a value, so a template typo fails instead of reaching an app.
pub fn render(text: &str, values: &[(&str, &str)]) -> Result<String, String> {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        output.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let end = after.find("}}").ok_or("unterminated `{{` in template")?;
        let key = &after[..end];
        let value = values
            .iter()
            .find(|(name, _)| *name == key)
            .ok_or_else(|| format!("template placeholder `{{{{{key}}}}}` has no value"))?;
        output.push_str(value.1);
        rest = &after[end + 2..];
    }
    output.push_str(rest);
    Ok(output)
}

/// The workspace manifest and lockfile the CLI was built from.
#[cfg(div_checkout)]
pub const WORKSPACE_MANIFEST: &str = include_str!("../../../Cargo.toml");
#[cfg(div_checkout)]
pub const WORKSPACE_LOCKFILE: &str = include_str!("../../../Cargo.lock");

/// Where generated apps get the framework from.
pub const FRAMEWORK_GIT: &str = "https://github.com/build-with-div/div";
/// The commit this CLI was built from (`build.rs`). New apps are pinned to
/// it, so that they keep building with the framework they were written for.
pub const FRAMEWORK_COMMIT: Option<&str> = if cfg!(div_checkout) {
    option_env!("DIV_CLI_COMMIT")
} else {
    None
};
/// The release tag of this CLI's version. New apps use it when the CLI's build
/// knew no commit, so that they don't follow a branch that moves.
pub const FRAMEWORK_TAG: &str = concat!("v", env!("CARGO_PKG_VERSION"));

pub enum FrameworkSource<'a> {
    /// The packaged CLI selects the exact corresponding prerelease.
    Registry,
    /// The public repository at this commit, or at this version's tag.
    Git(Option<&'a str>),
    /// The root of a local Div checkout.
    Path(&'a Path),
}

impl FrameworkSource<'_> {
    pub fn default_source() -> Self {
        if cfg!(div_checkout) {
            Self::Git(FRAMEWORK_COMMIT)
        } else {
            Self::Registry
        }
    }

    /// A TOML inline table locating `relative` (a path inside the
    /// checkout) in this source.
    fn locate(&self, relative: &str) -> String {
        match self {
            FrameworkSource::Registry => format!("version = \"={}\"", env!("CARGO_PKG_VERSION")),
            FrameworkSource::Git(Some(commit)) => {
                format!("git = \"{FRAMEWORK_GIT}\", rev = \"{commit}\"")
            }
            FrameworkSource::Git(None) => {
                format!("git = \"{FRAMEWORK_GIT}\", tag = \"{FRAMEWORK_TAG}\"")
            }
            FrameworkSource::Path(workspace) => {
                let path = workspace.join(relative);
                let path = manifest_path(&path.to_string_lossy(), cfg!(windows));
                format!("path = {}", toml_string(&path))
            }
        }
    }

    /// The app's dependency line on the public crate.
    pub fn dependency(&self) -> String {
        format!("divui = {{ {}, features = [\"desktop\"] }}", self.source())
    }

    /// Where the public crate is, as the start of a TOML inline table, for
    /// templates that choose their own features.
    pub fn source(&self) -> String {
        self.locate("crates/divui")
    }

    /// Where `div-components` comes from.
    pub fn components_source(&self) -> String {
        self.locate("crates/div-components")
    }

    /// The app's `[patch.crates-io]` table. Cargo applies a workspace's
    /// patches only inside that workspace, so an app repeats the framework's:
    /// git patches as they are, and vendored crates from this source.
    pub fn patch_table(&self) -> Result<String, String> {
        let local;
        let manifest: &str = match self {
            Self::Registry => return Ok(String::new()),
            Self::Path(root) => {
                let file = root.join("Cargo.toml");
                local = std::fs::read_to_string(&file)
                    .map_err(|error| format!("cannot read {}: {error}", file.display()))?;
                &local
            }
            #[cfg(div_checkout)]
            Self::Git(_) => WORKSPACE_MANIFEST,
            #[cfg(not(div_checkout))]
            Self::Git(_) => return Err("the packaged CLI has no workspace patches".into()),
        };
        render_patches(self, manifest)
    }

    /// A Git or path checkout supplies its reviewed lock. For a registry
    /// install Cargo resolves the pinned packages and writes the app lock.
    pub fn initial_lock(&self) -> Result<Option<std::borrow::Cow<'_, str>>, String> {
        match self {
            Self::Path(root) => {
                let file = root.join("Cargo.lock");
                std::fs::read_to_string(&file)
                    .map(|text| Some(text.into()))
                    .map_err(|error| format!("cannot read {}: {error}", file.display()))
            }
            #[cfg(div_checkout)]
            Self::Git(_) => Ok(Some(WORKSPACE_LOCKFILE.into())),
            _ => Ok(None),
        }
    }
}

fn render_patches(source: &FrameworkSource<'_>, manifest: &str) -> Result<String, String> {
    let manifest = manifest.replace("\r\n", "\n");
    let patches = workspace_patches(&manifest)?;
    if patches.is_empty() {
        return Ok(String::new());
    }
    let mut table = String::from(
        "# The framework's dependency patches, which Cargo does not apply to\n\
             # dependents. Keep them equal to the framework's workspace.\n\
             [patch.crates-io]\n",
    );
    for (name, entry) in patches {
        let entry = match entry.strip_prefix("path = \"") {
            Some(path) => {
                let path = path
                    .strip_suffix('"')
                    .ok_or_else(|| format!("unexpected patch entry for {name}: {entry}"))?;
                source.locate(path)
            }
            None => entry.to_owned(),
        };
        table.push_str(&format!("{name} = {{ {entry} }}\n"));
    }
    Ok(table)
}

/// The `[patch.crates-io]` entries of the workspace manifest, as
/// `(crate, inline table contents)`.
fn workspace_patches(manifest: &str) -> Result<Vec<(&str, &str)>, String> {
    let Some((_, section)) = manifest.split_once("\n[patch.crates-io]\n") else {
        return Ok(Vec::new());
    };
    let mut patches = Vec::new();
    for line in section.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            break;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (name, value) = line
            .split_once(" = ")
            .ok_or_else(|| format!("unexpected patch line: {line}"))?;
        let entry = value
            .strip_prefix("{ ")
            .and_then(|value| value.strip_suffix(" }"))
            .ok_or_else(|| format!("patch for {name} is not a one-line inline table"))?;
        patches.push((name, entry));
    }
    Ok(patches)
}

/// A path as manifests write it. On Windows that is with forward slashes and
/// without the verbatim prefix; elsewhere a backslash is part of a name.
fn manifest_path(path: &str, windows: bool) -> String {
    if !windows {
        return path.to_owned();
    }
    let path = path.replace('\\', "/");
    if let Some(share) = path.strip_prefix("//?/UNC/") {
        return format!("//{share}");
    }
    path.strip_prefix("//?/").map(str::to_owned).unwrap_or(path)
}

/// `text` as a TOML basic string with its quotes. A literal string needs no
/// escapes but cannot hold an apostrophe, and a folder's name can.
fn toml_string(text: &str) -> String {
    let mut string = String::with_capacity(text.len() + 2);
    string.push('"');
    for character in text.chars() {
        match character {
            '"' | '\\' => string.extend(['\\', character]),
            _ if character.is_control() => {
                string.push_str(&format!("\\u{:04X}", u32::from(character)));
            }
            _ => string.push(character),
        }
    }
    string.push('"');
    string
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_replaces_placeholders_and_rejects_unknown_ones() {
        assert_eq!(
            render("a {{x}} b {{y}}{{x}}", &[("x", "1"), ("y", "2")]).unwrap(),
            "a 1 b 21"
        );
        assert!(render("{{missing}}", &[]).unwrap_err().contains("missing"));
        assert!(render("{{open", &[]).is_err());
    }

    #[test]
    fn every_template_renders_with_the_values_new_supplies() {
        for template in TEMPLATES {
            for file in template.files {
                render(file.text, &crate::new::sample_values())
                    .unwrap_or_else(|error| panic!("{}/{}: {error}", template.name, file.path));
            }
        }
        assert!(find("minimal").is_ok());
        assert!(find("default").is_ok());
        assert!(find("shadcn").is_ok());
        assert!(find("nope").err().unwrap().contains("minimal"));
    }

    #[test]
    fn patch_table_repeats_every_workspace_patch() {
        let patches = workspace_patches(WORKSPACE_MANIFEST).unwrap();
        let names: Vec<_> = patches.iter().map(|(name, _)| *name).collect();
        for expected in ["skia-safe", "skia-bindings", "skrifa"] {
            assert!(
                names.contains(&expected),
                "{expected} missing from {names:?}"
            );
        }

        let git = FrameworkSource::Git(Some("0123abc")).patch_table().unwrap();
        let local = render_patches(
            &FrameworkSource::Path(Path::new("/src/div")),
            WORKSPACE_MANIFEST,
        )
        .unwrap();
        for (name, entry) in &patches {
            if entry.starts_with("git = ") {
                let line = format!("{name} = {{ {entry} }}\n");
                assert!(git.contains(&line) && local.contains(&line), "{line}");
            } else {
                let path = entry.trim_start_matches("path = \"").trim_end_matches('"');
                assert!(git.contains(&format!(
                    "{name} = {{ git = \"{FRAMEWORK_GIT}\", rev = \"0123abc\" }}\n"
                )));
                assert!(local.contains(&format!("{name} = {{ path = \"/src/div/{path}\" }}\n")));
            }
        }
        assert_eq!(git.matches(" = { ").count(), patches.len());
    }

    #[test]
    fn registry_projects_pin_all_dependencies_without_workspace_inputs() {
        let source = FrameworkSource::Registry;
        let pin = format!("version = \"={}\"", env!("CARGO_PKG_VERSION"));
        assert_eq!(source.source(), pin);
        assert_eq!(source.components_source(), pin);
        assert_eq!(
            source.dependency(),
            format!("divui = {{ {pin}, features = [\"desktop\"] }}")
        );
        assert!(source.patch_table().unwrap().is_empty());
        assert!(source.initial_lock().unwrap().is_none());
        assert_eq!(include_str!("../LICENSE"), include_str!("../../../LICENSE"));
    }

    #[test]
    fn dependency_selects_the_desktop_runtime() {
        assert_eq!(
            FrameworkSource::Git(None).dependency(),
            format!(
                "divui = {{ git = \"{FRAMEWORK_GIT}\", tag = \"v{}\", features = [\"desktop\"] }}",
                env!("CARGO_PKG_VERSION")
            )
        );
    }

    /// Every crate of the framework comes from one commit: Cargo would treat
    /// two references to the repository as two copies of it.
    #[test]
    fn new_apps_are_pinned_to_the_commit_of_the_cli() {
        let source = FrameworkSource::Git(Some("0123abc"));
        let pinned = format!("git = \"{FRAMEWORK_GIT}\", rev = \"0123abc\"");
        assert_eq!(source.source(), pinned);
        assert_eq!(source.components_source(), pinned);
        for source in [source, FrameworkSource::Git(None)] {
            assert!(!source.patch_table().unwrap().contains("branch = "));
        }

        // This checkout's commit, when Git knows it.
        if let Some(commit) = FRAMEWORK_COMMIT {
            assert_eq!(commit.len(), 40, "{commit}");
            assert!(commit.bytes().all(|byte| byte.is_ascii_hexdigit()));
        }
    }

    #[test]
    fn embedded_lockfile_is_the_workspace_lockfile() {
        assert!(WORKSPACE_LOCKFILE.contains("\nname = \"divui\"\n"));
        assert!(WORKSPACE_LOCKFILE.contains("\nname = \"skia-bindings\"\n"));
    }

    #[test]
    fn development_line_tables_apply_only_to_dependencies() {
        const PACKAGES: &str = "[profile.dev.package.\"*\"]";
        for template in TEMPLATES {
            let manifest = template
                .files
                .iter()
                .find(|file| file.path == "Cargo.toml")
                .unwrap();
            let mut section = "";
            let mut settings = Vec::new();
            for line in manifest.text.lines().map(str::trim) {
                if line.starts_with('[') {
                    section = line;
                } else if matches!(section, "[profile.dev]" | "[profile.test]" | PACKAGES)
                    && line.starts_with("debug =")
                {
                    settings.push((section, line));
                }
            }
            assert_eq!(
                settings,
                [(PACKAGES, "debug = \"line-tables-only\"")],
                "{}",
                template.name
            );
        }
    }

    /// Cargo shares a crate between an app and its build scripts while both ask
    /// for the same features, and leaves debug information out of it otherwise.
    /// `testing` changes the features of one, so `cargo test` after `div dev`
    /// got other build scripts and compiled Skia a second time.
    #[test]
    fn the_app_and_its_tests_use_one_build_of_skia() {
        for template in TEMPLATES {
            let mut files = template.files.iter();
            let manifest = files.find(|file| file.path == "Cargo.toml").unwrap();
            let text = manifest.text.replace("\r\n", "\n");
            assert!(
                text.contains("\n[profile.dev.build-override]\ndebug = false\n"),
                "{}",
                template.name
            );
        }
    }

    #[test]
    fn manifests_get_paths_cargo_can_read() {
        for (path, windows, other) in [
            (r"\\?\E:\div", "E:/div", r"\\?\E:\div"),
            (r"E:\a b\div", "E:/a b/div", r"E:\a b\div"),
            // A checkout on a network share, or in WSL.
            (
                r"\\?\UNC\wsl.localhost\Ubuntu\div",
                "//wsl.localhost/Ubuntu/div",
                r"\\?\UNC\wsl.localhost\Ubuntu\div",
            ),
            ("/src/div", "/src/div", "/src/div"),
        ] {
            assert_eq!(manifest_path(path, true), windows);
            assert_eq!(manifest_path(path, false), other);
        }
        assert_eq!(toml_string("C:/O'Brien/é"), "\"C:/O'Brien/é\"");
        assert_eq!(toml_string("a\"b\\c\nd\u{7f}"), r#""a\"b\\c\u000Ad\u007F""#);
    }

    /// The command that records snapshots, with one that prints the variable
    /// in place of `cargo test`, run in the shells it is printed for.
    #[test]
    fn the_snapshot_command_works_in_the_shells_of_this_system() {
        let printed = |shell: &mut std::process::Command| {
            let output = shell.output().unwrap();
            assert!(output.status.success(), "{shell:?}: {output:?}");
            String::from_utf8_lossy(&output.stdout).trim().to_owned()
        };
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let line = record_snapshots!(windows).replace("cargo test", "set DIV_UPDATE_SNAPSHOTS");
            let mut cmd = std::process::Command::new("cmd");
            cmd.raw_arg(format!("/d /s /c \"{line}\""));
            assert_eq!(printed(&mut cmd), "DIV_UPDATE_SNAPSHOTS=1");
            let mut powershell = std::process::Command::new("powershell");
            powershell.args(["-NoProfile", "-NonInteractive", "-Command", &line]);
            assert_eq!(printed(&mut powershell), "DIV_UPDATE_SNAPSHOTS=1");
        }
        #[cfg(unix)]
        {
            let line =
                record_snapshots!(posix).replace("cargo test", "printenv DIV_UPDATE_SNAPSHOTS");
            let mut sh = std::process::Command::new("sh");
            sh.args(["-c", &line]);
            assert_eq!(printed(&mut sh), "1");
        }
    }

    #[test]
    fn every_system_is_told_a_command_its_shells_know() {
        let (posix, windows) = (record_snapshots!(posix), record_snapshots!(windows));
        assert_eq!(
            WINDOWS_SNAPSHOT_STEPS.lines().nth(1).unwrap().trim(),
            windows
        );
        assert!(WINDOWS_SNAPSHOT_STEPS.ends_with(&format!("In Git Bash:\n  {posix}")));
        assert!(POSIX_SNAPSHOT_STEPS.ends_with(&format!(":\n  {posix}")));
        assert!(!POSIX_SNAPSHOT_STEPS.contains("cmd"));
        for name in ["default", "shadcn"] {
            let printed = find(name).unwrap().next_steps;
            assert_eq!(printed.contains(windows), cfg!(windows), "{name}");
            assert!(printed.contains(posix), "{name}");
        }
        // The tests of a new project name both.
        let tests = TEMPLATES
            .iter()
            .flat_map(|template| template.files)
            .filter(|file| file.path == "tests/ui.rs")
            .map(|file| file.text);
        let texts: Vec<_> = tests.collect();
        assert_eq!(texts.len(), 2);
        for text in texts {
            assert!(text.contains(posix) && text.contains(windows));
        }
    }

    /// The getting-started guide makes `my-app` and names the folder of its
    /// first `div build`, which `release.rs` calls after the package.
    #[test]
    fn the_guide_names_the_folder_of_a_new_project() {
        let guide = include_str!("../../../site/src/content/docs/docs/getting-started.md");
        assert!(guide.replace("\r\n", "\n").contains("\ndiv new my-app\n"));
        for template in TEMPLATES {
            let mut files = template.files.iter();
            let manifest = files.find(|file| file.path == "Cargo.toml").unwrap();
            let package = manifest
                .text
                .lines()
                .find(|line| line.starts_with("name = "));
            let values = [("crate_name", "my_app"), ("name", "my-app")];
            let package = render(package.unwrap(), &values).unwrap();
            let package = package.trim_start_matches("name = ").trim_matches('"');
            let folder = format!("`dist/{package}-<version>-<os>-<arch>/`");
            assert!(guide.contains(&folder), "{}: {folder}", template.name);
        }
    }
}
