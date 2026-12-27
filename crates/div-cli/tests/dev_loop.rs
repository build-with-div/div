//! `div dev` as a person uses it: start an app, edit it, save, and see the
//! new one. The app here has no window and no dependencies. A thread of it
//! panics, it leaves a file when it has started, and another when it exits
//! because its stdin closed.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const MANIFEST: &str = r#"[package]
name = "dev-loop"
version = "0.1.0"
edition = "2021"
publish = false

[workspace]
"#;

const APP: &str = r#"use std::io::Read;

fn main() {
    // With RUST_BACKTRACE set, the program now also has its symbols open.
    let _ = std::thread::spawn(|| panic!("a worker failed")).join();
    std::fs::write("HEADING.started", "").unwrap();
    std::io::stdin().read_to_end(&mut Vec::new()).unwrap();
    std::fs::write("HEADING.closed", "").unwrap();
}
"#;

const TIMEOUT: Duration = Duration::from_secs(120);

struct Session {
    folder: PathBuf,
    div: Child,
    log: Arc<Mutex<String>>,
}

impl Session {
    fn start(folder: PathBuf) -> Self {
        let mut div = Command::new(env!("CARGO_BIN_EXE_div"))
            .args(["dev", "--manifest-path"])
            .arg(folder.join("Cargo.toml"))
            .env("CARGO_TARGET_DIR", folder.join("target"))
            .env("RUST_BACKTRACE", "1")
            .stdin(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let log = Arc::new(Mutex::new(String::new()));
        let lines = BufReader::new(div.stderr.take().unwrap()).lines();
        let sink = log.clone();
        thread::spawn(move || {
            for line in lines.map_while(Result::ok) {
                let mut log = sink.lock().unwrap();
                log.push_str(&line);
                log.push('\n');
            }
        });
        Self { folder, div, log }
    }

    fn log(&self) -> String {
        self.log.lock().unwrap().clone()
    }

    fn failed_builds(&self) -> usize {
        self.log().matches("; waiting for changes").count()
    }

    fn exists(&self, name: &str) -> bool {
        self.folder.join(name).exists()
    }

    /// Wait until `done`, with at most `failures` failed builds on the way.
    fn wait(&mut self, what: &str, failures: usize, done: impl Fn(&Self) -> bool) {
        let started = Instant::now();
        while !done(self) {
            assert!(
                self.failed_builds() <= failures,
                "a build failed while waiting for {what}:\n{}",
                self.log()
            );
            assert!(
                self.div.try_wait().unwrap().is_none() && started.elapsed() < TIMEOUT,
                "no {what}:\n{}",
                self.log()
            );
            thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // The app's stdin closes with `div`, so the app exits too.
        let _ = self.div.kill();
        let _ = self.div.wait();
    }
}

fn save(folder: &Path, source: &str) {
    fs::write(folder.join("src/main.rs"), source).unwrap();
}

fn app(heading: &str) -> String {
    APP.replace("HEADING", heading)
}

/// Someone closes the window, or the app fails at once, as without a display.
#[test]
fn an_app_that_ends_is_reported_once_and_starts_again() {
    let folder = std::env::temp_dir().join(format!("div-dev-end-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join("src")).unwrap();
    fs::write(folder.join("Cargo.toml"), MANIFEST).unwrap();
    save(&folder, "fn main() { std::process::exit(3) }");

    let ends = |session: &Session| session.log().matches("div: the app ended (").count();
    let mut session = Session::start(folder.clone());
    session.wait("the end of the app", 0, |session| ends(session) == 1);
    let log = session.log();
    assert!(log.contains(": 3); it starts again"), "{log}");

    save(&folder, "fn main() {");
    session.wait("failed build", 1, |session| session.failed_builds() == 1);
    save(&folder, &app("again"));
    session.wait("start after the end", 1, |session| {
        session.exists("again.started")
    });
    assert_eq!(ends(&session), 1, "{}", session.log());

    let started = Instant::now();
    drop(session);
    while fs::remove_dir_all(&folder).is_err() && started.elapsed() < TIMEOUT {
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_save_restarts_the_app_and_a_failed_build_leaves_it_running() {
    let folder = std::env::temp_dir().join(format!("div-dev-loop-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join("src")).unwrap();
    fs::write(folder.join("Cargo.toml"), MANIFEST).unwrap();
    save(&folder, &app("one"));

    let mut session = Session::start(folder.clone());
    session.wait("first start", 0, |session| session.exists("one.started"));

    // The app is still open while this builds.
    assert!(!session.exists("one.closed"));
    save(&folder, &app("two"));
    session.wait("restart", 0, |session| session.exists("two.started"));
    assert!(session.exists("one.closed"), "{}", session.log());

    save(&folder, "fn main() {");
    session.wait("failed build", 1, |session| session.failed_builds() == 1);
    assert!(!session.exists("two.closed"), "{}", session.log());

    // The app that ran through the failed build closes for the next one.
    save(&folder, &app("three"));
    session.wait("start after the repair", 1, |session| {
        session.exists("three.started")
    });
    assert!(session.exists("two.closed"), "{}", session.log());

    let copies = fs::read_dir(folder.join("target/debug"))
        .unwrap()
        .filter(|entry| {
            let name = entry.as_ref().unwrap().file_name();
            name.to_string_lossy().contains(".dev-")
        })
        .count();
    assert_eq!(copies, if cfg!(windows) { 2 } else { 0 });

    let started = Instant::now();
    drop(session);
    while !folder.join("three.closed").exists() && started.elapsed() < TIMEOUT {
        thread::sleep(Duration::from_millis(50));
    }
    // An exited program's file can stay locked for a moment.
    while fs::remove_dir_all(&folder).is_err() && started.elapsed() < TIMEOUT {
        thread::sleep(Duration::from_millis(50));
    }
}
