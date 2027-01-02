//! Notifications on macOS in a program without a bundle, where the system has
//! none, and in an `.app`, before the user has been asked.
//!
//! The test never asks for the permission: the system would show a question
//! that only the user may answer. So no notification appears. Two small
//! windows show for a moment. Without the features `macos` and `notification`
//! on a Mac the test does nothing.

#[cfg(all(feature = "macos", feature = "notification", target_os = "macos"))]
mod check {
    use div::notification::{Notification, NotificationOptions};
    use div::prelude::*;
    use div::{window, App};
    use std::path::{Path, PathBuf};
    use std::process::Command;

    /// The argument that makes the program the app.
    pub const SHOW: &str = "--show";
    const ID: &str = "dev.example.notification-test";

    /// The app: print the permission and what comes of a notification.
    pub fn show() {
        App::new(ID)
            .window(
                WindowSpec::new("main")
                    .title("Div notification test")
                    .size(240.0, 120.0),
                || {
                    println!("permission: {:?}", Notification::permission());
                    let own = window::current().expect("the view's window");
                    let shown = Notification::new("Not seen", NotificationOptions::default())
                        .expect("the options fit");
                    shown.on_show(|_| println!("shown"));
                    shown.on_error(move |event| {
                        println!("error: {}", event.reason().unwrap_or_default());
                        own.close();
                    });
                    view! { <p>"No notification appears."</p> }
                },
            )
            .run()
            .unwrap();
    }

    fn output(program: &Path) -> String {
        let output = Command::new(program).arg(SHOW).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{}: {errors}", output.status);
        String::from_utf8(output.stdout).unwrap()
    }

    /// Put `program` into an app, as `div build` does.
    fn bundle(program: &Path) -> PathBuf {
        let app = Path::new(env!("CARGO_TARGET_TMPDIR")).join("Div Notification Test.app");
        let _ = std::fs::remove_dir_all(&app);
        let folder = app.join("Contents/MacOS");
        std::fs::create_dir_all(&folder).unwrap();
        let inside = folder.join("notification-test");
        std::fs::copy(program, &inside).unwrap();
        let plist = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>{ID}</string>
<key>CFBundleExecutable</key><string>notification-test</string>
<key>CFBundleName</key><string>Div Notification Test</string>
<key>CFBundlePackageType</key><string>APPL</string>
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
        inside
    }

    pub fn run() {
        let program = std::env::current_exe().unwrap();
        assert_eq!(
            output(&program),
            "permission: Denied\nerror: macOS shows notifications only for an app in an .app \
             folder, which `div build` makes\n"
        );
        println!("mac_notification: without a bundle: ok");
        let inside = bundle(&program);
        assert_eq!(
            output(&inside),
            "permission: Default\nerror: the user has not allowed this app's notifications\n"
        );
        println!("mac_notification: in an app that has not asked: ok");
    }
}

#[cfg(all(feature = "macos", feature = "notification", target_os = "macos"))]
fn main() {
    if std::env::args().nth(1).as_deref() == Some(check::SHOW) {
        check::show();
    } else {
        check::run();
    }
}

#[cfg(not(all(feature = "macos", feature = "notification", target_os = "macos")))]
fn main() {}
