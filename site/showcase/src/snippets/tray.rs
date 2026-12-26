use div::menu::{Menu, MenuItem, Role};
use div::prelude::*;
use div::tray::{Tray, TrayHandle};
use div::{window, Image};

fn main() -> Result<(), Error> {
    let muted = create_signal(false);
    let icon = Image::from_bytes(include_bytes!("../../../../brand/icon/icon-64.png"))?;
    let tray = Tray::new(icon)
        .tooltip("Notes")
        .on_click(open_notes)
        // Rebuilt when the signals it reads change.
        .menu(move || {
            Menu::new()
                .item(MenuItem::new("&Open Notes").on_select(open_notes))
                .item(
                    MenuItem::new("&Mute")
                        .checked(move || muted.get())
                        .on_select(move || muted.update(|on| *on = !*on)),
                )
                .separator()
                .role(Role::Quit)
        })
        .show()?;
    // The tooltip follows a signal through an effect.
    create_effect(move || {
        tray.set_tooltip(if muted.get() {
            "Notes (muted)"
        } else {
            "Notes"
        });
    });
    App::new("com.example.notes")
        .name("Notes")
        // The app keeps running without a window.
        .exit_on_last_window_closed(false)
        .window(main_window(tray), || view! { <p>"Notes go here."</p> })
        .run()
}

/// Closing the window ends the app where no tray could bring it back.
fn main_window(tray: TrayHandle) -> WindowSpec {
    WindowSpec::new("main")
        .title("Notes")
        .on_close_requested(move || {
            if !tray.is_available() {
                div::app::exit();
            }
            window::Close::Allow
        })
}

/// Opens the window, or focuses it if it is open.
fn open_notes() {
    window::open(WindowSpec::new("main").title("Notes"), || {
        view! { <p>"Notes go here."</p> }
    });
}
