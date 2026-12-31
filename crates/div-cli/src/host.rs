//! The `doctor` checks that depend on the system: the libraries a Linux link
//! needs, and on Windows the compiler pairing, long paths and the stack an
//! app reserves. Also free disk space.

use std::path::Path;
use std::process::{Command, Stdio};

pub type CheckResult = std::result::Result<String, String>;

/// Windows on ARM can run an x64 copy of `div` with native ARM64 Cargo, or
/// the reverse. Choose the same native profile as Skia's archive lookup.
pub fn architecture() -> &'static str {
    native_arch(std::env::consts::OS, crate::cargo::host().as_deref().ok())
        .unwrap_or(std::env::consts::ARCH)
}

fn native_arch(os: &str, host: Option<&str>) -> Option<&'static str> {
    match (os, host?) {
        ("windows", "aarch64-pc-windows-msvc") | ("linux", "aarch64-unknown-linux-gnu") => {
            Some("aarch64")
        }
        ("windows", "x86_64-pc-windows-msvc") | ("linux", "x86_64-unknown-linux-gnu") => {
            Some("x86_64")
        }
        _ => None,
    }
}

/// Whether Div builds and runs on this system at all.
pub fn system() -> CheckResult {
    system_result(std::env::consts::OS, architecture())
}

fn system_result(os: &str, arch: &str) -> CheckResult {
    match (os, arch) {
        ("windows", "x86_64") => Ok("Windows, 64-bit x86".into()),
        ("linux", "x86_64") => Ok("Linux, 64-bit x86".into()),
        ("windows", "aarch64") => Ok(crate::arm::WINDOWS.into()),
        ("linux", "aarch64") => Ok(crate::arm::LINUX.into()),
        ("windows" | "linux", _) => Err(format!(
            "Div needs x64 or ARM64. This Rust compiles for {arch}"
        )),
        ("macos", "aarch64") => Ok("macOS on Apple silicon".into()),
        ("macos", _) => Err(format!(
            "on macOS Div is written for Apple silicon only; this Rust compiles for {arch}"
        )),
        _ => Err(format!(
            "Div runs on Windows, Linux and macOS. This system is {os}"
        )),
    }
}

/// `(pkg-config name, Debian package, Fedora package)`.
const LINUX_LIBRARIES: &[(&str, &str, &str)] = &[
    ("fontconfig", "libfontconfig1-dev", "fontconfig-devel"),
    ("freetype2", "libfreetype-dev", "freetype-devel"),
    ("gl", "libgl1-mesa-dev", "mesa-libGL-devel"),
    ("egl", "libegl-dev", "mesa-libEGL-devel"),
    ("x11", "libx11-dev", "libX11-devel"),
    ("xcb", "libxcb1-dev", "libxcb-devel"),
];

/// `(library, Debian package, Fedora package)`: what an app loads when it
/// opens its first window. A build and the tests do without them.
const WINDOW_LIBRARIES: &[(&str, &str, &str)] = &[
    ("libX11.so.6", "libx11-6", "libX11"),
    ("libX11-xcb.so.1", "libx11-xcb1", "libX11-xcb"),
    ("libXcursor.so.1", "libxcursor1", "libXcursor"),
    ("libXi.so.6", "libxi6", "libXi"),
    ("libxkbcommon.so.0", "libxkbcommon0", "libxkbcommon"),
    (
        "libxkbcommon-x11.so.0",
        "libxkbcommon-x11-0",
        "libxkbcommon-x11",
    ),
];

/// Whether an app could open a window here, as far as its libraries go.
/// `None` if this system does not list its libraries.
pub fn window_libraries() -> Option<CheckResult> {
    // Debian has `ldconfig` outside a user's `PATH`.
    let known = ["ldconfig", "/sbin/ldconfig", "/usr/sbin/ldconfig"]
        .iter()
        .find_map(|program| output(program, &["-p"]))?;
    Some(window_result(&known))
}

/// `known` is what `ldconfig -p` prints: a library's name first in each line.
fn window_result(known: &str) -> CheckResult {
    let has = |library: &str| {
        known
            .lines()
            .any(|line| line.split_whitespace().next() == Some(library))
    };
    let missing: Vec<_> = WINDOW_LIBRARIES
        .iter()
        .filter(|(library, ..)| !has(library))
        .collect();
    if missing.is_empty() {
        return Ok("the libraries a window loads".into());
    }
    let join = |pick: fn(&(&'static str, &'static str, &'static str)) -> &'static str| {
        let names: Vec<_> = missing.iter().map(|library| pick(library)).collect();
        names.join(" ")
    };
    Err(format!(
        "apps build, but no window opens without {}; run `sudo apt install {}` (Fedora: `sudo dnf install {}`)",
        join(|library| library.0),
        join(|library| library.1),
        join(|library| library.2),
    ))
}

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
        return Ok("the development packages a build links with".into());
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

/// The version of the C library that programs link with here.
pub fn glibc_version() -> Option<crate::archive::Version> {
    // `glibc 2.39`
    let text = output("getconf", &["GNU_LIBC_VERSION"])?;
    crate::archive::version(text.strip_prefix("glibc")?)
}

/// The version of the MSVC toolset that Rust links with here: the one of a
/// developer prompt, else Visual Studio's default.
pub fn msvc_version() -> Option<crate::archive::Version> {
    if let Ok(version) = std::env::var("VCToolsVersion") {
        return crate::archive::version(&version);
    }
    let studio = crate::doctor::msvc().ok()?;
    let default = r"VC\Auxiliary\Build\Microsoft.VCToolsVersion.default.txt";
    match std::fs::read_to_string(Path::new(&studio).join(default)) {
        Ok(version) => crate::archive::version(&version),
        Err(_) => crate::archive::version(newest_toolset(&studio)?.file_name()?.to_str()?),
    }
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

/// The same where Skia comes finished: an app's folder had 5 GB after the
/// first build, and Cargo's home folder has another 2.
const WANTED_GIB_FINISHED: u64 = 8;

/// Free space on the current directory's drive, or `None` if it cannot be
/// read. More is needed if Skia is `compiled`.
pub fn free_disk(compiled: bool) -> Option<CheckResult> {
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
    Some(disk_result(bytes, compiled))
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

fn disk_result(bytes: u64, compiled: bool) -> CheckResult {
    let gib = bytes >> 30;
    let (wanted, why) = if compiled {
        (WANTED_GIB, "a first build compiles Skia and")
    } else {
        (WANTED_GIB_FINISHED, "a first build")
    };
    if gib >= wanted {
        Ok(format!("{gib} GiB free here"))
    } else {
        Err(format!(
            "only {gib} GiB free here; {why} may need {wanted} GiB"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cargo_selects_the_apps_architecture() {
        for (os, suffix) in [
            ("windows", "pc-windows-msvc"),
            ("linux", "unknown-linux-gnu"),
        ] {
            for arch in ["aarch64", "x86_64"] {
                let host = format!("{arch}-{suffix}");
                let selected = native_arch(os, Some(&host)).unwrap();
                assert_eq!(selected, arch);
                let flags = crate::skia::gn_args_on(os, selected);
                assert_eq!(flags.contains("-msse3"), arch == "x86_64");
            }
        }
        assert_eq!(
            native_arch("windows", Some("aarch64-unknown-linux-gnu")),
            None
        );
        assert_eq!(native_arch("linux", Some("aarch64-apple-darwin")), None);
        assert_eq!(native_arch("windows", None), None);
    }

    #[test]
    fn systems_without_a_div_are_told_before_a_long_build() {
        assert!(system_result("windows", "x86_64").is_ok());
        assert!(system_result("linux", "x86_64").is_ok());
        assert!(system_result("windows", "aarch64")
            .unwrap()
            .contains("aarch64-pc-windows-msvc"));
        assert!(system_result("linux", "aarch64")
            .unwrap()
            .contains("aarch64-unknown-linux-gnu"));
        // What is missing there is a warning of its own (xcode.rs).
        assert!(system_result("macos", "aarch64").is_ok());
        for (os, arch, reason) in [
            ("macos", "x86_64", "Apple silicon only"),
            ("linux", "arm", "compiles for arm"),
            ("windows", "arm", "compiles for arm"),
            ("windows", "x86", "compiles for x86"),
            ("freebsd", "x86_64", "This system is freebsd"),
        ] {
            let error = system_result(os, arch).unwrap_err();
            assert!(error.contains(reason), "{error}");
        }
        assert!(crate::skia::GN_ARGS.contains("-msse3"));
        assert!(crate::skia::WINDOWS_GN_ARGS.contains("-msse3"));
        assert!(!crate::skia::MACOS_GN_ARGS.contains("-msse3"));
    }

    #[test]
    fn missing_libraries_name_their_packages() {
        assert!(linux_result(&[]).is_ok());
        let missing = linux_result(&[&LINUX_LIBRARIES[4], &LINUX_LIBRARIES[5]]).unwrap_err();
        assert!(missing.contains("sudo apt install libx11-dev libxcb1-dev"));
        assert!(missing.contains("sudo dnf install libX11-devel libxcb-devel`"));
    }

    #[test]
    fn a_window_needs_libraries_a_build_does_not() {
        let line = |library: &str| format!("\t{library} (libc6,x86-64) => /lib/{library}\n");
        let all: String = WINDOW_LIBRARIES.iter().map(|row| line(row.0)).collect();
        assert!(window_result(&all).is_ok());
        // The other of the two names that begin alike does not count.
        let without = all.replace(&line("libxkbcommon-x11.so.0"), "");
        let error = window_result(&without).unwrap_err();
        assert!(error.contains("no window opens without libxkbcommon-x11.so.0;"));
        assert!(error.contains("`sudo apt install libxkbcommon-x11-0`"));
        assert!(error.contains("`sudo dnf install libxkbcommon-x11`"));
        let error = window_result("6 libs found in cache\n").unwrap_err();
        assert!(error.contains("libx11-6 libx11-xcb1 libxcursor1 libxi6 libxkbcommon0"));
    }

    /// The guide's packages bring each of these libraries: `-dev` packages
    /// need the library they are for.
    #[test]
    fn the_guide_installs_what_a_window_needs() {
        let guide = include_str!("../../../site/src/content/docs/docs/getting-started.md");
        let (_, linux) = guide.split_once("### Linux").unwrap();
        let (linux, _) = linux.split_once("## 1.").unwrap();
        let packages: Vec<&str> = linux.split_whitespace().collect();
        for (package, development) in [
            ("libx11-6", "libx11-dev"),
            ("libx11-xcb1", "libx11-xcb-dev"),
            ("libxcursor1", "libxcursor1"),
            ("libxi6", "libxi6"),
            ("libxkbcommon0", "libxkbcommon-dev"),
            ("libxkbcommon-x11-0", "libxkbcommon-x11-dev"),
        ] {
            assert!(WINDOW_LIBRARIES.iter().any(|row| row.1 == package));
            assert!(packages.contains(&development), "{development}");
        }
        for (_, package, _) in LINUX_LIBRARIES {
            assert!(packages.contains(package), "{package}");
        }
    }

    #[test]
    fn df_output_and_disk_margin() {
        let text = "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/sda 100 1 20971520 1% /";
        assert_eq!(df_available(text), Some(20 << 30));
        assert!(disk_result(20 << 30, true).is_ok());
        assert!(disk_result(10 << 30, true).is_err());
        assert!(disk_result(10 << 30, false).is_ok());
        assert!(disk_result(1 << 30, false).is_err());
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
