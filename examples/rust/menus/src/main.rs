//! An app menu shared by every window.
//!
//! File opens and closes windows, Edit uses the standard roles on the text
//! field, and View has a check item and an item enabled only while it is
//! checked. Shortcuts work whether or not a menu is open. On Windows the
//! menu bar is native; on Linux the framework draws it in the window.
//!
//! Set `DIV_SMOKE_EXIT=1` to open, choose "New Window" through its shortcut
//! path, print the result and exit, as CI does.

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
use div::prelude::*;

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
mod app {
    use div::menu::{Accelerator, Key, Menu, MenuItem, Modifiers, Role};
    use div::prelude::*;
    use div::window::{self, WindowKey, WindowSpec};

    /// What the menu and all windows share. `main` creates it, outside any
    /// window, so it lasts as long as the app.
    #[derive(Clone, Copy)]
    pub struct State {
        large: Signal<bool>,
        opened: Signal<u32>,
    }

    impl State {
        pub fn new() -> Self {
            Self {
                large: create_signal(false),
                opened: create_signal(0),
            }
        }
    }

    pub fn new_window(state: State) {
        state.opened.update(|count| *count += 1);
        let number = state.opened.get();
        window::open(
            WindowSpec::new(WindowKey::unique())
                .title(format!("Note {number}"))
                .size(420.0, 220.0),
            move || note_view(state),
        );
    }

    pub fn app_menu(state: State) -> Menu {
        Menu::new()
            .submenu("&File", move |menu| {
                menu.item(
                    MenuItem::new("&New Window")
                        .accelerator(Accelerator::new(Modifiers::PRIMARY, Key::N))
                        .on_select(move || new_window(state)),
                )
                .role(Role::CloseWindow)
                .separator()
                .role(Role::Quit)
            })
            .submenu("&Edit", |menu| {
                menu.role(Role::Undo)
                    .role(Role::Redo)
                    .separator()
                    .role(Role::Cut)
                    .role(Role::Copy)
                    .role(Role::Paste)
                    .role(Role::SelectAll)
            })
            .submenu("&View", move |menu| {
                menu.item(
                    MenuItem::new("&Large Text")
                        .accelerator(Accelerator::new(Modifiers::PRIMARY, Key::L))
                        .checked(move || state.large.get())
                        .on_select(move || state.large.update(|large| *large = !*large)),
                )
                .item(
                    MenuItem::new("&Reset Text Size")
                        .enabled(move || state.large.get())
                        .on_select(move || state.large.set(false)),
                )
            })
            .submenu("&Help", |menu| menu.role(Role::About))
    }

    pub fn note_view(state: State) -> ViewNode {
        view! {
            <div style:font-family="sans-serif" style:padding="16px">
                <p style:font-size={LengthValue::px(if state.large.get() { 22.0 } else { 14.0 })}>
                    "Type, then use the Edit menu or its shortcuts."
                </p>
                <input aria-label="Note" value="Hello from Div" style:width="300px" />
                <p role="status">{format!("Windows opened from the menu: {}", state.opened.get())}</p>
            </div>
        }
    }
}

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
fn main() -> Result<(), Error> {
    use div::window::WindowSpec;
    let smoke = std::env::var_os("DIV_SMOKE_EXIT").is_some();
    let state = app::State::new();
    App::new("build.div.examples.menus")
        .name("Menus")
        .style_preset(div::StylePreset::BROWSER)
        .menu(move || app::app_menu(state))
        .window(WindowSpec::new("main").size(420.0, 220.0), move || {
            if smoke {
                // Two windows open, then the app exits.
                app::new_window(state);
                println!("menus: opened a window from the menu action");
                div::app::exit();
            }
            app::note_view(state)
        })
        .run()
}

#[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
fn main() {
    println!("menus: build with --features linux or --features windows");
}
