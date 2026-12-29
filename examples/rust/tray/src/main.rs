//! An app that stays in the tray while its window is closed.
//!
//! The icon, its tooltip and its menu follow the number of unread messages. A
//! click on the icon opens the window. Closing the window leaves the app
//! running, but only where the desktop shows the icon.
//!
//! Set `DIV_SMOKE_EXIT=1` to exit as soon as the window has its view, as CI
//! does. That does not say whether the desktop shows the icon.

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
mod app {
    use div::Image;
    use div::menu::{Menu, MenuItem, Role};
    use div::prelude::*;
    use div::tray::{Tray, TrayHandle};
    use div::window::{self, Close, WindowSpec};

    const QUIET: &[u8] = include_bytes!("../../../../brand/icon/icon-64.png");
    const UNREAD: &[u8] = include_bytes!("../../../../brand/icon/icon-maskable-192.png");

    /// What the icon and the window share. `main` creates it, outside any
    /// window, so it lasts as long as the app.
    #[derive(Clone, Copy)]
    pub struct State {
        unread: Signal<u32>,
        muted: Signal<bool>,
        /// The icon, once it is shown.
        tray: Signal<Option<TrayHandle>>,
    }

    impl State {
        pub fn new() -> Self {
            Self {
                unread: create_signal(0),
                muted: create_signal(false),
                tray: create_signal(None),
            }
        }

        /// Whether the user can get back to an app without a window.
        fn in_tray(self) -> bool {
            self.tray.get().is_some_and(|tray| tray.is_available())
        }
    }

    pub fn show_icon(state: State) -> Result<(), Error> {
        let quiet = Image::from_bytes(QUIET)?;
        let unread = Image::from_bytes(UNREAD)?;
        let tray = Tray::new(quiet.clone())
            .on_click(move || open(state))
            .menu(move || {
                Menu::new()
                    .item(MenuItem::new("&Open").on_select(move || open(state)))
                    .item(
                        MenuItem::new("Mark all as &read")
                            .enabled(move || state.unread.get() > 0)
                            .on_select(move || state.unread.set(0)),
                    )
                    .item(
                        MenuItem::new("&Mute")
                            .checked(move || state.muted.get())
                            .on_select(move || state.muted.update(|muted| *muted = !*muted)),
                    )
                    .separator()
                    .role(Role::About)
                    .role(Role::Quit)
            })
            .show()?;
        state.tray.set(Some(tray));
        create_effect(move || {
            let count = state.unread.get();
            tray.set_tooltip(match (count, state.muted.get()) {
                (0, _) => "Tray: nothing new".into(),
                (count, false) => format!("Tray: {count} unread"),
                (count, true) => format!("Tray: {count} unread (muted)"),
            });
            let icon = if count == 0 { &quiet } else { &unread };
            // Both pictures were an icon before.
            let _ = tray.set_icon(icon.clone());
        });
        Ok(())
    }

    /// The window's description. Closing it ends the app where no icon could
    /// bring it back.
    pub fn window(state: State) -> WindowSpec {
        WindowSpec::new("main")
            .title("Tray")
            .size(420.0, 220.0)
            .on_close_requested(move || {
                if !state.in_tray() {
                    div::app::exit();
                }
                Close::Allow
            })
    }

    /// Open the window, or bring it to the front if it is open.
    fn open(state: State) {
        window::open(window(state), move || view(state));
    }

    pub fn view(state: State) -> ViewNode {
        view! {
            <div style:font-family="sans-serif" style:padding="16px">
                <p role="status">{format!("Unread messages: {}", state.unread.get())}</p>
                <button on:click={move |_| state.unread.update(|unread| *unread += 1)}>
                    "Receive a message"
                </button>
                <p>
                    {if state.in_tray() {
                        "Close this window: the icon beside the clock brings it back."
                    } else {
                        "This desktop shows no icon, so closing the window ends the app."
                    }}
                </p>
            </div>
        }
    }
}

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
fn main() -> Result<(), div::Error> {
    let smoke = std::env::var_os("DIV_SMOKE_EXIT").is_some();
    let state = app::State::new();
    app::show_icon(state)?;
    div::App::new("build.div.examples.tray")
        .name("Tray")
        .style_preset(div::StylePreset::BROWSER)
        // The app keeps running without a window.
        .exit_on_last_window_closed(false)
        .window(app::window(state), move || {
            if smoke {
                println!("tray: opened the window");
                div::app::exit();
            }
            app::view(state)
        })
        .run()
}

#[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
fn main() {
    println!("tray: build with --features linux or --features windows");
}
