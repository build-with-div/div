//! `div dev`: build and run the app, then rebuild and restart it when its
//! sources change. A failed build leaves the running app alone. When only CSS
//! files changed, the running app shows them without either: see `live_css`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::args::DevOptions;
use crate::cargo::{self, App, Build};
use crate::live_css::{self, Answer, Need, Talk};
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
    let mut manifest = None;
    let mut features: Option<String> = None;
    let mut running: Option<Running> = None;
    loop {
        // Snapshot before building: a save during the build is seen as soon
        // as the build ends.
        let mut seen = watcher.snapshot();
        let manifest_now = Some(fs::read(&app.manifest_path).unwrap_or_default());
        if manifest != manifest_now && !options.release {
            features = live_css::feature(&app);
        }
        manifest = manifest_now;
        let build = Build {
            app: &app,
            bin: &bin,
            release: options.release,
            locked: false,
            features: features.as_deref(),
        };
        let started = Instant::now();
        let built = cargo::build(&build)
            .and_then(|built| Ok((program(&built.executable)?, built.executable)));
        let current = built.is_ok();
        match built {
            Ok((program, executable)) => {
                if let Some(old) = running.take() {
                    stop(old.app);
                }
                eprintln!(
                    "div: built in {:.1}s, starting {}",
                    started.elapsed().as_secs_f64(),
                    program.display()
                );
                let talk = features.as_ref().and_then(|_| Talk::new(&executable));
                let app = start(&program, app.directory(), options, talk.as_ref())?;
                running = Some(Running { app, talk });
            }
            Err(error) => {
                eprintln!("div: {error}; waiting for changes");
            }
        }
        // Until a change needs a build.
        loop {
            let now = watcher.wait_for_change(&seen, || report_end(&mut running));
            // After a failed build the running app is not what the sources say.
            let need = match &running {
                Some(running) if current && running.talk.is_some() => live_css::need(&seen, &now),
                _ => Need::Build,
            };
            let shown = match need {
                Need::Nothing => true,
                Need::Sheets(files) => show(&mut running, &files, &app),
                Need::Build => false,
            };
            if !shown {
                break;
            }
            seen = now;
        }
        eprintln!("div: change detected, rebuilding");
    }
}

/// The app that is open.
struct Running {
    app: Child,
    /// How it hears of changed CSS files, if it can show them.
    talk: Option<Talk>,
}

/// Show changed CSS files in the running app. False if that needs a build.
fn show(running: &mut Option<Running>, files: &[PathBuf], app: &App) -> bool {
    let Some(Running {
        app: child,
        talk: Some(talk),
    }) = running
    else {
        return false;
    };
    let answer = talk.show(child, files);
    let names: Vec<_> = files
        .iter()
        .map(|file| file.strip_prefix(app.directory()).unwrap_or(file))
        .map(|file| file.display().to_string())
        .collect();
    let names = names.join(", ");
    match answer {
        Answer::Shown => {
            eprintln!("div: {names} changed; the running app shows it");
            true
        }
        Answer::Kept => {
            eprintln!(
                "div: {names} changed; the app keeps the old style until the mistake is gone"
            );
            true
        }
        Answer::Build(reason) => {
            eprintln!("div: {names} changed and {reason}");
            false
        }
    }
}

/// Say once that the app has ended by itself: its window was closed, or it
/// failed. Without this `div dev` looks as if it hangs.
fn report_end(running: &mut Option<Running>) {
    let Some(Running { app: child, .. }) = running else {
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
pub(crate) fn in_use(error: &std::io::Error) -> bool {
    const ERROR_ACCESS_DENIED: i32 = 5;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    const ERROR_USER_MAPPED_FILE: i32 = 1224;
    matches!(
        error.raw_os_error(),
        Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION | ERROR_USER_MAPPED_FILE)
    )
}

fn start(
    executable: &Path,
    directory: &Path,
    options: &DevOptions,
    talk: Option<&Talk>,
) -> Result<Child> {
    let mut command = Command::new(executable);
    command
        .args(&options.app_args)
        .current_dir(directory)
        .env(DEV_ENV, "1")
        .stdin(Stdio::piped());
    if let Some(talk) = talk {
        command.env(live_css::ANSWERS_ENV, talk.answers());
    }
    command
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
