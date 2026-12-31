//! `div doctor`: check what a first build needs and say how to get what is
//! missing. A warning is not an error. Nothing is changed.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::Result;

/// Oldest Rust the framework supports (the workspace `rust-version`).
const MIN_RUST: (u32, u32) = (1, 87);

struct Check {
    name: &'static str,
    result: std::result::Result<String, String>,
    /// A failure that may not stop a build.
    optional: bool,
}

impl Check {
    fn required(name: &'static str, result: std::result::Result<String, String>) -> Self {
        Self {
            name,
            result,
            optional: false,
        }
    }

    fn warning(name: &'static str, result: std::result::Result<String, String>) -> Self {
        Self {
            name,
            result,
            optional: true,
        }
    }
}

pub fn run() -> Result<()> {
    let checks = checks();
    let mut missing = 0;
    for check in &checks {
        match &check.result {
            Ok(found) => println!("  ok       {:<10} {found}", check.name),
            Err(fix) if check.optional => println!("  warning  {:<10} {fix}", check.name),
            Err(fix) => {
                missing += 1;
                println!("  missing  {:<10} {fix}", check.name);
            }
        }
    }
    if missing == 0 {
        println!("\nEverything needed to build Div apps was found.");
        Ok(())
    } else {
        Err(format!("{missing} required tool(s) missing"))
    }
}

fn checks() -> Vec<Check> {
    // In an app's folder, its own settings count.
    let app = app_here();
    // Elsewhere, those that a new app here would have.
    let new_app = std::env::current_dir().unwrap_or_default().join("my-app");
    let skia = match &app {
        Some(app) => crate::skia_route::expected_in(app),
        None => crate::skia_route::expected(&new_app, false),
    };
    let compiled = skia.is_err();

    let mut checks = vec![
        Check::required("system", crate::host::system()),
        Check::required("rustc", rustc()),
        // Either way an app gets its Skia.
        Check::required(
            "skia",
            Ok(match &skia {
                Ok(found) => found.clone(),
                Err(reason) => format!("compiled from source: {reason}"),
            }),
        ),
    ];
    if compiled || cfg!(div_checkout) {
        checks.push(Check::required(
            "git",
            version_of("git", &["--version"], how_to_get("git")),
        ));
    }
    if compiled {
        checks.extend(skia_tools());
    }
    if cfg!(all(windows, target_arch = "aarch64")) && !compiled {
        // The minimal template works without LLVM. The default app uses ring.
        checks.push(Check::warning(
            "clang",
            version_of(
                "clang",
                &["--version"],
                "Windows ARM64 networking apps need clang for ring. Install ARM64 LLVM and add its bin folder to PATH",
            ),
        ));
    }
    if cfg!(windows) {
        let studio = msvc();
        if compiled {
            let reads = crate::host::clang_reads_msvc(studio.as_deref().ok());
            checks.push(Check::required("msvc-stl", reads));
        }
        checks.push(Check::required("msvc", studio));
        checks.push(Check::warning("long paths", crate::host::long_paths()));
        if compiled {
            if let Some(length) = path_length(app.as_ref(), &new_app) {
                checks.push(length);
            }
        }
        if let Some(stack) = crate::host::stack_reserve() {
            checks.push(Check::warning("stack", stack));
        }
    }
    if cfg!(target_os = "linux") {
        checks.push(Check::required(
            "cc",
            version_of("cc", &["--version"], how_to_get("cc")),
        ));
        checks.push(Check::required("libraries", crate::host::linux_packages()));
        if let Some(window) = crate::host::window_libraries() {
            checks.push(Check::warning("window", window));
        }
    }
    if cfg!(target_os = "macos") {
        checks.push(Check::required("xcode", crate::xcode::developer_folder()));
        checks.push(Check::warning("windows", crate::xcode::windows()));
    }
    if let Some(disk) = crate::host::free_disk(compiled) {
        checks.push(Check::warning("disk", disk));
    }
    checks
}

/// What only compiling Skia needs.
fn skia_tools() -> Vec<Check> {
    vec![
        Check::required(
            "python",
            version_of("python3", &["--version"], "")
                .or_else(|_| version_of("python", &["--version"], ""))
                .map_err(|_| how_to_get("python").into()),
        ),
        Check::required(
            "ninja",
            version_of("ninja", &["--version"], how_to_get("ninja")),
        ),
        Check::required(
            "clang",
            version_of(
                &crate::host::clang("clang").to_string_lossy(),
                &["--version"],
                how_to_get("clang"),
            ),
        ),
        Check::required("libclang", libclang()),
    ]
}

/// The app in the current folder, if it uses Div.
fn app_here() -> Option<crate::cargo::App> {
    let manifest = std::fs::read_to_string("Cargo.toml").ok()?;
    if !manifest.contains("divui") {
        return None;
    }
    crate::cargo::app(None).ok()
}

/// Whether Skia can be compiled as deep as this: a missing thing for the app
/// here, and a warning for a folder where a project may never be.
fn path_length(app: Option<&crate::cargo::App>, new_app: &Path) -> Option<Check> {
    let home = crate::cargo::home()?;
    let result = |folder: &Path| crate::path_length::check(folder, "release", &home);
    Some(match app {
        Some(app) => Check::required("path", result(&app.target_folder)),
        None => Check::warning("path", result(&crate::cargo::target_folder_of(new_app)?)),
    })
}

/// What the getting-started guide says to do for a missing tool on this
/// system.
fn how_to_get(tool: &str) -> &'static str {
    how_to_get_on(tool, std::env::consts::OS)
}

fn how_to_get_on(tool: &str, os: &str) -> &'static str {
    match (tool, os) {
        ("git" | "clang" | "libclang", "macos") => crate::xcode::FIX,
        ("python", "macos") => {
            "run `xcode-select --install`: Xcode's command line tools bring Python 3, and Skia's \
             build scripts need it"
        }
        ("ninja", "macos") => {
            "run `python3 -m pip install ninja` and put the folder it installs to on PATH, or run \
             `brew install ninja`; Skia builds with it"
        }
        ("git", "windows") => "install Git from https://git-scm.com",
        ("cc", _) => {
            "run `sudo apt install build-essential` (Fedora: `sudo dnf install gcc-c++`); Rust links programs with it"
        }
        ("git", _) => "run `sudo apt install git` (Fedora: `sudo dnf install git`)",
        ("python", "windows") => {
            "install Python 3 from https://www.python.org/downloads/ with \"Add python.exe to PATH\"; \
             Skia's build scripts need it"
        }
        ("python", _) => {
            "run `sudo apt install python3` (Fedora: `sudo dnf install python3`); Skia's build scripts need it"
        }
        ("ninja", "windows") => "run `python -m pip install ninja`; Skia builds with it",
        ("ninja", _) => {
            "run `sudo apt install ninja-build` (Fedora: `sudo dnf install ninja-build`); Skia builds with it"
        }
        ("clang" | "libclang", "windows") if crate::host::architecture() == "aarch64" => {
            "install ARM64 LLVM (clang-cl and libclang.dll) from https://github.com/llvm/llvm-project/releases"
        }
        ("clang" | "libclang", "windows") => {
            "install LLVM from https://github.com/llvm/llvm-project/releases; Skia and its Rust bindings need it"
        }
        ("clang", _) => {
            "run `sudo apt install clang` (Fedora: `sudo dnf install clang`); Skia and its Rust bindings need it"
        }
        ("libclang", _) => {
            "run `sudo apt install libclang-dev` (Fedora: `sudo dnf install clang-devel`)"
        }
        _ => "install it",
    }
}

/// The first line a tool prints for `args`, or `fix` if it cannot run.
fn version_of(program: &str, args: &[&str], fix: &str) -> std::result::Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|_| fix.to_owned())?;
    if !output.status.success() {
        return Err(fix.to_owned());
    }
    let text = if output.stdout.is_empty() {
        output.stderr
    } else {
        output.stdout
    };
    Ok(String::from_utf8_lossy(&text)
        .lines()
        .next()
        .unwrap_or_default()
        .trim()
        .to_owned())
}

fn rustc() -> std::result::Result<String, String> {
    let version = version_of(
        "rustc",
        &["--version"],
        crate::arm::rust(std::env::consts::OS, crate::host::architecture()),
    )?;
    match parse_rust_version(&version) {
        Some(found) if found >= MIN_RUST => Ok(version),
        Some(_) => Err(format!(
            "{version} is older than {}.{}; run `rustup update`",
            MIN_RUST.0, MIN_RUST.1
        )),
        None => Err(format!("cannot read the version in `{version}`")),
    }
}

/// `(major, minor)` from `rustc --version` output such as
/// `rustc 1.94.1 (e408947bf 2026-03-25)`.
fn parse_rust_version(text: &str) -> Option<(u32, u32)> {
    let version = text.split_whitespace().nth(1)?;
    let mut parts = version.split(['.', '-']);
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

/// rust-skia's bindgen loads libclang from `LIBCLANG_PATH` or a default
/// location.
fn libclang() -> std::result::Result<String, String> {
    let file = if cfg!(windows) {
        "libclang.dll"
    } else if cfg!(target_os = "macos") {
        crate::xcode::LIBCLANG
    } else {
        "libclang.so"
    };
    let mut candidates: Vec<PathBuf> = std::env::var_os("LIBCLANG_PATH")
        .map(PathBuf::from)
        .into_iter()
        .collect();
    if cfg!(windows) {
        candidates.push(PathBuf::from(r"C:\Program Files\LLVM\bin"));
    } else if cfg!(target_os = "macos") {
        let developer = crate::xcode::developer_folder().ok();
        candidates.extend(crate::xcode::libclang_folders(developer.as_deref()));
    } else {
        candidates.extend(
            (14..=22)
                .rev()
                .map(|version| PathBuf::from(format!("/usr/lib/llvm-{version}/lib"))),
        );
        candidates.push(PathBuf::from("/usr/lib64"));
        candidates.push(PathBuf::from("/usr/lib"));
    }
    let directory = candidates
        .iter()
        .find(|directory| has_libclang(directory, file))
        .ok_or_else(|| {
            format!(
                "{file} not found; {}. If it is in another folder, set LIBCLANG_PATH to that folder",
                how_to_get("libclang")
            )
        })?;
    if cfg!(windows) {
        let dll = directory.join(file);
        let expected = crate::host::architecture();
        if let Some(found) = std::fs::File::open(&dll)
            .ok()
            .and_then(crate::arm::dll_arch)
        {
            if found != expected {
                return Err(format!(
                    "{} is {found}. The active Rust build needs {expected}. Set LIBCLANG_PATH to the matching LLVM bin folder",
                    dll.display()
                ));
            }
        }
    }
    Ok(directory.display().to_string())
}

fn has_libclang(directory: &Path, file: &str) -> bool {
    directory.join(file).is_file()
        || std::fs::read_dir(directory).is_ok_and(|entries| {
            entries.flatten().any(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(&format!("{file}."))
            })
        })
}

/// The MSVC C++ build tools, found through Visual Studio's installer.
pub fn msvc() -> std::result::Result<String, String> {
    let (component, fix) = crate::arm::msvc(crate::host::architecture());
    let vswhere =
        Path::new(r"C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe");
    let output = Command::new(vswhere)
        .args([
            "-latest",
            "-products",
            "*",
            "-requires",
            component,
            "-property",
            "installationPath",
        ])
        .output()
        .map_err(|_| fix.to_owned())?;
    let path = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if output.status.success() && !path.is_empty() {
        Ok(path)
    } else {
        Err(fix.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_versions_are_read_from_rustc_output() {
        assert_eq!(
            parse_rust_version("rustc 1.94.1 (e408947bf 2026-03-25)"),
            Some((1, 94))
        );
        assert_eq!(parse_rust_version("rustc 1.87.0-nightly"), Some((1, 87)));
        assert_eq!(parse_rust_version("rustc"), None);
        assert!((1, 86) < MIN_RUST && (1, 87) >= MIN_RUST);
    }

    /// The packages and addresses of the messages are the guide's.
    #[test]
    fn a_missing_tool_gets_the_command_of_the_getting_started_guide() {
        let guide = include_str!("../../../site/src/content/docs/docs/getting-started.md");
        let (_, rest) = guide
            .split_once("### Windows")
            .expect("Windows prerequisites");
        let (windows, linux) = rest.split_once("### Linux").expect("Linux prerequisites");
        let (linux, _) = linux.split_once("## ").expect("end of prerequisites");
        // The tools that only compiling Skia needs have a section of their own.
        let (_, rest) = guide
            .split_once("\n## Compiling Skia yourself")
            .expect("the getting-started guide needs its Skia source-build section");
        let (windows_skia, linux_skia) = rest
            .split_once("On Debian or Ubuntu")
            .expect("Linux Skia packages");
        let (linux_skia, _) = linux_skia.split_once("\n## ").expect("end of Skia section");
        for (windows, linux, tool, on_windows, package) in [
            (windows, linux, "git", "https://git-scm.com", "git"),
            (
                windows_skia,
                linux_skia,
                "python",
                "https://www.python.org/downloads/",
                "python3",
            ),
            (
                windows_skia,
                linux_skia,
                "ninja",
                "python -m pip install ninja",
                "ninja-build",
            ),
            (
                windows_skia,
                linux_skia,
                "clang",
                "https://github.com/llvm/llvm-project/releases",
                "clang",
            ),
            (
                windows_skia,
                linux_skia,
                "libclang",
                "https://github.com/llvm/llvm-project/releases",
                "libclang-dev",
            ),
        ] {
            assert!(
                how_to_get_on(tool, "windows").contains(on_windows),
                "{tool}"
            );
            assert!(windows.contains(on_windows), "{tool}");
            let command = format!("`sudo apt install {package}`");
            assert!(how_to_get_on(tool, "linux").contains(&command), "{tool}");
            let mut words = linux.split_whitespace();
            assert!(words.any(|word| word == package), "{tool}: {package}");
            // A Mac has no apt.
            let on_macos = how_to_get_on(tool, "macos");
            assert!(on_macos.contains("run `"), "{tool}");
            assert!(!on_macos.contains("sudo"), "{tool}");
        }
        assert!(how_to_get_on("cc", "linux").contains("build-essential"));
        assert!(linux.contains(" build-essential "));
    }

    #[test]
    fn the_running_toolchain_passes_the_rust_check() {
        assert!(rustc().is_ok());
    }
}
