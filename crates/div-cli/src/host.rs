//! The `doctor` checks that depend on the system: the libraries a Linux link
//! needs, and on Windows the compiler pairing, long paths and the stack an
//! app reserves. Also free disk space.

use std::path::Path;
use std::process::{Command, Stdio};

pub type CheckResult = std::result::Result<String, String>;

/// `(pkg-config name, Debian package, Fedora package)`.
const LINUX_LIBRARIES: &[(&str, &str, &str)] = &[
    ("fontconfig", "libfontconfig1-dev", "fontconfig-devel"),
    ("freetype2", "libfreetype-dev", "freetype-devel"),
    ("gl", "libgl1-mesa-dev", "mesa-libGL-devel"),
    ("egl", "libegl-dev", "mesa-libEGL-devel"),
    ("x11", "libx11-dev", "libX11-devel"),
    ("x11-xcb", "libx11-xcb-dev", "libX11-devel"),
    ("xcb", "libxcb1-dev", "libxcb-devel"),
    ("xkbcommon", "libxkbcommon-dev", "libxkbcommon-devel"),
    // A build does without this one, but no window opens without its library.
    (
        "xkbcommon-x11",
        "libxkbcommon-x11-dev",
        "libxkbcommon-x11-devel",
    ),
];

pub fn linux_packages() -> CheckResult {
    if output("pkg-config", &["--version"]).is_none() {
        return Err("pkg-config not found; install it with `sudo apt install pkg-config`".into());
    }
    let missing: Vec<_> = LINUX_LIBRARIES
        .iter()
        .filter(|(name, ..)| output("pkg-config", &["--exists", name]).is_none())
        .collect();
    linux_result(&missing)
}

fn linux_result(missing: &[&(&'static str, &'static str, &'static str)]) -> CheckResult {
    if missing.is_empty() {
        return Ok("development packages for the window and fonts".into());
    }
    let join = |pick: fn(&(&'static str, &'static str, &'static str)) -> &'static str| {
        let mut names: Vec<_> = missing.iter().map(|library| pick(library)).collect();
        names.dedup();
        names.join(" ")
    };
    Err(format!(
        "development packages are missing; run `sudo apt install {}` (Fedora: `sudo dnf install {}`)",
        join(|library| library.1),
        join(|library| library.2),
    ))
}

/// The standard output of a command that succeeded.
pub fn output(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// The clang that Skia's build uses: on `PATH`, or on Windows in the
/// directory rust-skia also searches, `LLVM_HOME` or LLVM's default.
pub fn clang(program: &str) -> std::path::PathBuf {
    if cfg!(windows) {
        let home = std::env::var_os("LLVM_HOME")
            .map_or_else(|| r"C:\Program Files\LLVM".into(), std::path::PathBuf::from);
        let installed = home.join("bin").join(format!("{program}.exe"));
        if installed.is_file() {
            return installed;
        }
    }
    program.into()
}

/// Compile a file that includes the C++ standard library, as Skia's build
/// does. A clang older than the installed MSVC library stops here. `studio`
/// is the Visual Studio installation; like rust-skia, the check names its
/// newest toolset, because clang does not find every installation itself.
pub fn clang_reads_msvc(studio: Option<&str>) -> CheckResult {
    const PROBE: &str = "#include <cstdio>\n#include <vector>\nint main() { std::vector<int> v{1}; std::printf(\"%d\", v[0]); }\n";
    let file = std::env::temp_dir().join(format!("div-doctor-{}.cpp", std::process::id()));
    std::fs::write(&file, PROBE)
        .map_err(|error| format!("cannot write {}: {error}", file.display()))?;
    let mut command = Command::new(clang("clang++"));
    command
        .args(["-std=c++17", "-fsyntax-only"])
        .arg(&file)
        .stdin(Stdio::null());
    if std::env::var_os("VCToolsInstallDir").is_none() {
        if let Some(toolset) = studio.and_then(newest_toolset) {
            command.env("VCToolsInstallDir", toolset);
        }
    }
    let result = command.output();
    // A leftover file in the temporary directory changes nothing.
    let _ = std::fs::remove_file(&file);
    match result {
        Ok(output) if output.status.success() => {
            Ok("clang compiles the MSVC standard library".into())
        }
        Ok(output) => Err(format!(
            "clang cannot compile the MSVC standard library ({}); update LLVM, or install an MSVC toolset it supports",
            first_error(&String::from_utf8_lossy(&output.stderr))
        )),
        Err(_) => Err("clang++ not found; install LLVM, or set LLVM_HOME to it".into()),
    }
}

/// The newest MSVC toolset of a Visual Studio installation.
fn newest_toolset(studio: &str) -> Option<std::path::PathBuf> {
    let toolsets = Path::new(studio).join(r"VC\Tools\MSVC");
    std::fs::read_dir(toolsets)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .max()
}

fn first_error(diagnostics: &str) -> &str {
    diagnostics
        .lines()
        .find(|line| line.contains("error"))
        .unwrap_or("no message")
        .trim()
}

pub fn long_paths() -> CheckResult {
    match output("git", &["config", "--get", "core.longpaths"]) {
        Some(value) if value == "true" => Ok("git accepts long paths".into()),
        _ => Err("fetching Skia can exceed Windows' path limit; run `git config --global core.longpaths true`".into()),
    }
}

/// Whether the app in the current directory reserves more than Windows'
/// 1 MiB main-thread stack. `None` outside an app that uses Div.
pub fn stack_reserve() -> Option<CheckResult> {
    let manifest = std::fs::read_to_string("Cargo.toml").ok()?;
    if !manifest.contains("divui") {
        return None;
    }
    Some(stack_of(&manifest, Path::new(".")))
}

fn stack_of(manifest: &str, app: &Path) -> CheckResult {
    let script = manifest
        .lines()
        .find_map(|line| line.trim().strip_prefix("build = "))
        .map_or("build.rs", |value| value.trim().trim_matches('"'));
    let reserves = [script, ".cargo/config.toml"].iter().any(|file| {
        std::fs::read_to_string(app.join(file))
            .is_ok_and(|text| text.contains("/STACK:") || text.contains("--stack"))
    });
    if reserves {
        Ok("the app reserves its own main-thread stack".into())
    } else {
        Err("Windows gives the main thread 1 MiB, which a debug build of a large screen overflows; add a build.rs that prints `cargo:rustc-link-arg-bins=/STACK:8388608` (`div new` writes one)".into())
    }
}

/// Space a first build of Skia and an app should have, in GiB. A rough
/// margin, not a measured minimum.
const WANTED_GIB: u64 = 15;

/// Free space on the current directory's drive, or `None` if it cannot be
/// read.
pub fn free_disk() -> Option<CheckResult> {
    let bytes = if cfg!(windows) {
        output(
            "powershell",
            &[
                "-NoProfile",
                "-Command",
                "(Get-PSDrive -Name (Get-Location).Drive.Name).Free",
            ],
        )?
        .parse()
        .ok()?
    } else {
        df_available(&output("df", &["-Pk", "."])?)?
    };
    Some(disk_result(bytes))
}

/// The available bytes in `df -Pk` output.
fn df_available(text: &str) -> Option<u64> {
    let kib: u64 = text
        .lines()
        .nth(1)?
        .split_whitespace()
        .nth(3)?
        .parse()
        .ok()?;
    kib.checked_mul(1024)
}

fn disk_result(bytes: u64) -> CheckResult {
    let gib = bytes >> 30;
    if gib >= WANTED_GIB {
        Ok(format!("{gib} GiB free here"))
    } else {
        Err(format!(
            "only {gib} GiB free here; a first build compiles Skia and may need {WANTED_GIB} GiB"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_libraries_name_their_packages() {
        assert!(linux_result(&[]).is_ok());
        let missing = linux_result(&[&LINUX_LIBRARIES[4], &LINUX_LIBRARIES[5]]).unwrap_err();
        assert!(missing.contains("sudo apt install libx11-dev libx11-xcb-dev"));
        assert!(missing.contains("sudo dnf install libX11-devel`"));
    }

    #[test]
    fn df_output_and_disk_margin() {
        let text = "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/sda 100 1 20971520 1% /";
        assert_eq!(df_available(text), Some(20 << 30));
        assert!(disk_result(20 << 30).is_ok());
        assert!(disk_result(1 << 30).is_err());
    }

    #[test]
    fn a_generated_app_reserves_its_stack() {
        let template = Path::new(env!("CARGO_MANIFEST_DIR")).join("templates/minimal");
        // The system gives process ids out again, and the folder stays.
        let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let build =
            std::env::temp_dir().join(format!("div-cli-stack-{}-{now}", std::process::id()));
        std::fs::create_dir_all(&build).unwrap();
        assert!(stack_of("divui", &build).is_err());
        std::fs::copy(template.join("build.rs.tmpl"), build.join("build.rs")).unwrap();
        assert!(stack_of("divui", &build).is_ok());
    }
}
