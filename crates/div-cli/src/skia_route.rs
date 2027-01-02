//! Whether an app installs a finished Skia or compiles it from source.
//!
//! The answer is in the app's `.cargo/config.toml`, so that a plain
//! `cargo run` does the same as `div dev`. `div` works it out again before
//! each of its own builds. The archive wins wherever it fits; every doubt
//! means the source, and the reason is said in one line.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::archive::{self, Archive, Lock, Wanted};
use crate::cargo::App;
use crate::{cargo, host, path_length, skia};

/// How an app uses Skia.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Skia {
    #[default]
    Unused,
    /// As in versions of Div from before Skia was built without ICU. The
    /// feature `textlayout` brings ICU, and HarfBuzz without further options.
    WithIcu,
    WithoutIcu,
}

/// What Cargo's metadata say about an app's Skia.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Used {
    pub kind: Skia,
    wanted: Wanted,
    /// The folder of `skia-bindings`.
    folder: PathBuf,
    /// Where Cargo compiles.
    target_folder: PathBuf,
}

/// Where the app's Skia comes from.
#[derive(Debug, PartialEq)]
pub enum Route {
    /// Nothing for `div` to decide: the app uses no Skia, the environment
    /// names another finished one, or the file is the user's own.
    NotOurs,
    Finished,
    /// Compiled, and why.
    Source(String),
}

/// How the app at `manifest` uses Skia, by its resolved dependencies.
pub fn used_by(manifest: &Path, arguments: &[&str]) -> Result<Used, String> {
    Ok(used_in(&cargo::metadata(manifest, arguments)?))
}

fn used_in(metadata: &Value) -> Used {
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let packages = list(&metadata["packages"]);
    let nodes = list(&metadata["resolve"]["nodes"]);
    let found = packages
        .iter()
        .filter(|package| package["name"] == "skia-bindings")
        .find_map(|package| {
            let node = nodes.iter().find(|node| node["id"] == package["id"])?;
            Some((package, node))
        });
    let Some((package, node)) = found else {
        return Used::default();
    };
    let mut features: Vec<String> = list(&node["features"])
        .iter()
        .filter_map(|feature| feature.as_str().map(str::to_owned))
        .collect();
    features.retain(|feature| exists_on(std::env::consts::OS, feature));
    features.sort();
    let path = |value: &Value| PathBuf::from(value.as_str().unwrap_or_default());
    Used {
        kind: if features.iter().any(|feature| feature == "textlayout") {
            Skia::WithIcu
        } else {
            Skia::WithoutIcu
        },
        wanted: Wanted {
            features,
            revision: match package["source"].as_str() {
                Some("registry+https://github.com/rust-lang/crates.io-index") => package["version"]
                    .as_str()
                    .map(|v| format!("crates.io:{v}")),
                Some(source) if source.starts_with("git+") => {
                    source.rsplit_once('#').map(|(_, rev)| rev.to_owned())
                }
                _ => None,
            },
        },
        folder: path(&package["manifest_path"])
            .parent()
            .unwrap_or(Path::new(""))
            .to_path_buf(),
        target_folder: cargo::compiles_in(metadata),
    }
}

/// Whether Skia can have this feature on `os`. Cargo's metadata also list what
/// a crate asks for on other systems, and Div asks for Metal on macOS. Cargo
/// itself leaves it out of a build for another system.
fn exists_on(os: &str, feature: &str) -> bool {
    os == "macos" || feature != "metal"
}

/// A build that `div` is about to start.
pub struct Plan<'a> {
    pub app: &'a Path,
    /// `skia = "source"` in the app's Cargo.toml.
    pub from_source: bool,
    pub release: bool,
    /// `std::env::consts::OS`.
    pub os: &'a str,
}

impl<'a> Plan<'a> {
    pub fn new(app: &'a App, release: bool) -> Self {
        Self {
            app: app.directory(),
            from_source: app.skia_from_source,
            release,
            os: std::env::consts::OS,
        }
    }
}

/// Variables that make rust-skia compile, or install something else.
const OWN_BUILD: &[&str] = &[
    "FORCE_SKIA_BUILD",
    "SKIA_BINARIES_URL",
    "SKIA_SOURCE_DIR",
    "SKIA_DEBUG",
    "SKIA_USE_SYSTEM_LIBRARIES",
];

/// Make the app's `.cargo/config.toml` fit this system and get its Skia.
///
/// Cargo's `[env]` has no per-system form, so a project created on another
/// system carries that system's flags. Only a file still exactly as `div`
/// wrote it is replaced; an edited one is left alone, with a warning.
///
/// Before that, this stops a build that cannot link, because Skia's options
/// do not bring HarfBuzz, or one whose folder is too long to compile Skia in.
pub fn prepare(plan: &Plan, used: impl Fn() -> Result<Used, String>) -> Result<Route, String> {
    // Cargo is asked at most once.
    let cell = std::cell::OnceCell::new();
    let used = || -> Result<&Used, String> {
        if cell.get().is_none() {
            // It was empty, so this cannot fail.
            let _ = cell.set(used()?);
        }
        Ok(cell.get().expect("it was just set"))
    };
    let elsewhere = elsewhere();
    // Another Skia was not built with these options.
    if !elsewhere {
        let options = std::env::var_os("SKIA_GN_ARGS");
        let options = options.as_ref().map(|value| value.to_string_lossy());
        skia::require_harfbuzz(&skia::configs(plan.app), options.as_deref(), || {
            Ok(used()?.kind)
        })?;
    }

    let path = plan.app.join(".cargo/config.toml");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text.replace("\r\n", "\n"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Route::NotOurs),
        Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
    };
    if !text.starts_with(skia::MARKER) {
        return Ok(Route::NotOurs);
    }
    let edited = !skia::is_generated(&text);
    if edited && !text.contains(archive::STORE_IN_ADDRESS) {
        eprintln!(
            "div: {} was edited; check its Skia flags fit this system",
            path.display()
        );
        return Ok(Route::NotOurs);
    }
    let write = |config: String| {
        if config == text {
            return Ok(());
        }
        std::fs::write(&path, config)
            .map_err(|error| format!("cannot write {}: {error}", path.display()))
    };
    if elsewhere || used()?.kind == Skia::Unused {
        // The file only has to be one for this system.
        if !edited && !text.contains(skia::gn_args_on(plan.os, host::architecture())) {
            write(skia::cargo_config(plan.os))?;
            println!(
                "div: rewrote {} with this system's Skia flags",
                path.display()
            );
        }
        return Ok(Route::NotOurs);
    }

    let used = used()?;
    match finished(plan, used) {
        Ok(address) if edited && text.contains(&address) => Ok(Route::Finished),
        Ok(address) if edited => Err(format!(
            "{} was edited and names another finished Skia than this `div` uses; set SKIA_BINARIES_URL in it to '{address}'",
            path.display()
        )),
        Ok(address) => {
            write(skia::finished_config(plan.os, &address))?;
            Ok(Route::Finished)
        }
        Err(reason) if edited => Err(format!(
            "{} was edited and names a finished Skia, which cannot be used: {reason}. \
             Copy the file from a new project, and make your change in it again",
            path.display()
        )),
        Err(reason) => {
            // Also if the build cannot start: then the next one is told the same.
            write(skia::cargo_config(plan.os))?;
            if cfg!(windows) {
                if let Some(home) = cargo::home() {
                    let profile = if plan.release { "release" } else { "debug" };
                    path_length::check(&used.target_folder, profile, &home)
                        .map_err(|error| format!("no finished Skia is used: {reason}. {error}"))?;
                }
            }
            Ok(Route::Source(reason))
        }
    }
}

/// Whether the environment names a finished Skia of the user's own.
fn elsewhere() -> bool {
    ["FORCE_SKIA_BINARIES_DOWNLOAD", "SKIA_LIBRARY_SEARCH_PATH"]
        .iter()
        .any(|name| std::env::var_os(name).is_some())
}

/// Have the archive that fits the app here, and give its address for
/// rust-skia; or say why Skia is compiled instead.
fn finished(plan: &Plan, used: &Used) -> Result<String, String> {
    let target = cargo::host()?;
    allowed(plan.app, plan.from_source, &target)?;
    let lock = Lock::read()?;
    let archive = lock.find(&target, &used.wanted)?;
    fits(archive)?;
    archive.install(&used.folder)
}

/// Whether a finished Skia may be used, as far as the app's and the user's
/// own settings go.
fn allowed(app: &Path, from_source: bool, target: &str) -> Result<(), String> {
    if from_source {
        return Err("Cargo.toml has `skia = \"source\"`".into());
    }
    if let Some(name) = OWN_BUILD
        .iter()
        .find(|name| std::env::var_os(name).is_some())
    {
        return Err(format!("the environment sets {name}"));
    }
    let files = skia::configs(app);
    if let Some((path, name)) = around(app, &files) {
        return Err(format!("{} sets {name}", path.display()));
    }
    let variables = ["RUSTFLAGS", "CARGO_BUILD_RUSTFLAGS", "CARGO_BUILD_TARGET"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|value| value.to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    let configs = files
        .iter()
        .map(|(_, text)| skia::settings(text))
        .collect::<Vec<_>>();
    if variables
        .iter()
        .chain(&configs)
        .any(|text| text.contains("+crt-static"))
    {
        return Err("the app is built with a static C library (crt-static)".into());
    }
    let another = std::env::var("CARGO_BUILD_TARGET").is_ok_and(|name| name != target)
        || configs.iter().any(|text| names_other_target(text, target));
    if another {
        return Err(format!("the app is built for another target than {target}"));
    }
    Ok(())
}

/// A configuration file outside the app that sets one of `OWN_BUILD`. Cargo
/// joins the variables of all files, so the app's own file does not undo that,
/// except for the address, which it sets itself.
fn around<'a>(app: &Path, files: &'a [(PathBuf, String)]) -> Option<(&'a Path, &'static str)> {
    let own = app.join(".cargo");
    files
        .iter()
        .filter(|(path, _)| !path.starts_with(&own))
        .find_map(|(path, text)| {
            let settings = skia::settings(text);
            OWN_BUILD
                .iter()
                .find(|name| **name != "SKIA_BINARIES_URL" && settings.contains(**name))
                .map(|name| (path.as_path(), *name))
        })
}

/// Whether the `settings` of a configuration file have Cargo build for something
/// else than `target`.
fn names_other_target(settings: &str, target: &str) -> bool {
    settings
        .split_once("[build]")
        .and_then(|(_, build)| build.split_once("target="))
        .is_some_and(|(_, name)| {
            let name = name.trim_start_matches(['[', '"', '\'']);
            !name.starts_with(target)
        })
}

fn fits(archive: &Archive) -> Result<(), String> {
    if !archive.has_options(skia::gn_args_on(std::env::consts::OS, host::architecture())) {
        return Err("the archive's Skia options differ from this CLI's native profile".into());
    }
    // Options from the environment win over the project's, so they are wanted.
    if std::env::var("SKIA_GN_ARGS").is_ok_and(|options| !archive.has_options(&options)) {
        return Err("the environment sets SKIA_GN_ARGS to other options".into());
    }
    let msvc = if cfg!(windows) {
        host::msvc_version()
    } else {
        None
    };
    archive.fits(host::glibc_version(), msvc)
}

/// What a new app's Skia will be, as far as that can be told without the
/// network: a description of the archive, or why it is compiled.
pub fn expected(app: &Path, from_source: bool) -> Result<String, String> {
    if elsewhere() {
        return Ok("the environment names a finished one".into());
    }
    let target = cargo::host()?;
    allowed(app, from_source, &target)?;
    described(Lock::read()?.first(&target)?)
}

/// The same for an app that is there already: also its own
/// `.cargo/config.toml` and the Skia it asks for count.
pub fn expected_in(app: &App) -> Result<String, String> {
    let folder = app.directory();
    if elsewhere() {
        return expected(folder, app.skia_from_source);
    }
    let path = folder.join(".cargo/config.toml");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    if !is_ours(&text.replace("\r\n", "\n")) {
        let sets = |name: &str| {
            let mut files = skia::configs(folder).into_iter();
            files.any(|(_, text)| skia::settings(&text).contains(name))
        };
        if sets("FORCE_SKIA_BINARIES_DOWNLOAD") && !sets("FORCE_SKIA_BUILD") {
            return Ok("the app's own settings name a finished one".into());
        }
        return Err(format!(
            "{} is not the file that `div` writes, so no finished one is used",
            path.display()
        ));
    }
    let target = cargo::host()?;
    allowed(folder, app.skia_from_source, &target)?;
    let lock = Lock::read()?;
    // Without the packages here it is not known what the app needs.
    let archive = match cargo::metadata_here(&app.manifest_path) {
        Ok(metadata) => lock.find(&target, &used_in(&metadata).wanted)?,
        Err(_) => lock.first(&target)?,
    };
    described(archive)
}

/// Whether `div` chooses the Skia in this `.cargo/config.toml`.
fn is_ours(text: &str) -> bool {
    skia::is_generated(text)
        || text.starts_with(skia::MARKER) && text.contains(archive::STORE_IN_ADDRESS)
}

fn described(archive: &Archive) -> Result<String, String> {
    fits(archive)?;
    Ok(format!(
        "a finished one is downloaded once{}",
        archive.size()
    ))
}

/// Say in one line why Skia is compiled.
pub fn report(route: &Route) {
    if let Route::Source(reason) = route {
        eprintln!("div: Skia is compiled from source: {reason}");
    }
}

/// An app that added Div to an existing manifest has no generated file.
/// Only the explicit initialization command may create it. Cargo also
/// recognizes the extensionless config, which takes precedence.
fn initialize(folder: &Path, metadata: &Value, used: &Used) -> Result<(), String> {
    use std::io::Write;

    if used.kind != Skia::WithoutIcu
        || !metadata["packages"]
            .as_array()
            .is_some_and(|packages| packages.iter().any(|p| p["name"] == "divui"))
    {
        return Err("expected a Div app using Skia without ICU".into());
    }
    let dir = folder.join(".cargo");
    let legacy = dir.join("config");
    if legacy
        .try_exists()
        .map_err(|e| format!("cannot check {}: {e}", legacy.display()))?
    {
        return Err(format!(
            "{} already exists, keep your settings there",
            legacy.display()
        ));
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let path = dir.join("config.toml");
    std::fs::File::create_new(&path)
        .and_then(|mut file| file.write_all(skia::cargo_config(std::env::consts::OS).as_bytes()))
        .map_err(|e| format!("cannot create {}: {e}", path.display()))?;
    println!("Created {}", path.display());
    Ok(())
}

/// `div skia`: what `div dev` and `div build` do about Skia before they
/// build, for the use of plain `cargo` commands after it.
pub fn run(options: &crate::args::SkiaOptions) -> Result<(), String> {
    let app = cargo::app(options.manifest_path.as_deref())?;
    let plan = Plan::new(&app, true);
    let route = if options.init {
        let metadata = cargo::metadata(&app.manifest_path, &[])?;
        let used = used_in(&metadata);
        initialize(plan.app, &metadata, &used)?;
        prepare(&plan, || Ok(used.clone()))?
    } else {
        prepare(&plan, || used_by(&app.manifest_path, &[]))?
    };
    match &route {
        Route::Finished => println!("The finished Skia is ready: `cargo` installs it."),
        Route::Source(_) => report(&route),
        Route::NotOurs => println!(
            "`div` does not choose this app's Skia: the environment or the app's own .cargo/config.toml does."
        ),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn used(kind: Skia) -> Result<Used, String> {
        Ok(Used {
            kind,
            ..Used::default()
        })
    }

    fn plan<'a>(app: &'a Path, os: &'a str) -> Plan<'a> {
        Plan {
            app,
            from_source: true,
            release: false,
            os,
        }
    }

    fn metadata(features: &[&str]) -> Value {
        serde_json::json!({
            "packages": [
                { "name": "skia-bindings", "id": "skia",
                  "manifest_path": "/home/a/.cargo/git/checkouts/rust-skia-1/abc/skia-bindings/Cargo.toml",
                  "source": "git+https://github.com/rust-skia/rust-skia.git?rev=0123#0123456789" },
                { "name": "app", "id": "app" },
            ],
            "resolve": { "nodes": [
                { "id": "app", "features": ["textlayout"] },
                { "id": "skia", "features": features },
            ] },
            "target_directory": "/srv/app/target",
        })
    }

    #[test]
    fn initialization_requires_div_and_preserves_both_cargo_file_names() {
        let app = std::env::temp_dir().join(format!("div-cli-init-{}", std::process::id()));
        std::fs::create_dir(&app).unwrap();
        let dir = app.join(".cargo");
        let current = dir.join("config.toml");
        let legacy = dir.join("config");
        let mut data = metadata(&["pdf"]);
        let init = |m: &Value| initialize(&app, m, &used_in(m));
        assert!(init(&data).is_err());
        assert!(!current.exists());
        data["packages"][1]["name"] = "divui".into();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&legacy, "keep").unwrap();
        assert!(init(&data).is_err());
        assert!(!current.exists());
        assert_eq!(std::fs::read_to_string(&legacy).unwrap(), "keep");
        std::fs::remove_file(legacy).unwrap();
        init(&data).unwrap();
        assert!(skia::is_generated(
            &std::fs::read_to_string(&current).unwrap()
        ));
        std::fs::write(&current, "keep").unwrap();
        assert!(init(&data).is_err());
        assert_eq!(std::fs::read_to_string(&current).unwrap(), "keep");
        std::fs::remove_file(current).unwrap();
        std::fs::remove_dir(dir).unwrap();
        std::fs::remove_dir(app).unwrap();
    }

    #[test]
    fn skias_features_say_whether_it_has_icu() {
        let kind = |features: &[&str]| used_in(&metadata(features)).kind;
        assert_eq!(kind(&["pdf", "textlayout"]), Skia::WithIcu);
        assert_eq!(kind(&["pdf"]), Skia::WithoutIcu);
        let other = serde_json::json!({
            "packages": [{ "name": "app", "id": "app" }],
            "resolve": { "nodes": [{ "id": "app", "features": [] }] },
        });
        assert_eq!(used_in(&other), Used::default());
    }

    #[test]
    fn registry_identity_is_scoped_to_the_official_index() {
        let mut data = metadata(&["pdf"]);
        data["packages"][0]["version"] = "0.97.2".into();
        data["packages"][0]["source"] =
            "registry+https://github.com/rust-lang/crates.io-index".into();
        assert_eq!(
            used_in(&data).wanted.revision.as_deref(),
            Some("crates.io:0.97.2")
        );
        data["packages"][0]["source"] = "registry+https://example.com/other".into();
        assert_eq!(used_in(&data).wanted.revision, None);
    }

    #[test]
    fn the_metadata_name_the_skia_an_app_wants() {
        let used = used_in(&metadata(&["pdf", "jpeg"]));
        assert_eq!(used.wanted.features, ["jpeg", "pdf"]);
        assert_eq!(used.wanted.revision.as_deref(), Some("0123456789"));
        assert!(used.folder.ends_with("abc/skia-bindings"));
        assert_eq!(used.target_folder, Path::new("/srv/app/target"));
        let mut newer = metadata(&["pdf"]);
        newer["build_directory"] = "/tmp/b".into();
        assert_eq!(used_in(&newer).target_folder, Path::new("/tmp/b"));
    }

    /// The finished Skia for Linux has no Metal, and the metadata name it.
    #[test]
    fn metal_counts_on_macos_only() {
        assert!(exists_on("macos", "metal"));
        for os in ["linux", "windows"] {
            assert!(!exists_on(os, "metal") && exists_on(os, "vulkan"));
        }
        let wanted = used_in(&metadata(&["pdf", "metal"])).wanted.features;
        assert_eq!(wanted.len(), if cfg!(target_os = "macos") { 2 } else { 1 });
    }

    #[test]
    fn a_file_around_the_app_can_make_it_compile_skia() {
        let app = Path::new("/srv/app");
        let found = |folder: &str, text: &str| {
            let path = Path::new(folder).join(".cargo/config.toml");
            around(app, &[(path, text.to_owned())]).map(|(_, name)| name)
        };
        let compiles = "[env]\nFORCE_SKIA_BUILD = '1'\n";
        assert_eq!(found("/srv", compiles), Some("FORCE_SKIA_BUILD"));
        assert_eq!(found("/srv/app", compiles), None);
        assert_eq!(found("/srv", "[env]\n# FORCE_SKIA_BUILD = '1'\n"), None);
        // The app's own file names another address.
        assert_eq!(
            found("/srv", "[env]\nSKIA_BINARIES_URL = 'file://a'\n"),
            None
        );
    }

    #[test]
    fn another_systems_generated_config_is_rewritten_and_an_edited_one_kept() {
        let app = std::env::temp_dir().join(format!("div-cli-config-{}", std::process::id()));
        let path = app.join(".cargo/config.toml");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let read = || std::fs::read_to_string(&path).unwrap();
        let address = "file://../../../../../div-skia/0123/skia-binaries-{key}.tar.gz";
        for linux in [
            skia::cargo_config("linux"),
            skia::finished_config("linux", address),
        ] {
            std::fs::write(&path, linux.replace('\n', "\r\n")).unwrap();
            let route = prepare(&plan(&app, "windows"), || used(Skia::Unused)).unwrap();
            assert_eq!(route, Route::NotOurs);
            assert_eq!(read(), skia::cargo_config("windows"));
        }
        let edited = skia::cargo_config("linux") + "EXTRA = '1'\n";
        std::fs::write(&path, &edited).unwrap();
        prepare(&plan(&app, "windows"), || used(Skia::Unused)).unwrap();
        assert_eq!(read(), edited);
        // A project without a file, or with one of its own.
        std::fs::write(
            &path,
            format!("[env]\nSKIA_GN_ARGS = '{}'\n", skia::GN_ARGS),
        )
        .unwrap();
        let route = prepare(&plan(&app, "windows"), || used(Skia::WithoutIcu)).unwrap();
        assert_eq!(route, Route::NotOurs);
    }

    #[test]
    fn a_build_for_another_target_is_seen_in_the_configuration() {
        let linux = "x86_64-unknown-linux-gnu";
        let other = |config: &str| names_other_target(&skia::settings(config), linux);
        assert!(other("[build]\ntarget = 'x86_64-unknown-linux-musl'\n"));
        assert!(other(
            "[build]\njobs = 2\ntarget = [\"aarch64-unknown-linux-gnu\"]\n"
        ));
        assert!(!other("[build]\ntarget = 'x86_64-unknown-linux-gnu'\n"));
        assert!(!other("[build]\ntarget-dir = '/tmp/t'\n"));
        assert!(!other(
            "[target.x86_64-unknown-linux-musl]\nlinker = 'cc'\n"
        ));
    }

    #[test]
    fn an_app_can_ask_for_the_source_in_its_manifest() {
        let reason = allowed(Path::new("/"), true, "x86_64-unknown-linux-gnu").unwrap_err();
        assert_eq!(reason, "Cargo.toml has `skia = \"source\"`");
    }
}
