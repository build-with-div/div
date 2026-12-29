use div::menu::{Menu, MenuItem, Role};
use div::prelude::*;
use div::tray::{Tray, TrayHandle};
use div::{window, Image};

fn main() -> Result<(), Error> {
    let muted = create_signal(false);
    let tray = create_signal(None);
    // Opens the window, or focuses it if it is open.
    let open = move || {
        window::open(notes_window(tray), notes);
    };
    let icon = Image::from_bytes(include_bytes!("../../../../brand/icon/icon-64.png"))?;
    let shown = Tray::new(icon)
        .tooltip("Notes")
        .on_click(open)
        // Rebuilt when the signals it reads change.
        .menu(move || {
            Menu::new()
                .item(MenuItem::new("&Open Notes").on_select(open))
                .item(
                    MenuItem::new("&Mute")
                        .checked(move || muted.get())
                        .on_select(move || muted.update(|on| *on = !*on)),
                )
                .separator()
                .role(Role::Quit)
        })
        .show()?;
    tray.set(Some(shown));
    // The tooltip follows a signal through an effect.
    create_effect(move || {
        shown.set_tooltip(if muted.get() {
            "Notes (muted)"
        } else {
            "Notes"
        });
    });
    App::new("com.example.notes")
        .name("Notes")
        // The app keeps running without a window.
        .exit_on_last_window_closed(false)
        .window(notes_window(tray), notes)
        .run()
}

/// Closing the window ends the app where no tray icon could bring it back.
fn notes_window(tray: Signal<Option<TrayHandle>>) -> WindowSpec {
    WindowSpec::new("main")
        .title("Notes")
        .on_close_requested(move || {
            if !tray.get().is_some_and(|tray| tray.is_available()) {
                div::app::exit();
            }
            window::Close::Allow
        })
}

fn notes() -> ViewNode {
    view! { <p>"Notes go here."</p> }
}
