//! Without an X11 display an app gets an error that says what is missing. On
//! Wayland that is XWayland: Div has no Wayland windows of its own.
//!
//! The test changes the process environment and winit needs the main thread,
//! so it has its own `main`. It opens no window and needs no display; with
//! one, or with `DIV_REQUIRE_DISPLAY`, the same app also starts and ends.

fn main() {
    #[cfg(all(feature = "linux", target_os = "linux"))]
    linux::run();
    #[cfg(not(all(feature = "linux", target_os = "linux")))]
    println!("no_display: skipped (Linux only)");
}

#[cfg(all(feature = "linux", target_os = "linux"))]
mod linux {
    use div_platform::{PlatformError, WindowCommand, WindowController};

    struct NoWindows;

    impl WindowController for NoWindows {
        fn take_commands(&mut self) -> Result<Vec<WindowCommand>, String> {
            Ok(Vec::new())
        }
    }

    fn message() -> String {
        match div_platform::run_windows(NoWindows) {
            Err(PlatformError::Initialization(message)) => message,
            other => panic!("expected an initialization error, got {other:?}"),
        }
    }

    pub fn run() {
        let display = std::env::var_os("DISPLAY").filter(|value| !value.is_empty());
        for name in ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"] {
            std::env::remove_var(name);
        }
        let nothing = message();
        assert!(nothing.contains("DISPLAY is not set"), "{nothing}");
        assert!(!nothing.contains("XWayland"), "{nothing}");

        // An empty DISPLAY names no display either.
        std::env::set_var("DISPLAY", "");
        std::env::set_var("WAYLAND_DISPLAY", "wayland-div-test");
        let wayland = message();
        assert!(wayland.contains("XWayland"), "{wayland}");
        // The advice is for the app's user, not about a crate's features.
        assert!(!wayland.contains("winit"), "{wayland}");
        println!("no_display: ok ({wayland})");

        match display {
            Some(display) => {
                std::env::set_var("DISPLAY", display);
                div_platform::run_windows(NoWindows).expect("the X11 event loop starts and ends");
                println!("no_display: ok (starts with DISPLAY set again)");
            }
            None if std::env::var_os("DIV_REQUIRE_DISPLAY").is_some() => {
                panic!("DIV_REQUIRE_DISPLAY is set but no display is available")
            }
            None => {}
        }
    }
}
