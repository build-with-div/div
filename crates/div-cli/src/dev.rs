//! `div dev`: build and run the app, then rebuild and restart it when its
//! sources change. A failed build leaves the running app alone.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::args::DevOptions;
use crate::cargo::{self, Build};
use crate::skia_route::{self, Plan};
use crate::watch::Watcher;
use crate::Result;

/// The runtime exits through its normal path when this is set and stdin
/// closes (`div-platform`'s `DEV_ENV`).
const DEV_ENV: &str = "DIV_DEV";
/// How long an app gets to exit after stdin closes before it is killed.
const STOP_GRACE: Duration = Duration::from_secs(2);
/// How many copies of one program may run at a time on Windows.
const MAX_COPIES: u32 = 32;

pub fn run(options: &DevOptions) -> Result<()> {
    let app = cargo::app(options.manifest_path.as_deref())?;
    let route = skia_route::prepare(&Plan::new(&app, options.release), || {
        skia_route::used_by(&app.manifest_path, false)
    })?;
    skia_route::report(&route);
    let bin = app.bin(options.bin.as_deref())?;
    let watcher = Watcher::new(watched_paths(app.directory(), &app.assets, &app.watch));
    let build = Build {
        app: &app,
        bin: &bin,
        release: options.release,
        locked: false,
    };

    let mut running: Option<Child> = None;
    loop {
        // Snapshot before building: a save during the build triggers one
        // more build as soon as this one ends.
        let sources = watcher.snapshot();
        let started = Instant::now();
        let built = cargo::build(&build).and_then(|built| program(&built.executable));
        match built {
            Ok(executable) => {
                if let Some(child) = running.take() {
                    stop(child);
                }
                eprintln!(
                    "div: built in {:.1}s, starting {}",
                    started.elapsed().as_secs_f64(),
                    executable.display()
                );
                running = Some(start(&executable, app.directory(), options)?);
            }
            Err(error) => {
                eprintln!("div: {error}; waiting for changes");
            }
        }
        watcher.wait_for_change(&sources, || report_end(&mut running));
        eprintln!("div: change detected, rebuilding");
    }
}

/// Say once that the app has ended by itself: its window was closed, or it
/// failed. Without this `div dev` looks as if it hangs.
fn report_end(running: &mut Option<Child>) {
    let Some(child) = running else {
        return;
    };
    if let Ok(Some(status)) = child.try_wait() {
        eprintln!("div: the app ended ({status}); it starts again at your next change, Ctrl+C ends `div dev`");
        *running = None;
    }
}

fn watched_paths(directory: &Path, assets: &Path, extra: &[PathBuf]) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = ["src", "build.rs", "Cargo.toml"]
        .iter()
        .map(|path| directory.join(path))
        .collect();
    paths.push(directory.join(assets));
    paths.extend(extra.iter().map(|path| directory.join(path)));
    paths
}

/// The file to start for the executable Cargo built.
///
/// Windows locks the file of a running program, and Cargo replaces its
/// executable on every build. So that the app can stay open during a build,
/// it runs from a copy there. Elsewhere it runs from Cargo's own file.
fn program(executable: &Path) -> Result<PathBuf> {
    if cfg!(windows) {
        copy_beside(executable)
    } else {
        Ok(executable.to_path_buf())
    }
}

/// Copy `app.exe` to `app.dev-1.exe`, or to the next number when that copy is
/// running. The copy is in the same folder, where the app finds the DLLs and
/// files a build script put next to it. A copy that no longer runs is
/// replaced, so one session leaves at most two.
fn copy_beside(executable: &Path) -> Result<PathBuf> {
    let mut number = 1;
    loop {
        let copy = executable.with_extension(format!("dev-{number}.exe"));
        match fs::copy(executable, &copy) {
            Ok(_) => return Ok(copy),
            Err(error) if in_use(&error) && number < MAX_COPIES => number += 1,
            Err(error) => {
                return Err(format!(
                    "cannot copy {} to {}: {error}",
                    executable.display(),
                    copy.display()
                ))
            }
        }
    }
}

/// Whether Windows refused to write a file because a program runs from it or
/// has it open.
fn in_use(error: &std::io::Error) -> bool {
    const ERROR_ACCESS_DENIED: i32 = 5;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    const ERROR_USER_MAPPED_FILE: i32 = 1224;
    matches!(
        error.raw_os_error(),
        Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION | ERROR_USER_MAPPED_FILE)
    )
}

fn start(executable: &Path, directory: &Path, options: &DevOptions) -> Result<Child> {
    Command::new(executable)
        .args(&options.app_args)
        .current_dir(directory)
        .env(DEV_ENV, "1")
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|error| format!("cannot start {}: {error}", executable.display()))
}

/// Close the app's stdin so it exits through its normal path; kill it if it
/// has not exited after a grace period.
fn stop(mut child: Child) {
    drop(child.stdin.take());
    let deadline = Instant::now() + STOP_GRACE;
    while Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => return,
            Ok(None) => thread::sleep(Duration::from_millis(25)),
        }
    }
    eprintln!("div: the app did not exit within {STOP_GRACE:?}; stopping it");
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watches_sources_manifest_assets_and_extra_paths() {
        let directory = Path::new("app");
        assert_eq!(
            watched_paths(directory, Path::new("static"), &[PathBuf::from("shaders")]),
            [
                directory.join("src"),
                directory.join("build.rs"),
                directory.join("Cargo.toml"),
                directory.join("static"),
                directory.join("shaders"),
            ]
        );
    }

    #[test]
    fn stop_closes_stdin_then_waits_for_a_graceful_exit() {
        // `sort` reads stdin until it closes and then exits, as a dev-mode
        // app does; it exists on Windows and Linux.
        let child = Command::new("sort")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let started = Instant::now();
        stop(child);
        assert!(started.elapsed() < STOP_GRACE);
    }
}
