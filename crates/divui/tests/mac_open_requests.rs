//! Files and links that the user opens with an app on macOS: one that starts
//! the app, some while it runs, and a link with a scheme of the app's.
//!
//! The test puts itself into an `.app` and lets `/usr/bin/open` open things
//! with it, as the Finder does. A small window shows for a moment. Without
//! the feature `macos` on a Mac the test does nothing.

#[cfg(all(feature = "macos", target_os = "macos"))]
mod check {
    use div::app::{self, Opened};
    use div::prelude::*;
    use div::App;
    use std::ffi::OsStr;
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::{Duration, Instant};

    const ID: &str = "dev.example.open-test";
    const SCHEME: &str = "div-open-test";
    /// What the app writes beside its folder.
    const LOG: &str = "opened.txt";

    /// The `.app` that this program is in, if it is.
    pub fn own_bundle() -> Option<PathBuf> {
        let program = std::env::current_exe().unwrap();
        let bundle = program.ancestors().nth(3)?;
        (bundle.extension() == Some(OsStr::new("app"))).then(|| bundle.to_owned())
    }

    /// The app: write down each call, and end with the link `quit`.
    pub fn show(bundle: &Path) {
        let log = bundle.with_file_name(LOG);
        let note = move |line: String| {
            let mut file = std::fs::File::options()
                .create(true)
                .append(true)
                .open(&log)
                .unwrap();
            writeln!(file, "{line}").unwrap();
        };
        let told = note.clone();
        App::new(ID)
            .on_open(move |opened| {
                let items: Vec<String> = opened
                    .iter()
                    .map(|item| match item {
                        Opened::File(path) => {
                            let name = path.file_name().unwrap().to_string_lossy();
                            assert!(path.is_absolute(), "{path:?}");
                            format!("file {name} ({} bytes)", std::fs::read(path).unwrap().len())
                        }
                        Opened::Link(link) => format!("link {link}"),
                        other => format!("{other:?}"),
                    })
                    .collect();
                told(items.join(", "));
                if opened.contains(&Opened::Link(format!("{SCHEME}:quit"))) {
                    app::exit();
                }
            })
            .window(
                WindowSpec::new("main")
                    .title("Div open test")
                    .size(240.0, 120.0),
                move || {
                    note("window".into());
                    view! { <p>"Files open here."</p> }
                },
            )
            .run()
            .unwrap();
    }

    fn bundle(folder: &Path) -> PathBuf {
        let app = folder.join("Div Open Test.app");
        let inside = app.join("Contents/MacOS");
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::copy(std::env::current_exe().unwrap(), inside.join("open-test")).unwrap();
        let plist = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>{ID}</string>
<key>CFBundleExecutable</key><string>open-test</string>
<key>CFBundleName</key><string>Div Open Test</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleDocumentTypes</key><array><dict>
<key>CFBundleTypeName</key><string>Div open test</string>
<key>CFBundleTypeRole</key><string>Viewer</string>
<key>CFBundleTypeExtensions</key><array><string>divopentest</string></array>
</dict></array>
<key>CFBundleURLTypes</key><array><dict>
<key>CFBundleURLName</key><string>{ID}</string>
<key>CFBundleURLSchemes</key><array><string>{SCHEME}</string></array>
</dict></array>
</dict></plist>
"#
        );
        std::fs::write(app.join("Contents/Info.plist"), plist).unwrap();
        let signed = Command::new("/usr/bin/codesign")
            .args(["--force", "--sign", "-"])
            .arg(&app)
            .output()
            .unwrap();
        assert!(signed.status.success(), "codesign: {signed:?}");
        app
    }

    /// Ask the system to forget the app, which it remembers once it ran.
    struct Forget<'a>(&'a Path);

    impl Drop for Forget<'_> {
        fn drop(&mut self) {
            let _ = Command::new(
                "/System/Library/Frameworks/CoreServices.framework/Frameworks/\
                 LaunchServices.framework/Support/lsregister",
            )
            .arg("-u")
            .arg(self.0)
            .output();
        }
    }

    pub fn run() {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("mac-open-requests");
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let app = bundle(&folder);
        let _forget = Forget(&app);
        let file = |name: &str, text: &str| {
            let path = folder.join(name);
            std::fs::write(&path, text).unwrap();
            path.into_os_string()
        };
        let open = |items: &[std::ffi::OsString]| {
            let status = Command::new("/usr/bin/open")
                .arg("-a")
                .arg(&app)
                .args(items)
                .status()
                .unwrap();
            assert!(status.success(), "open {items:?}: {status}");
        };
        let log = folder.join(LOG);
        let read = || std::fs::read_to_string(&log).unwrap_or_default();
        let wait = |expected: &str| {
            let start = Instant::now();
            while read() != expected {
                assert!(
                    start.elapsed() < Duration::from_secs(20),
                    "expected:\n{expected}\nfound:\n{}",
                    read()
                );
                std::thread::sleep(Duration::from_millis(20));
            }
        };

        // Not a letter with an accent: macOS hands its name out in two parts.
        open(&[file("first file ß.divopentest", "1")]);
        let mut expected = "window\nfile first file ß.divopentest (1 bytes)\n".to_owned();
        wait(&expected);
        println!("mac_open_requests: a file that starts the app: ok");
        open(&[
            file("second.divopentest", "22"),
            file("third.divopentest", "333"),
        ]);
        expected += "file second.divopentest (2 bytes), file third.divopentest (3 bytes)\n";
        wait(&expected);
        println!("mac_open_requests: two files while it runs: ok");
        open(&[format!("{SCHEME}:note/a%20b?x=1").into()]);
        expected += &format!("link {SCHEME}:note/a%20b?x=1\n");
        wait(&expected);
        open(&[format!("{SCHEME}:quit").into()]);
        expected += &format!("link {SCHEME}:quit\n");
        wait(&expected);
        println!("mac_open_requests: links: ok");
    }
}

#[cfg(all(feature = "macos", target_os = "macos"))]
fn main() {
    match check::own_bundle() {
        Some(bundle) => check::show(&bundle),
        None => check::run(),
    }
}

#[cfg(not(all(feature = "macos", target_os = "macos")))]
fn main() {}
