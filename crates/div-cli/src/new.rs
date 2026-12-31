//! `div new`: write a new app from an embedded template.

use std::fs;
use std::path::{Path, PathBuf};

use crate::args::NewOptions;
use crate::cargo;
use crate::path_length;
use crate::skia;
use crate::skia_route::{self, Plan, Route};
use crate::template::{self, FrameworkSource};
use crate::Result;

pub fn run(options: &NewOptions) -> Result<()> {
    let template = template::find(&options.template)?;
    validate_name(&options.name)?;
    refuse_taken_name(&options.name, template, cfg!(windows))?;
    check_path(options)?;
    let Created {
        directory,
        claimed_by,
    } = create(options)?;
    println!(
        "Created `{}` from the {} template in {}",
        options.name,
        template.name,
        directory.display()
    );
    if let Some(outer) = claimed_by {
        eprintln!(
            "div: warning: the `members` of {} match {}, but the app is a workspace of its own. \
             Cargo refuses the outer workspace until you add the app's folder to its `exclude`.",
            outer.display(),
            directory.display()
        );
    }
    if options.framework_path.is_none() {
        if cfg!(div_checkout) {
            println!("Resolving framework dependencies from Git.");
        } else {
            println!(
                "Resolving Div {} from crates.io.",
                env!("CARGO_PKG_VERSION")
            );
        }
    }
    cargo::resolve(&directory.join("Cargo.toml")).map_err(|error| {
        match (&options.framework_path, template::FRAMEWORK_COMMIT) {
            (None, Some(commit)) => format!(
                "{error}\nThe app uses the framework at commit {commit}, which this `div` was built \
                 from. If that commit is only in your checkout, delete {} and create the app again \
                 with `--framework-path <checkout>`.",
                directory.display()
            ),
            _ => error,
        }
    })?;
    let app = cargo::app(Some(&directory.join("Cargo.toml")))?;
    let route = skia_route::prepare(&Plan::new(&app, true), || {
        skia_route::used_by(&app.manifest_path, false)
    })
    .map_err(|error| {
        format!(
            "the app is in {}, but it cannot be built yet: {error}",
            directory.display()
        )
    })?;
    println!(
        "\nNext:\n  cd {}\n  div dev\n",
        shell_word(&directory.to_string_lossy(), cfg!(windows))
    );
    match route {
        Route::Source(reason) => println!(
            "Skia is compiled from source: {reason}\nThat makes the first build long; \
             `div doctor` checks the tools it needs."
        ),
        Route::Finished | Route::NotOurs => {
            println!("The first build compiles Div and takes a while; Skia is already compiled.")
        }
    }
    if !template.next_steps.is_empty() {
        println!("\n{}", template.next_steps);
    }
    Ok(())
}

/// Before anything is written: whether Skia can be compiled in the new folder,
/// if it will be.
fn check_path(options: &NewOptions) -> Result<()> {
    if !cfg!(windows) {
        return Ok(());
    }
    let folder = folder_of(options);
    let folder = std::path::absolute(&folder)
        .map_err(|error| format!("cannot tell where {} is: {error}", folder.display()))?;
    let (Err(reason), Some(home)) = (skia_route::expected(&folder, false), cargo::home()) else {
        return Ok(());
    };
    // Else the finished app is asked, before its first build.
    let Some(target) = cargo::target_folder_of(&folder) else {
        return Ok(());
    };
    path_length::check(&target, "release", &home)
        .map(drop)
        .map_err(|error| format!("no finished Skia is used: {reason}. {error}"))
}

fn folder_of(options: &NewOptions) -> PathBuf {
    options
        .path
        .clone()
        .unwrap_or_else(|| PathBuf::from(&options.name))
}

/// `path` as one word of a command line: for PowerShell and cmd on Windows,
/// for POSIX shells elsewhere. Quoted only if it needs that.
fn shell_word(path: &str, windows: bool) -> String {
    let plain = |c: char| c.is_alphanumeric() || "-_./:".contains(c) || windows && c == '\\';
    if path.chars().all(plain) {
        path.to_owned()
    } else if windows {
        // No file name has a `"` there. The two shells share no other quote.
        format!("\"{path}\"")
    } else {
        format!("'{}'", path.replace('\'', r"'\''"))
    }
}

#[derive(Debug)]
struct Created {
    directory: PathBuf,
    /// The manifest of a workspace around the app whose `members` match the
    /// app's folder, which Cargo no longer loads.
    claimed_by: Option<PathBuf>,
}

/// Write the app's files.
fn create(options: &NewOptions) -> Result<Created> {
    create_from(options, FrameworkSource::default_source())
}

fn create_from(options: &NewOptions, default: FrameworkSource<'_>) -> Result<Created> {
    validate_name(&options.name)?;
    let template = template::find(&options.template)?;
    refuse_taken_name(&options.name, template, cfg!(windows))?;
    let directory = folder_of(options);
    ensure_empty(&directory)?;
    let outer = std::path::absolute(&directory)
        .ok()
        .and_then(|path| {
            let existing = path.ancestors().find(|folder| folder.is_dir())?;
            cargo::enclosing_root(existing)
        })
        .filter(|manifest| cargo::loads(manifest));

    let workspace = options
        .framework_path
        .as_deref()
        .map(framework_workspace)
        .transpose()?;
    let source = match &workspace {
        Some(workspace) => FrameworkSource::Path(workspace),
        None => default,
    };
    let crate_name = options.name.replace('-', "_");
    let app_id = example_id(&options.name);
    let dependency = source.dependency();
    let framework_source = source.source();
    let components_source = source.components_source();
    let patch_table = source.patch_table()?;
    let initial_lock = source.initial_lock()?;
    let values = [
        ("name", options.name.as_str()),
        ("crate_name", crate_name.as_str()),
        ("app_id", app_id.as_str()),
        ("framework_dependency", dependency.as_str()),
        ("framework_source", framework_source.as_str()),
        ("components_source", components_source.as_str()),
        ("patch_table", patch_table.as_str()),
    ];

    for file in template.files {
        write(
            &directory.join(file.path),
            &template::render(file.text, &values)?,
        )?;
    }
    write(
        &directory.join(".cargo/config.toml"),
        &skia::cargo_config(std::env::consts::OS),
    )?;
    // Start from the framework's reviewed dependency versions; Cargo drops
    // the entries the app does not use when it resolves below.
    if let Some(lock) = initial_lock {
        write(&directory.join("Cargo.lock"), &lock)?;
    }

    let claimed_by = outer.filter(|manifest| !cargo::loads(manifest));
    Ok(Created {
        directory,
        claimed_by,
    })
}

/// The id a new app starts with. Its last part has `-` for `_`: installers and
/// app bundles take ids of letters, digits, `-` and `.` only.
fn example_id(name: &str) -> String {
    format!("com.example.{}", name.replace('_', "-"))
}

/// Package names Cargo accepts, kept to ASCII so the name is also a safe
/// window title and directory name.
fn validate_name(name: &str) -> Result<()> {
    let mut chars = name.chars();
    let valid = chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if valid {
        Ok(())
    } else {
        Err(format!(
            "`{name}` is not a valid app name: use ASCII letters, digits, `-` and `_`, starting with a letter"
        ))
    }
}

/// The strict and reserved keywords of Rust 2021, the templates' edition
/// (Rust reference, "Keywords").
const KEYWORDS: &[&str] = &[
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate",
    "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "if", "impl", "in",
    "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref",
    "return", "self", "Self", "static", "struct", "super", "trait", "true", "try", "type",
    "typeof", "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

/// Crates that an app or its test programs name. The app's own library would
/// take their place in `main.rs` and `tests/ui.rs`. (`core`, `alloc` and
/// `proc_macro` do no harm there.)
const USED_CRATES: &[&str] = &["div", "std", "test"];

/// Names Cargo refuses for a program, because its target folder uses them.
const CARGO_FOLDERS: &[&str] = &["build", "deps", "examples", "incremental"];

/// Whether Windows reads `name`, in any case, as a device and not as a file
/// or folder ("Naming Files, Paths, and Namespaces").
fn is_windows_device(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let numbered = |device: &str| {
        name.strip_prefix(device)
            .is_some_and(|number| matches!(number.as_bytes(), [b'1'..=b'9']))
    };
    ["con", "prn", "aux", "nul"].contains(&name.as_str()) || numbered("com") || numbered("lpt")
}

/// Refuse a name under which this template's app does not compile.
fn refuse_taken_name(name: &str, template: &template::Template, windows: bool) -> Result<()> {
    let library = name.replace('-', "_");
    let has = |path: &str, text: &str| {
        let mut files = template.files.iter();
        files.any(|file| file.path == path && file.text.contains(text))
    };
    // Nothing names the crate of a template that is only a program.
    let named = has("src/lib.rs", "");
    let reason = if named && KEYWORDS.contains(&library.as_str()) {
        "is a Rust keyword"
    } else if named && USED_CRATES.contains(&library.as_str())
        || library == "div_components" && has("Cargo.toml", "\ndiv-components = ")
    {
        "is the name of a crate the app or its tests use"
    } else if CARGO_FOLDERS.contains(&name) {
        "is the name of a folder Cargo builds in"
    } else if windows && is_windows_device(name) {
        "is the name of a device in Windows"
    } else {
        return Ok(());
    };
    Err(format!(
        "`{name}` cannot be an app's name: it {reason}; choose another, such as `{name}-app`"
    ))
}

fn ensure_empty(directory: &Path) -> Result<()> {
    match fs::read_dir(directory) {
        Ok(mut entries) => match entries.next() {
            Some(_) => Err(format!(
                "{} already exists and is not empty",
                directory.display()
            )),
            None => Ok(()),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("cannot read {}: {error}", directory.display())),
    }
}

/// Accept a Div checkout's root and return it, absolute.
fn framework_workspace(path: &Path) -> Result<PathBuf> {
    let candidates = [path.to_path_buf()];
    let workspace = candidates
        .iter()
        .find(|candidate| candidate.join("crates/divui/Cargo.toml").is_file())
        .ok_or_else(|| {
            format!(
                "{} is not a Div checkout (no crates/divui/Cargo.toml)",
                path.display()
            )
        })?;
    cargo::canonical(workspace)
}

fn write(path: &Path, contents: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    fs::write(path, contents).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

/// Values for every placeholder `run` fills, for template tests.
#[cfg(test)]
pub fn sample_values() -> Vec<(&'static str, &'static str)> {
    vec![
        ("name", "sample-app"),
        ("crate_name", "sample_app"),
        ("app_id", "com.example.sample-app"),
        ("framework_dependency", "divui = { path = 'x' }"),
        ("framework_source", "path = 'x'"),
        ("components_source", "path = 'y'"),
        ("patch_table", "[patch.crates-io]"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_cargo_package_rules() {
        for name in ["notes", "my-app", "app_2"] {
            assert!(validate_name(name).is_ok(), "{name}");
        }
        for name in ["", "2app", "-app", "my app", "app/x", "café"] {
            assert!(validate_name(name).is_err(), "{name}");
        }
    }

    /// Whether each template takes the name, in the order of `TEMPLATES`:
    /// minimal, shadcn, default.
    fn accepted(name: &str, windows: bool) -> Vec<bool> {
        template::TEMPLATES
            .iter()
            .map(|template| {
                validate_name(name).is_ok() && refuse_taken_name(name, template, windows).is_ok()
            })
            .collect()
    }

    /// Each row is what `cargo check --all-targets` says of the template's
    /// app under that name.
    #[test]
    fn names_whose_app_cannot_compile_are_refused_before_a_file_is_written() {
        let default = template::find("default").unwrap();
        for (name, takes, reason) in [
            ("match", [true, false, false], "Rust keyword"),
            ("async", [true, false, false], "Rust keyword"),
            ("Self", [true, false, false], "Rust keyword"),
            ("std", [true, false, false], "crate the app or its tests"),
            ("test", [true, false, false], "crate the app or its tests"),
            ("div", [true, false, false], "crate the app or its tests"),
            ("build", [false; 3], "folder Cargo builds in"),
            ("deps", [false; 3], "folder Cargo builds in"),
        ] {
            for windows in [true, false] {
                assert_eq!(accepted(name, windows), takes, "{name}");
                let error = refuse_taken_name(name, default, windows).unwrap_err();
                assert!(error.contains(reason), "{error}");
                // The name the message offers.
                assert!(error.contains(&format!("`{name}-app`")), "{error}");
                assert_eq!(accepted(&format!("{name}-app"), windows), [true; 3]);
            }
        }
        assert_eq!(accepted("div-components", true), [true, false, true]);
        for name in [
            "app", "menu", "matches", "Match", "union", "core", "alloc", "divui", "builder",
        ] {
            assert_eq!(accepted(name, true), [true; 3], "{name}");
        }
        for name in ["con", "NUL", "com1", "Lpt9"] {
            assert_eq!(accepted(name, true), [false; 3], "{name}");
            assert_eq!(accepted(name, false), [true; 3], "{name}");
        }
        for name in ["console", "com", "com0", "com10", "comx", "lpt"] {
            assert_eq!(accepted(name, true), [true; 3], "{name}");
        }

        // `new` itself refuses the name, and leaves no folder.
        let directory = scratch("refused-name");
        let options = NewOptions {
            name: "match".to_owned(),
            template: "default".to_owned(),
            framework_path: None,
            path: Some(directory.clone()),
        };
        assert!(run(&options).unwrap_err().contains("Rust keyword"));
        assert!(!directory.exists());
    }

    /// A folder of this test run that does not exist yet.
    fn scratch(name: &str) -> PathBuf {
        let folder = format!("div-new-{name}-{}", std::process::id());
        let path = std::env::temp_dir().join(folder);
        let _ = fs::remove_dir_all(&path);
        path
    }

    /// The templates name their own library in `main.rs` and `tests/ui.rs`.
    /// Those lines have to compile also when the app is called like one of
    /// the library's modules or like a crate of the toolchain.
    #[test]
    fn templates_find_their_library_under_any_accepted_name() {
        let work = scratch("library");
        fs::create_dir_all(&work).unwrap();
        fs::write(
            work.join("lib.rs"),
            "pub mod app {} pub mod menu {} pub struct State;",
        )
        .unwrap();
        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let compile = |arguments: &[&str]| {
            std::process::Command::new(&rustc)
                .args(["--edition=2021", "--emit=metadata", "--out-dir=."])
                .args(arguments)
                .current_dir(&work)
                .output()
                .unwrap()
        };
        let mut lines = 0;
        for name in ["my-app", "app", "menu", "ui", "core"] {
            assert_eq!(accepted(name, true), [true; 3], "{name}");
            let library = name.replace('-', "_");
            let built = compile(&["--crate-type=lib", "--crate-name", &library, "lib.rs"]);
            assert!(built.status.success(), "{name}: {built:?}");
            for file in template::TEMPLATES.iter().flat_map(|known| known.files) {
                for line in file.text.lines() {
                    if !file.path.ends_with(".rs") || !line.contains("{{crate_name}}") {
                        continue;
                    }
                    let line = template::render(line, &[("crate_name", &library)]).unwrap();
                    fs::write(work.join("main.rs"), format!("{line}\nfn main() {{}}\n")).unwrap();
                    let library = format!("{library}=lib{library}.rmeta");
                    let built = compile(&["--crate-name=program", "--extern", &library, "main.rs"]);
                    let messages = String::from_utf8_lossy(&built.stderr);
                    assert!(built.status.success(), "{name}: {line}\n{messages}");
                    lines += 1;
                }
            }
        }
        // Two lines in each of the two templates that have a library.
        assert_eq!(lines, 5 * 4);
        fs::remove_dir_all(&work).unwrap();
    }

    #[test]
    fn the_printed_folder_is_one_word_of_the_shell() {
        for (path, windows, other) in [
            ("my-app", "my-app", "my-app"),
            ("apps/über/my_app", "apps/über/my_app", "apps/über/my_app"),
            (r"E:\apps\my-app", r"E:\apps\my-app", r"'E:\apps\my-app'"),
            ("my apps/x", "\"my apps/x\"", "'my apps/x'"),
            ("O'Brien/x", "\"O'Brien/x\"", r"'O'\''Brien/x'"),
            ("a&b", "\"a&b\"", "'a&b'"),
        ] {
            assert_eq!(shell_word(path, true), windows);
            assert_eq!(shell_word(path, false), other);
        }
    }

    #[test]
    fn released_templates_require_matching_registry_packages() {
        let work = scratch("registry");
        for template in template::TEMPLATES {
            let directory = work.join(template.name);
            let options = NewOptions {
                name: "sample-app".to_owned(),
                template: template.name.to_owned(),
                framework_path: None,
                path: Some(directory.clone()),
            };
            create_from(&options, FrameworkSource::Registry).unwrap();
            let manifest = fs::read_to_string(directory.join("Cargo.toml")).unwrap();
            assert!(!manifest.contains("[patch"), "{manifest}");
            assert!(!directory.join("Cargo.lock").exists());
            let output = cargo::command()
                .args([
                    "metadata",
                    "--offline",
                    "--no-deps",
                    "--format-version",
                    "1",
                ])
                .current_dir(&directory)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            let data: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            let deps = data["packages"][0]["dependencies"].as_array().unwrap();
            let expected = match template.name {
                "minimal" => 1,
                "shadcn" => 3,
                _ => 2,
            };
            assert_eq!(deps.len(), expected);
            for dep in deps {
                assert_eq!(dep["req"], concat!("=", env!("CARGO_PKG_VERSION")));
                assert_eq!(
                    dep["source"],
                    "registry+https://github.com/rust-lang/crates.io-index"
                );
            }
            assert_eq!(
                deps.iter().any(|d| d["name"] == "div-components"),
                template.name == "shadcn"
            );
        }
        fs::remove_dir_all(work).unwrap();
    }

    /// An apostrophe is fine in a folder's name on every system.
    #[test]
    fn cargo_reads_the_manifests_of_a_checkout_in_any_folder() {
        let work = scratch("manifest");
        let checkout = work.join("O'Brien's é/div");
        write(
            &checkout.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/*\"]\n",
        )
        .unwrap();
        write(&checkout.join("Cargo.lock"), "version = 4\n").unwrap();
        for name in ["divui", "div-components"] {
            let package = checkout.join("crates").join(name);
            let manifest = format!("[package]\nname = \"{name}\"\nversion = \"0.0.0\"\n");
            write(&package.join("Cargo.toml"), &manifest).unwrap();
            write(&package.join("src/lib.rs"), "").unwrap();
        }
        for template in template::TEMPLATES {
            let directory = work.join(template.name);
            create(&NewOptions {
                name: "my-app".to_owned(),
                template: template.name.to_owned(),
                framework_path: Some(checkout.clone()),
                path: Some(directory.clone()),
            })
            .unwrap();
            let output = cargo::command()
                .args(["metadata", "--no-deps", "--format-version", "1"])
                .arg("--manifest-path")
                .arg(directory.join("Cargo.toml"))
                .output()
                .unwrap();
            let messages = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{}: {messages}", template.name);
            let metadata: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            let dependencies = metadata["packages"][0]["dependencies"].as_array().unwrap();
            let framework = dependencies
                .iter()
                .find(|dependency| dependency["name"] == "divui")
                .unwrap();
            assert_eq!(
                Path::new(framework["path"].as_str().unwrap()),
                cargo::canonical(&checkout)
                    .unwrap()
                    .join("crates")
                    .join("divui")
            );
        }
        fs::remove_dir_all(&work).unwrap();
    }

    #[test]
    fn example_ids_have_no_underscore() {
        assert_eq!(example_id("my_app-2"), "com.example.my-app-2");
        assert!(sample_values().contains(&("app_id", example_id("sample-app").as_str())));
    }

    #[test]
    fn framework_path_accepts_the_checkout_root() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let expected = cargo::canonical(root).unwrap();
        assert_eq!(framework_workspace(root).unwrap(), expected);
        assert!(framework_workspace(&root.join("crates")).is_err());
    }

    /// A new app below another Cargo project, as in a clone of this
    /// repository, is a package Cargo accepts.
    #[test]
    fn an_app_inside_another_workspace_is_its_own_workspace() {
        let outer = std::env::temp_dir().join(format!("div-new-{}", std::process::id()));
        let _ = fs::remove_dir_all(&outer);
        let manifest = outer.join("Cargo.toml");
        write(
            &manifest,
            "[workspace]\nresolver = \"2\"\nmembers = [\"apps/*\"]\n",
        )
        .unwrap();
        write(
            &outer.join("apps/other/Cargo.toml"),
            "[package]\nname = \"other\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .unwrap();
        write(&outer.join("apps/other/src/lib.rs"), "").unwrap();
        assert!(cargo::loads(&manifest));
        let new = |template: &str, path: PathBuf| {
            create(&NewOptions {
                name: format!("my-{template}"),
                template: template.to_owned(),
                framework_path: None,
                path: Some(path),
            })
            .unwrap()
        };
        for template in template::TEMPLATES {
            let created = new(template.name, outer.join(template.name));
            let app = cargo::app(Some(&created.directory.join("Cargo.toml")));
            assert!(app.is_ok(), "{}: {app:?}", template.name);
            assert_eq!(created.claimed_by, None);
        }

        // Cargo does not load a workspace that has another one as a member,
        // so `div new` names the workspace to change.
        let created = new("minimal", outer.join("apps/minimal"));
        assert!(cargo::app(Some(&created.directory.join("Cargo.toml"))).is_ok());
        assert!(!cargo::loads(&manifest));
        let claimed_by = created.claimed_by.expect("the outer workspace is named");
        assert_eq!(
            cargo::canonical(&claimed_by).unwrap(),
            cargo::canonical(&manifest).unwrap()
        );
        write(
            &manifest,
            "[workspace]\nresolver = \"2\"\nmembers = [\"apps/*\"]\nexclude = [\"apps/minimal\"]\n",
        )
        .unwrap();
        assert!(cargo::loads(&manifest));
        fs::remove_dir_all(&outer).unwrap();
    }

    #[test]
    fn existing_non_empty_directories_are_refused() {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(ensure_empty(manifest_dir).is_err());
        assert!(ensure_empty(&manifest_dir.join("does-not-exist")).is_ok());
    }
}
