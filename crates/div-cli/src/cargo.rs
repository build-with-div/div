//! Running Cargo and reading its JSON output. The CLI never builds anything
//! itself.

use std::collections::HashSet;
use std::ffi::OsString;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;

use crate::Result;

/// An absolute path with symlinks resolved, without the `\\?\` prefix
/// Windows adds, so it reads normally in messages and Cargo arguments.
pub fn canonical(path: &Path) -> Result<PathBuf> {
    let resolved = path
        .canonicalize()
        .map_err(|error| format!("cannot resolve {}: {error}", path.display()))?;
    let text = resolved.to_string_lossy();
    Ok(match text.strip_prefix(r"\\?\") {
        // Only drive paths; UNC paths keep the prefix they need.
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => resolved,
    })
}

/// `cargo`, honoring `CARGO` when the CLI itself runs under Cargo.
pub fn command() -> Command {
    Command::new(std::env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo")))
}

/// Resolve dependencies and settle `Cargo.lock` without building.
pub fn resolve(manifest: &Path) -> Result<()> {
    let manifest = canonical(manifest)?;
    let status = command()
        .args(["metadata", "--format-version", "1", "--manifest-path"])
        .arg(&manifest)
        .current_dir(manifest.parent().expect("a manifest has a parent"))
        .stdout(Stdio::null())
        .status()
        .map_err(|error| format!("cannot run cargo: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "cargo could not resolve the dependencies of {}",
            manifest.display()
        ))
    }
}

/// Whether Cargo accepts this manifest and those of its workspace.
pub fn loads(manifest: &Path) -> bool {
    command()
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .arg("--manifest-path")
        .arg(manifest)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// The root manifest of the Cargo project `folder` is in, if there is one.
pub fn enclosing_root(folder: &Path) -> Option<PathBuf> {
    let output = command()
        .args(["locate-project", "--workspace", "--message-format", "plain"])
        .current_dir(folder)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let path = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| path.trim().into())
}

/// Cargo's home folder.
pub fn home() -> Option<PathBuf> {
    std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            let user = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
            Some(PathBuf::from(std::env::var_os(user)?).join(".cargo"))
        })
}

/// The target folder of a new app in `folder`. `None` if a setting decides that
/// which only Cargo can work out, once the app is there.
pub fn target_folder_of(folder: &Path) -> Option<PathBuf> {
    let named = ["CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR"]
        .iter()
        .find_map(std::env::var_os);
    if std::env::var_os("CARGO_BUILD_BUILD_DIR").is_some() {
        return None;
    }
    let settings: Vec<String> = crate::skia::configs(folder)
        .iter()
        .map(|(_, text)| crate::skia::settings(text))
        .collect();
    target_folder_by(folder, named.map(PathBuf::from), &settings)
}

/// `named` is the folder that the environment names, and `settings` are those
/// of the configuration files.
fn target_folder_by(folder: &Path, named: Option<PathBuf>, settings: &[String]) -> Option<PathBuf> {
    let set = |name: &str| settings.iter().any(|text| text.contains(name));
    match named {
        _ if set("build-dir=") => None,
        Some(named) => Some(folder.join(named)),
        None if set("target-dir=") => None,
        None => Some(folder.join("target")),
    }
}

/// Where Cargo compiles, by its metadata: newer versions can do that outside
/// the target folder.
pub fn compiles_in(metadata: &Value) -> PathBuf {
    let folder = match &metadata["build_directory"] {
        Value::Null => &metadata["target_directory"],
        folder => folder,
    };
    folder.as_str().unwrap_or_default().into()
}

/// The target that Cargo compiles for unless told otherwise.
pub fn host() -> Result<String> {
    // Metadata, Skia selection, doctor and the output directory must agree
    // even when the CLI and Cargo are built for different architectures.
    static HOST: std::sync::LazyLock<Result<String>> = std::sync::LazyLock::new(read_host);
    HOST.clone()
}

fn read_host() -> Result<String> {
    let version = command()
        .arg("-vV")
        .output()
        .map_err(|error| format!("cannot run cargo: {error}"))?;
    if !version.status.success() {
        return Err(format!("cargo -vV failed with {}", version.status));
    }
    String::from_utf8_lossy(&version.stdout)
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .map(str::to_owned)
        .ok_or_else(|| "cargo -vV names no host".into())
}

/// A kind of file that an app opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileType {
    /// What the Finder calls such a file.
    pub name: String,
    /// Without the dot.
    pub extensions: Vec<String>,
    /// The app shows these files but doesn't change them.
    pub viewer: bool,
}

/// The app package the CLI operates on.
#[derive(Debug)]
pub struct App {
    pub name: String,
    pub version: String,
    pub manifest_path: PathBuf,
    pub bins: Vec<String>,
    /// `[package.metadata.div] assets`, relative to the package.
    pub assets: PathBuf,
    /// `[package.metadata.div] watch`, relative to the package.
    pub watch: Vec<PathBuf>,
    /// `[package.metadata.div] icon`, relative to the package.
    pub icon: Option<PathBuf>,
    /// `[package.metadata.div] id`, the reverse-DNS name in `App::new`.
    pub id: Option<String>,
    /// `[package.metadata.div] name`, the name people see.
    pub title: Option<String>,
    /// `[package.metadata.div] files`: what the Finder offers the app for.
    pub files: Vec<FileType>,
    /// `[package.metadata.div] link-schemes`: links that open the app.
    pub link_schemes: Vec<String>,
    /// `[package.metadata.div] skia = "source"`: compile Skia also where a
    /// finished one fits.
    pub skia_from_source: bool,
    /// Where Cargo compiles.
    pub target_folder: PathBuf,
}

impl App {
    pub fn directory(&self) -> &Path {
        self.manifest_path
            .parent()
            .expect("a manifest has a parent")
    }

    /// The binary to run or package: `requested`, or the only one.
    pub fn bin(&self, requested: Option<&str>) -> Result<String> {
        match requested {
            Some(name) if self.bins.iter().any(|bin| bin == name) => Ok(name.to_owned()),
            Some(name) => Err(format!("{} has no binary named `{name}`", self.name)),
            None => match self.bins.as_slice() {
                [only] => Ok(only.clone()),
                [] => Err(format!("{} has no binary target", self.name)),
                several => Err(format!(
                    "{} has several binaries ({}); choose one with --bin",
                    self.name,
                    several.join(", ")
                )),
            },
        }
    }
}

/// Read the app package from `cargo metadata`. Without `manifest`, the
/// package is the one in the current directory.
pub fn app(manifest: Option<&Path>) -> Result<App> {
    let manifest = match manifest {
        Some(path) => path.to_path_buf(),
        None => std::env::current_dir()
            .map_err(|error| format!("cannot read the current directory: {error}"))?
            .join("Cargo.toml"),
    };
    if !manifest.is_file() {
        return Err(format!(
            "{} not found; run this in an app directory or pass --manifest-path",
            manifest.display()
        ));
    }
    let output = command()
        .args([
            "metadata",
            "--no-deps",
            "--format-version",
            "1",
            "--manifest-path",
        ])
        .arg(&manifest)
        .stderr(Stdio::inherit())
        .output()
        .map_err(|error| format!("cannot run cargo: {error}"))?;
    if !output.status.success() {
        return Err(format!("cargo metadata failed for {}", manifest.display()));
    }
    let metadata: Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("cannot parse cargo metadata: {error}"))?;
    let manifest = canonical(&manifest)?;
    parse_app(&metadata, &manifest)
}

fn parse_app(metadata: &Value, manifest: &Path) -> Result<App> {
    let packages = metadata["packages"]
        .as_array()
        .ok_or("cargo metadata has no packages")?;
    let package = packages
        .iter()
        .find(|package| {
            package["manifest_path"]
                .as_str()
                .and_then(|path| canonical(Path::new(path)).ok())
                .is_some_and(|path| path == manifest)
        })
        .ok_or_else(|| {
            format!(
                "{} is not a package manifest (a workspace root needs --manifest-path of the app)",
                manifest.display()
            )
        })?;
    let text = |value: &Value, what: &str| {
        value
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("cargo metadata has no {what}"))
    };
    let bins = package["targets"]
        .as_array()
        .ok_or("cargo metadata has no targets")?
        .iter()
        .filter(|target| {
            target["kind"]
                .as_array()
                .is_some_and(|kinds| kinds.iter().any(|kind| kind == "bin"))
        })
        .map(|target| text(&target["name"], "target name"))
        .collect::<Result<Vec<_>>>()?;
    let divui = &package["metadata"]["div"];
    let assets = divui["assets"].as_str().unwrap_or("assets").into();
    let watch = match &divui["watch"] {
        Value::Null => Vec::new(),
        Value::Array(paths) => paths
            .iter()
            .map(|path| text(path, "watch path").map(PathBuf::from))
            .collect::<Result<_>>()?,
        _ => return Err("[package.metadata.div] watch must be an array of paths".into()),
    };
    let optional = |key: &str| match &divui[key] {
        Value::Null => Ok(None),
        value => text(value, &format!("text for [package.metadata.div] {key}")).map(Some),
    };
    let skia_from_source = match optional("skia")?.as_deref() {
        None => false,
        Some("source") => true,
        Some(other) => {
            return Err(format!(
                "[package.metadata.div] skia is \"{other}\"; it can only be \"source\""
            ))
        }
    };
    Ok(App {
        skia_from_source,
        files: file_types(&divui["files"])?,
        link_schemes: link_schemes(&divui["link-schemes"])?,
        target_folder: compiles_in(metadata),
        icon: optional("icon")?.map(PathBuf::from),
        id: optional("id")?,
        title: optional("name")?,
        name: text(&package["name"], "package name")?,
        version: text(&package["version"], "package version")?,
        manifest_path: manifest.to_path_buf(),
        bins,
        assets,
        watch,
    })
}

/// The list under `files`, such as
/// `[{ name = "Note", extensions = ["note"], role = "viewer" }]`.
fn file_types(value: &Value) -> Result<Vec<FileType>> {
    let wrong = |what: &str| format!("[package.metadata.div] files: {what}");
    let list = match value {
        Value::Null => return Ok(Vec::new()),
        Value::Array(list) => list,
        _ => return Err(wrong("it must be an array of tables")),
    };
    let read = |entry: &Value| {
        let known = ["name", "extensions", "role"];
        let table = entry
            .as_object()
            .ok_or_else(|| wrong("each entry must be a table"))?;
        if let Some(key) = table.keys().find(|key| !known.contains(&key.as_str())) {
            return Err(wrong(&format!(
                "`{key}` is not one of name, extensions and role"
            )));
        }
        let name = entry["name"]
            .as_str()
            .filter(|name| !name.trim().is_empty())
            .ok_or_else(|| wrong("each entry needs a name"))?;
        let extensions = entry["extensions"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|extension| match extension.as_str() {
                Some(text)
                    if !text.is_empty()
                        && !text.starts_with('.')
                        && !text.contains(['/', '*', ' ']) =>
                {
                    Ok(text.to_owned())
                }
                _ => Err(wrong(&format!(
                    "{extension} is not an extension such as \"txt\", without a dot before it"
                ))),
            })
            .collect::<Result<Vec<_>>>()?;
        if extensions.is_empty() {
            return Err(wrong(&format!("\"{name}\" needs extensions")));
        }
        let viewer = match entry["role"].as_str() {
            Some("viewer") => true,
            Some("editor") => false,
            None if entry["role"].is_null() => false,
            _ => return Err(wrong("role can only be \"editor\" or \"viewer\"")),
        };
        Ok(FileType {
            name: name.to_owned(),
            extensions,
            viewer,
        })
    };
    list.iter().map(read).collect()
}

/// The list under `link-schemes`. What a scheme is made of is in RFC 3986,
/// section 3.1.
fn link_schemes(value: &Value) -> Result<Vec<String>> {
    let wrong = "[package.metadata.div] link-schemes";
    let list = match value {
        Value::Null => return Ok(Vec::new()),
        Value::Array(list) => list,
        _ => return Err(format!("{wrong} must be an array of names")),
    };
    list.iter()
        .map(|scheme| match scheme.as_str() {
            Some(name)
                if name.starts_with(|first: char| first.is_ascii_alphabetic())
                    && name
                        .chars()
                        .all(|one| one.is_ascii_alphanumeric() || "+-.".contains(one)) =>
            {
                Ok(name.to_owned())
            }
            _ => Err(format!(
                "{wrong}: {scheme} is not a scheme such as \"notes\", without the colon"
            )),
        })
        .collect()
}

pub struct Build<'a> {
    pub app: &'a App,
    pub bin: &'a str,
    pub release: bool,
    pub locked: bool,
    /// Features to turn on beside the app's own.
    pub features: Option<&'a str>,
}

/// What a build made.
#[derive(Debug, Default)]
pub struct Built {
    pub executable: PathBuf,
    /// The ids of the packages Cargo compiled, or had compiled before.
    pub packages: HashSet<String>,
    /// The output folder of each build script that ran, by package id.
    pub out_dirs: Vec<(String, PathBuf)>,
}

impl Built {
    /// Note what one line of Cargo's JSON output says.
    fn note(&mut self, line: &str) {
        let Ok(message) = serde_json::from_str::<Value>(line) else {
            return;
        };
        let Some(package) = message["package_id"].as_str() else {
            return;
        };
        match message["reason"].as_str() {
            Some("compiler-artifact") => {
                self.packages.insert(package.to_owned());
            }
            Some("build-script-executed") => {
                if let Some(folder) = message["out_dir"].as_str() {
                    self.out_dirs.push((package.to_owned(), folder.into()));
                }
            }
            _ => {}
        }
    }
}

/// `cargo metadata` for the app and every package it depends on here, with
/// more `arguments` for Cargo.
pub fn metadata(manifest: &Path, arguments: &[&str]) -> Result<Value> {
    metadata_with(manifest, arguments, Stdio::inherit())
}

/// Cargo's arguments for a build with a fixed Cargo.lock or more features.
pub fn resolve_arguments(locked: bool, features: Option<&str>) -> Vec<&str> {
    let mut arguments = Vec::new();
    if locked {
        arguments.push("--locked");
    }
    if let Some(features) = features {
        arguments.extend(["--features", features]);
    }
    arguments
}

/// The same with what is on this machine: nothing is downloaded, written or
/// reported.
pub fn metadata_here(manifest: &Path) -> Result<Value> {
    metadata_with(manifest, &["--locked", "--offline"], Stdio::null())
}

fn metadata_with(manifest: &Path, arguments: &[&str], errors: Stdio) -> Result<Value> {
    let host = host()?;
    let mut command = command();
    command
        .args([
            "metadata",
            "--format-version",
            "1",
            "--filter-platform",
            &host,
        ])
        .arg("--manifest-path")
        .arg(manifest)
        .args(arguments)
        .current_dir(manifest.parent().expect("a manifest has a parent"))
        .stderr(errors);
    let output = command
        .output()
        .map_err(|error| format!("cannot run cargo: {error}"))?;
    if !output.status.success() {
        return Err(format!("cargo metadata failed for {}", manifest.display()));
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("cannot parse cargo metadata: {error}"))
}

/// Build one binary. Cargo renders diagnostics to stderr; the JSON on stdout
/// gives the executable and the packages in it.
pub fn build(build: &Build) -> Result<Built> {
    let mut command = command();
    // Cargo reads `.cargo/config.toml`, which carries the Skia build profile,
    // from the working directory rather than from the manifest's.
    command
        .args([
            "build",
            "--message-format=json-render-diagnostics",
            "--bin",
            build.bin,
        ])
        .arg("--manifest-path")
        .arg(&build.app.manifest_path)
        .current_dir(build.app.directory());
    if build.release {
        command.arg("--release");
    }
    command.args(resolve_arguments(build.locked, build.features));
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|error| format!("cannot run cargo: {error}"))?;
    let stdout = child.stdout.take().expect("stdout is piped");
    let mut executable = None;
    let mut built = Built::default();
    for line in BufReader::new(stdout).lines() {
        let line = line.map_err(|error| format!("cannot read cargo output: {error}"))?;
        if let Some(path) = artifact_executable(&line, &build.app.manifest_path, build.bin) {
            executable = Some(path);
        }
        built.note(&line);
    }
    let status = child
        .wait()
        .map_err(|error| format!("cannot wait for cargo: {error}"))?;
    if !status.success() {
        return Err("build failed".into());
    }
    built.executable =
        executable.ok_or_else(|| format!("cargo built no executable for `{}`", build.bin))?;
    Ok(built)
}

/// The executable in a `compiler-artifact` message for `bin` of the package
/// at `manifest`, if this line is one.
fn artifact_executable(line: &str, manifest: &Path, bin: &str) -> Option<PathBuf> {
    let message: Value = serde_json::from_str(line).ok()?;
    if message["reason"] != "compiler-artifact" || message["target"]["name"] != bin {
        return None;
    }
    let artifact_manifest = canonical(Path::new(message["manifest_path"].as_str()?)).ok()?;
    if artifact_manifest != manifest {
        return None;
    }
    message["executable"].as_str().map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest() -> PathBuf {
        canonical(&Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).unwrap()
    }

    #[test]
    fn a_new_apps_target_folder_is_known_unless_a_file_sets_it() {
        let folder = Path::new("/srv/app");
        let by = |named: Option<&str>, settings: &str| {
            let settings = crate::skia::settings(settings);
            target_folder_by(folder, named.map(PathBuf::from), &[settings])
        };
        assert_eq!(by(None, "[build]\njobs = 2\n"), Some(folder.join("target")));
        assert_eq!(by(Some("/t"), ""), Some("/t".into()));
        assert_eq!(by(Some("t"), ""), Some(folder.join("t")));
        assert_eq!(by(None, "[build]\ntarget-dir = '/t'\n"), None);
        // The variable wins over the file, but not over a folder for the rest.
        assert_eq!(
            by(Some("/t"), "[build]\ntarget-dir = '/u'\n"),
            Some("/t".into())
        );
        assert_eq!(by(Some("/t"), "[build]\nbuild-dir = '/b'\n"), None);
    }

    #[test]
    fn canonical_paths_have_no_verbatim_prefix() {
        let path = manifest();
        assert!(path.is_absolute() && path.is_file());
        assert!(!path.to_string_lossy().starts_with(r"\\?\"));
    }

    #[test]
    fn app_is_read_from_this_package() {
        let app = app(Some(&manifest())).unwrap();
        assert_eq!(app.name, "div-cli");
        assert_eq!(app.bins, ["div"]);
        assert_eq!(app.bin(None).unwrap(), "div");
        assert!(app.bin(Some("other")).is_err());
        assert_eq!(app.assets, PathBuf::from("assets"));
        assert!(app.watch.is_empty());
    }

    #[test]
    fn divui_metadata_and_several_binaries_are_read() {
        let manifest = manifest();
        let metadata = serde_json::json!({ "packages": [{
            "name": "notes",
            "version": "0.1.0",
            "manifest_path": manifest,
            "targets": [
                { "name": "notes", "kind": ["bin"] },
                { "name": "tool", "kind": ["bin"] },
                { "name": "notes", "kind": ["lib"] },
            ],
            "metadata": { "div": { "assets": "static", "watch": ["shaders"],
                "icon": "static/icon.png", "id": "dev.example.notes",
                "files": [{ "name": "Note", "extensions": ["note", "md"] },
                    { "name": "Picture", "extensions": ["png"], "role": "viewer" }],
                "link-schemes": ["notes", "x-notes+2"] } },
        }]});
        let app = parse_app(&metadata, &manifest).unwrap();
        assert_eq!(app.bins, ["notes", "tool"]);
        assert!(app.bin(None).unwrap_err().contains("--bin"));
        assert_eq!(app.bin(Some("tool")).unwrap(), "tool");
        assert_eq!(app.assets, PathBuf::from("static"));
        assert_eq!(app.watch, [PathBuf::from("shaders")]);
        assert_eq!(app.icon, Some(PathBuf::from("static/icon.png")));
        assert_eq!(app.id.as_deref(), Some("dev.example.notes"));
        assert_eq!(app.title, None);
        let [note, picture] = app.files.as_slice() else {
            panic!("{:?}", app.files);
        };
        assert_eq!((note.name.as_str(), note.viewer), ("Note", false));
        assert_eq!(note.extensions, ["note", "md"]);
        assert_eq!((picture.name.as_str(), picture.viewer), ("Picture", true));
        assert_eq!(app.link_schemes, ["notes", "x-notes+2"]);
    }

    #[test]
    fn wrong_file_types_and_link_schemes_are_named() {
        use serde_json::json;
        for (files, reason) in [
            (json!("md"), "array of tables"),
            (json!(["md"]), "must be a table"),
            (json!([{ "extensions": ["md"] }]), "needs a name"),
            (json!([{ "name": "Note" }]), "needs extensions"),
            (
                json!([{ "name": "Note", "extensions": [".md"] }]),
                "without a dot",
            ),
            (
                json!([{ "name": "Note", "extensions": ["md"], "role": "owner" }]),
                "role",
            ),
            (
                json!([{ "name": "Note", "extension": ["md"] }]),
                "`extension`",
            ),
        ] {
            let error = file_types(&files).unwrap_err();
            assert!(error.contains(reason), "{files}: {error}");
        }
        for schemes in [
            json!("notes"),
            json!(["notes:"]),
            json!(["2do"]),
            json!([""]),
        ] {
            assert!(link_schemes(&schemes).is_err(), "{schemes}");
        }
        assert!(file_types(&json!(null)).unwrap().is_empty());
        assert!(link_schemes(&json!(null)).unwrap().is_empty());
    }

    #[test]
    fn executables_come_from_matching_artifact_messages() {
        let manifest = manifest();
        let message = |reason: &str, name: &str| {
            serde_json::json!({
                "reason": reason,
                "manifest_path": manifest,
                "target": { "name": name },
                "executable": "/target/debug/divui",
            })
            .to_string()
        };
        assert_eq!(
            artifact_executable(&message("compiler-artifact", "divui"), &manifest, "divui"),
            Some(PathBuf::from("/target/debug/divui"))
        );
        assert_eq!(
            artifact_executable(&message("compiler-artifact", "other"), &manifest, "divui"),
            None
        );
        assert_eq!(
            artifact_executable(&message("build-finished", "divui"), &manifest, "divui"),
            None
        );
        assert_eq!(artifact_executable("not json", &manifest, "divui"), None);
    }

    #[test]
    fn a_build_names_its_packages_and_build_script_folders() {
        let mut built = Built::default();
        for message in [
            serde_json::json!({ "reason": "compiler-artifact", "package_id": "a", "fresh": true }),
            serde_json::json!({ "reason": "compiler-artifact", "package_id": "a" }),
            serde_json::json!({ "reason": "build-script-executed", "package_id": "b", "out_dir": "/out" }),
            serde_json::json!({ "reason": "compiler-message", "package_id": "c" }),
            serde_json::json!({ "reason": "build-finished", "success": true }),
        ] {
            built.note(&message.to_string());
        }
        built.note("not json");
        assert_eq!(built.packages, HashSet::from(["a".to_owned()]));
        assert_eq!(built.out_dirs, [("b".to_owned(), PathBuf::from("/out"))]);
    }
}
