//! A Markdown editor: write on the left, read the page on the right.
//!
//! The page follows every keystroke and scrolls with the text. A click on a
//! task's box changes the text; `#` links scroll, web links open in the
//! browser, and links to other Markdown files open here. Ctrl+B, I, E and K
//! set bold, italic, code and a link; Enter goes on with a list and Tab
//! nests it. Ctrl+N, O and S start, open and save a text; "Export HTML"
//! writes the page with its style sheet.
//!
//! With the `linux` or `windows` feature it opens a window, with the file
//! named on the command line if there is one; without one it renders
//! `markdown-light.png` and `markdown-dark.png`.

mod app;
mod edit;
mod files;
mod highlight;
mod html;
mod markdown;
mod preview;
mod sync;
#[cfg(test)]
mod tests;
mod view;

use app::{application_view, State, Theme};
use div::prelude::*;

/// The window's size in CSS pixels.
const SIZE: (f64, f64) = (1240.0, 820.0);

#[cfg(any(feature = "linux", feature = "windows"))]
fn main() -> Result<(), Error> {
    use app::Pending;
    use div::window::{Close, WindowSpec};
    use std::cell::RefCell;
    use std::rc::Rc;

    // The window asks the state, which its view makes.
    let shared: Rc<RefCell<Option<State>>> = Rc::default();
    let asked = shared.clone();
    let spec = WindowSpec::new("main")
        .title("Markdown")
        .size(SIZE.0, SIZE.1)
        .min_size(760.0, 400.0)
        .on_close_requested(move || match asked.borrow().as_ref() {
            Some(state) if state.is_dirty() => {
                state.pending.set(Some(Pending::Close));
                Close::Prevent
            }
            _ => Close::Allow,
        });
    App::new("build.div.examples.markdown")
        .name("Markdown")
        .window(spec, move || {
            let state = State::new(Theme::System);
            *shared.borrow_mut() = Some(state.clone());
            let view = application_view(state.clone());
            if let Some(path) = std::env::args_os().nth(1) {
                files::load(&state, path.into());
            }
            view
        })
        .run()
}

#[cfg(not(any(feature = "linux", feature = "windows")))]
fn main() -> Result<(), Error> {
    for (theme, path) in [
        (Theme::Light, "markdown-light.png"),
        (Theme::Dark, "markdown-dark.png"),
    ] {
        let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0)?)?;
        app.mount(|| {
            let state = State::new(theme);
            let view = application_view(state.clone());
            if let Some(path) = std::env::args_os().nth(1) {
                files::load(&state, path.into());
            }
            view
        })?;
        app.advance_frame(16.0)?;
        app.render_png_to(16.0, path)?;
        println!("Rendered {path}");
    }
    Ok(())
}
