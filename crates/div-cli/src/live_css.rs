//! A changed CSS file in the running app: which changes need no build, and
//! the talk with the app about them.
//!
//! `div dev` builds an app with `divui`'s `live-css` feature, which notes the
//! file of every `stylesheet!(name, "file.css")` the app uses. The app watches
//! nothing. When only CSS files changed, a line on its standard input names
//! them, and it answers in a file beside its executable: it shows the new
//! rules, it keeps the old ones because of a mistake, or it needs a build.
//! `divui`'s `live_css.rs` is the other side.
//!
//! No other command turns the feature on, and `div dev --release` doesn't.

use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::cargo::{self, App};
use crate::watch::Snapshot;

/// The file for the app's answers.
pub const ANSWERS_ENV: &str = "DIV_LIVE_CSS";
const FEATURE: &str = "live-css";
/// An app that is starting answers when its first window is there. One that
/// takes longer than this gets a build.
const ANSWER_TIME: Duration = Duration::from_secs(10);

/// What has to happen after a change.
#[derive(Debug, PartialEq, Eq)]
pub enum Need {
    Nothing,
    /// Only these CSS files have other contents.
    Sheets(Vec<PathBuf>),
    Build,
}

/// Compare the files the app was built from, or last showed, with those that
/// are there now. A CSS file that is new or gone needs a build: no sheet of
/// the app comes from it, or the build has to say that it is missing.
pub fn need(before: &Snapshot, now: &Snapshot) -> Need {
    let mut sheets = Vec::new();
    for change in now.changes(before) {
        let css = change
            .path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("css"));
        if !css || !change.edited {
            return Need::Build;
        }
        sheets.push(change.path.to_path_buf());
    }
    if sheets.is_empty() {
        Need::Nothing
    } else {
        Need::Sheets(sheets)
    }
}

/// The feature to build the app with, as `cargo --features` takes it. `None`
/// if the app doesn't use `divui` itself, or one from before this feature.
pub fn feature(app: &App) -> Option<String> {
    feature_in(&cargo::metadata(&app.manifest_path, &[]).ok()?, app)
}

fn feature_in(metadata: &Value, app: &App) -> Option<String> {
    let packages = metadata["packages"].as_array()?;
    let known =
        |package: &&Value| package["name"] == "divui" && package["features"].get(FEATURE).is_some();
    packages.iter().find(known)?;
    let own = packages.iter().find(|package| {
        let manifest = package["manifest_path"].as_str().map(Path::new);
        manifest.and_then(|path| cargo::canonical(path).ok()) == Some(app.manifest_path.clone())
    })?;
    let mut dependencies = own["dependencies"].as_array()?.iter();
    let divui = dependencies.find(|one| one["name"] == "divui" && one["kind"].is_null())?;
    let name = divui["rename"].as_str().unwrap_or("divui");
    // `?`: an optional dependency that is off stays off.
    let optional = if divui["optional"] == true { "?" } else { "" };
    Some(format!("{name}{optional}/{FEATURE}"))
}

/// What the app says about changed files.
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    Shown,
    /// There is a mistake, which the app has printed.
    Kept,
    /// Why the change needs a build.
    Build(&'static str),
}

/// The running app's side of the talk.
#[derive(Debug)]
pub struct Talk {
    answers: PathBuf,
    requests: u32,
}

impl Talk {
    /// For an app that is about to start from `executable`. `None` if there
    /// can be no file for the answers.
    pub fn new(executable: &Path) -> Option<Self> {
        let answers = executable.with_extension("dev-css");
        fs::write(&answers, "").ok()?;
        Some(Self {
            answers,
            requests: 0,
        })
    }

    pub fn answers(&self) -> &OsStr {
        self.answers.as_os_str()
    }

    /// Tell the app which CSS files changed and wait for what comes of it.
    pub fn show(&mut self, app: &mut Child, files: &[PathBuf]) -> Answer {
        self.requests += 1;
        // Another `div dev` of this app writes to the same file.
        let request = format!("{}-{}", std::process::id(), self.requests);
        let Some(line) = line(&request, files) else {
            return Answer::Build("the file has an unusual name");
        };
        let sent = app
            .stdin
            .as_mut()
            .is_some_and(|input| input.write_all(line.as_bytes()).is_ok());
        let deadline = Instant::now() + ANSWER_TIME;
        while sent && Instant::now() < deadline {
            let text = fs::read_to_string(&self.answers).unwrap_or_default();
            if let Some(answer) = answer(&text, &request) {
                return answer;
            }
            if !matches!(app.try_wait(), Ok(None)) {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        Answer::Build("the app does not answer")
    }
}

/// The line for the app: the request and the paths, with tabs between them.
fn line(request: &str, files: &[PathBuf]) -> Option<String> {
    let mut line = request.to_owned();
    for file in files {
        let path = file.to_str().filter(|path| !path.contains(['\t', '\n']))?;
        line.push('\t');
        line.push_str(path);
    }
    line.push('\n');
    Some(line)
}

/// The answer to `request` in the file's text. A line without its end is
/// still being written.
fn answer(text: &str, request: &str) -> Option<Answer> {
    let lines = text.split_inclusive('\n');
    let word = lines
        .filter_map(|line| line.strip_suffix('\n')?.split_once(' '))
        .find_map(|(id, word)| (id == request).then_some(word))?;
    Some(match word {
        "shown" => Answer::Shown,
        "kept" => Answer::Kept,
        "unread" => Answer::Build("the running app cannot read the file"),
        _ => Answer::Build("the running app has not used the file with `stylesheet!`"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::Watcher;
    use serde_json::json;

    #[test]
    fn only_edited_css_files_need_no_build() {
        let folder = std::env::temp_dir().join(format!("div-live-need-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let file = |name: &str| folder.join(name);
        fs::write(file("app.css"), "a").unwrap();
        fs::write(file("Theme.CSS"), "a").unwrap();
        fs::write(file("main.rs"), "a").unwrap();
        fs::write(file("logo.png"), "a").unwrap();
        let watcher = Watcher::new(vec![folder.clone()]);
        let first = watcher.snapshot();
        assert_eq!(need(&first, &first), Need::Nothing);

        fs::write(file("app.css"), "ab").unwrap();
        let one = watcher.snapshot();
        assert_eq!(need(&first, &one), Need::Sheets(vec![file("app.css")]));
        // Only what changed since then.
        fs::write(file("Theme.CSS"), "ab").unwrap();
        let two = watcher.snapshot();
        assert_eq!(need(&one, &two), Need::Sheets(vec![file("Theme.CSS")]));
        assert_eq!(
            need(&first, &two),
            Need::Sheets(vec![file("Theme.CSS"), file("app.css")])
        );

        // A save that also changes something else is one build.
        fs::write(file("main.rs"), "ab").unwrap();
        assert_eq!(need(&first, &watcher.snapshot()), Need::Build);
        fs::write(file("main.rs"), "a").unwrap();

        // An editor that saves under another name and renames it.
        fs::write(file("app.css.new"), "abcd").unwrap();
        fs::rename(file("app.css.new"), file("app.css")).unwrap();
        let renamed = watcher.snapshot();
        let sheets = need(&two, &renamed);
        assert!(
            matches!(&sheets, Need::Build) || sheets == Need::Sheets(vec![file("app.css")]),
            "{sheets:?}"
        );

        let before = watcher.snapshot();
        fs::write(file("new.css"), "a").unwrap();
        assert_eq!(need(&before, &watcher.snapshot()), Need::Build);
        fs::remove_file(file("new.css")).unwrap();
        fs::remove_file(file("app.css")).unwrap();
        assert_eq!(need(&before, &watcher.snapshot()), Need::Build);
        fs::remove_dir_all(&folder).unwrap();
    }

    fn metadata(dependency: Value, features: Value) -> (Value, App) {
        let manifest = cargo::canonical(&Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"));
        let manifest = manifest.unwrap();
        let app = App {
            name: "app".into(),
            version: "0.1.0".into(),
            manifest_path: manifest.clone(),
            bins: vec!["app".into()],
            assets: "assets".into(),
            watch: Vec::new(),
            icon: None,
            id: None,
            title: None,
            files: Vec::new(),
            link_schemes: Vec::new(),
            skia_from_source: false,
            target_folder: "target".into(),
        };
        let metadata = json!({ "packages": [
            { "name": "app", "manifest_path": manifest, "dependencies": [
                { "name": "divui", "kind": "dev", "rename": "tests", "optional": false },
                dependency,
            ] },
            { "name": "divui", "manifest_path": "divui/Cargo.toml", "features": features },
        ] });
        (metadata, app)
    }

    #[test]
    fn the_feature_is_that_of_the_apps_own_dependency() {
        let new = json!({ "live-css": ["async"] });
        let of = |dependency: Value, features: &Value| {
            let (metadata, app) = metadata(dependency, features.clone());
            feature_in(&metadata, &app)
        };
        let plain = json!({ "name": "divui", "kind": null, "rename": null, "optional": false });
        assert_eq!(of(plain.clone(), &new).as_deref(), Some("divui/live-css"));
        let renamed = json!({ "name": "divui", "kind": null, "rename": "ui", "optional": true });
        assert_eq!(of(renamed, &new).as_deref(), Some("ui?/live-css"));
        // A Div from before the feature, and an app that uses it through
        // another crate.
        assert_eq!(of(plain, &json!({ "async": [] })), None);
        let other = json!({ "name": "kit", "kind": null, "rename": null, "optional": false });
        assert_eq!(of(other, &new), None);
    }

    #[test]
    fn answers_belong_to_a_request_and_are_whole_lines() {
        let text = "7-1 shown\n7-2 kept\n7-3 build\n7-5 unread\n7-4 sho";
        assert_eq!(answer(text, "7-1"), Some(Answer::Shown));
        assert_eq!(answer(text, "7-2"), Some(Answer::Kept));
        assert!(matches!(answer(text, "7-3"), Some(Answer::Build(_))));
        assert!(
            matches!(answer(text, "7-5"), Some(Answer::Build(why)) if why.contains("cannot read"))
        );
        assert_eq!(answer(text, "7-4"), None);
        assert_eq!(answer(text, "7"), None);
        let files = [PathBuf::from("a b.css"), PathBuf::from("c.css")];
        assert_eq!(line("7-1", &files).unwrap(), "7-1\ta b.css\tc.css\n");
        assert_eq!(line("7-1", &[PathBuf::from("a\nb.css")]), None);
    }
}
