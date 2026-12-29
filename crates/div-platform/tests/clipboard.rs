//! The runtime's native clipboard round-trips text and formatted text, and its
//! text is restored after.
//!
//! winit needs the main thread, so this test has its own `main`. Without a
//! display it reports a skip, unless `DIV_REQUIRE_DISPLAY` is set.

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
mod native {
    use div_platform::{Clipboard, ClipboardContent, WindowCommand, WindowController};
    use std::cell::RefCell;
    use std::rc::Rc;

    struct Controller(Rc<RefCell<Option<Result<String, String>>>>);

    impl WindowController for Controller {
        fn clipboard(&mut self, clipboard: Clipboard) {
            let previous = clipboard.read_text().ok();
            let marker = format!("divui clipboard test {} ✓ ü 中", std::process::id());
            let read = clipboard
                .write_text(marker.clone())
                .and_then(|()| clipboard.read_text())
                .map_err(|error| error.to_string())
                .and_then(|text| {
                    if text == marker {
                        Ok(text)
                    } else {
                        Err(format!("read back {text:?}"))
                    }
                })
                .and_then(|text| {
                    let content = ClipboardContent {
                        text: Some(text.clone()),
                        html: Some(format!("<b>{text}</b>")),
                        custom: vec![("app/x".into(), text.clone())],
                    };
                    clipboard
                        .write_content(content.clone())
                        .and_then(|()| clipboard.read_content())
                        .map_err(|error| error.to_string())
                        .and_then(|read| {
                            // Each system puts markup of its own around the
                            // HTML, as programs expect it there.
                            let html = content.html.as_deref().unwrap_or_default();
                            let same = read.text == content.text
                                && read.custom == content.custom
                                && read.html.as_ref().is_some_and(|read| read.contains(html));
                            if same {
                                Ok(text)
                            } else {
                                Err(format!("read back {read:?}"))
                            }
                        })
                });
            if let Some(previous) = previous {
                clipboard
                    .write_text(previous)
                    .expect("the previous text is restored");
            }
            *self.0.borrow_mut() = Some(read);
        }

        fn take_commands(&mut self) -> Result<Vec<WindowCommand>, String> {
            Ok(Vec::new())
        }
    }

    pub fn run() {
        let result = Rc::new(RefCell::new(None));
        // With no windows the loop exits as soon as it starts.
        div_platform::run_windows(Controller(result.clone()))
            .expect("the event loop ran without error");
        let result = result
            .borrow_mut()
            .take()
            .expect("the controller got the clipboard");
        match result {
            Ok(text) => println!("clipboard: ok (round-tripped {text:?})"),
            Err(error) => panic!("clipboard round trip failed: {error}"),
        }
    }
}

fn main() {
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    {
        let has_display = cfg!(any(target_os = "macos", target_os = "windows"))
            || std::env::var_os("DISPLAY").is_some();
        if has_display {
            native::run();
            return;
        }
    }
    if std::env::var_os("DIV_REQUIRE_DISPLAY").is_some() {
        eprintln!(
            "clipboard: DIV_REQUIRE_DISPLAY is set but no native runtime or display is available"
        );
        std::process::exit(1);
    }
    println!("clipboard: skipped (no native runtime or display)");
}
