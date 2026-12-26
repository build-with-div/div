//! A click and a key press of the X server reach the page of a real window:
//! the system activates the window, the click focuses a text field, which
//! then draws its `:focus` style, and the key writes into the field.
//!
//! winit needs the main thread, so this test has its own `main`. It moves the
//! pointer and types, so it opens a window only where `DIV_X11_INPUT` is set:
//! on an X server of its own, never on a desktop that somebody works at. The
//! server needs a window manager, and the machine needs xdotool:
//!
//! ```sh
//! DIV_X11_INPUT=1 xvfb-run --auto-servernum tools/platform/x11_window_manager.sh \
//!     cargo test --package divui --features linux --test x11_focus
//! ```
//!
//! Without the variable the same steps go to a document without a window.

use div::prelude::*;
use div::{
    stylesheet, HeadlessApp, KeyEventType, ListenerOptions, Modifiers, PointerInput,
    PointerInputKind, ViewportMetrics,
};
use std::cell::RefCell;
use std::rc::Rc;

const SIZE: (f64, f64) = (240.0, 120.0);
/// Inside the field, away from its text and its caret.
const POINT: (f64, f64) = (90.0, 20.0);
const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 128, 0, 255];

stylesheet!(sheet {
    body { margin: 0 }
    #field {
        display: block; box-sizing: border-box; width: 100px; height: 40px;
        margin: 0; border: none; padding: 0; outline: none;
        background-color: rgb(255, 0, 0)
    }
    #field:focus { background-color: rgb(0, 128, 0) }
});

fn view() -> impl IntoView {
    view! { <input id="field" aria-label="Field" /> }
}

/// What the test does next, after the frame that showed the step before.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Next {
    Click,
    Type,
    Finish,
}

struct Page {
    document: Document,
    log: Rc<RefCell<Vec<String>>>,
    next: Next,
}

impl Page {
    fn new(document: Document) -> Self {
        document.adopt_stylesheet(&sheet::SHEET).unwrap();
        let log = Rc::new(RefCell::new(Vec::new()));
        let capture = ListenerOptions {
            capture: true,
            ..Default::default()
        };
        for event_type in ["focus", "blur"] {
            let log = log.clone();
            document
                .on_with(event_type, capture, move |event| {
                    let id = event.target().unwrap().get_attribute("id").unwrap();
                    let target = id.unwrap_or_else(|| "window".into());
                    log.borrow_mut().push(format!("{event_type} {target}"));
                })
                .unwrap();
        }
        Self {
            document,
            log,
            next: Next::Click,
        }
    }

    /// The colour of the current frame at [`POINT`], and its scale.
    fn colour(&self) -> ([u8; 4], f64) {
        let bitmap = self.document.render_to_bitmap().unwrap();
        let scale = bitmap.viewport().device_scale_factor();
        let (x, y) = ((POINT.0 * scale) as usize, (POINT.1 * scale) as usize);
        let offset = y * bitmap.stride() + x * 4;
        let pixel = bitmap.pixels()[offset..offset + 4].try_into().unwrap();
        (pixel, scale)
    }

    /// After a frame: check it and say what to do next, or None while what
    /// the test did last has not arrived. A frame can come for less, such as
    /// a pointer that moves.
    fn after_frame(&mut self) -> Option<Next> {
        let field = self.document.focused_element().unwrap();
        let value = field.and_then(|field| field.control_value().unwrap());
        let next = self.next;
        let (log, colour): (&[&str], _) = match next {
            Next::Click if !self.document.has_focus() => return None,
            Next::Click => (&["focus window"], RED),
            Next::Type if value.is_none() => return None,
            Next::Type => (&["focus window", "focus field"], GREEN),
            Next::Finish if value.as_deref() == Some("") => return None,
            Next::Finish => {
                assert_eq!(value.as_deref(), Some("a"));
                (&["focus window", "focus field"], GREEN)
            }
        };
        assert_eq!(*self.log.borrow(), log, "before {next:?}");
        assert_eq!(self.colour().0, colour, "before {next:?}");
        println!("x11_focus: next {next:?}, events {log:?}, field {colour:?}");
        self.next = match next {
            Next::Click => Next::Type,
            Next::Type | Next::Finish => Next::Finish,
        };
        Some(next)
    }
}

#[cfg(all(feature = "linux", target_os = "linux"))]
mod x11 {
    use super::{view, Next, Page, POINT, SIZE};
    use div::prelude::*;
    use div::PlatformEvent;
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use std::process::{exit, Command};
    use std::time::Duration;

    const TITLE: &str = "Div X11 focus";

    fn xdotool(arguments: &[&str]) -> String {
        let output = Command::new("xdotool").args(arguments).output();
        let output = output.expect("run xdotool");
        assert!(output.status.success(), "xdotool {arguments:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    fn act(page: &mut Page, app: &AppExitHandle) {
        match page.after_frame() {
            None => {}
            Some(Next::Click) => {
                // The window that has the X server's keyboard focus is this
                // test's own; nothing is clicked otherwise.
                let window = xdotool(&["getwindowfocus"]);
                assert_eq!(xdotool(&["getwindowname", &window]), TITLE);
                let scale = page.colour().1;
                let [x, y] = [POINT.0, POINT.1].map(|at| ((at * scale) as u32).to_string());
                xdotool(&["mousemove", "--window", &window, &x, &y, "click", "1"]);
            }
            Some(Next::Type) => {
                xdotool(&["key", "a"]);
            }
            Some(Next::Finish) => app.request_exit(),
        }
    }

    pub fn run() {
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(60));
            eprintln!("x11_focus: timed out after 60 s, before the step after the last one above");
            exit(1);
        });
        let mut app = App::builder()
            .title(TITLE)
            .size(LogicalSize::new(SIZE.0, SIZE.1))
            .backend(BackendPreference::Software)
            .build()
            .unwrap();
        let mut page = Page::new(app.document().clone());
        let exit_handle = app.exit_handle();
        app.on_platform_event(move |event| {
            if matches!(event, PlatformEvent::Presented { .. }) {
                // An app survives a panic in a handler; this test must not.
                catch_unwind(AssertUnwindSafe(|| act(&mut page, &exit_handle)))
                    .unwrap_or_else(|_| exit(1));
            }
        });
        app.run(view).unwrap();
        println!("x11_focus: ok");
    }
}

/// The same steps without a window: the document hears what the platform
/// would tell it.
fn rehearse() {
    let viewport = ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0).unwrap();
    let mut app = HeadlessApp::new(viewport).unwrap();
    let document = app.document().clone();
    document.set_window_focus(false).unwrap();
    let mut page = Page::new(document.clone());
    app.mount(view).unwrap();

    assert_eq!(page.after_frame(), None);
    document.set_window_focus(true).unwrap();
    assert_eq!(page.after_frame(), Some(Next::Click));
    assert_eq!(page.after_frame(), None);
    for kind in [
        PointerInputKind::Move,
        PointerInputKind::Down,
        PointerInputKind::Up,
    ] {
        let input = PointerInput::mouse(kind, POINT.0 as f32, POINT.1 as f32);
        document.dispatch_pointer_input(input).unwrap();
    }
    assert_eq!(page.after_frame(), Some(Next::Type));
    assert_eq!(page.after_frame(), None);
    for kind in [KeyEventType::Down, KeyEventType::Up] {
        document
            .dispatch_key(kind, Key::Char('a'), Modifiers::NONE, false)
            .unwrap();
    }
    assert_eq!(page.after_frame(), Some(Next::Finish));
    println!("x11_focus: ok without a window; DIV_X11_INPUT is not set");
}

fn main() {
    if std::env::var_os("DIV_X11_INPUT").is_none() {
        rehearse();
        return;
    }
    #[cfg(all(feature = "linux", target_os = "linux"))]
    x11::run();
    #[cfg(not(all(feature = "linux", target_os = "linux")))]
    panic!("DIV_X11_INPUT needs Linux and the feature `linux`");
}
