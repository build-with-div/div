use div::prelude::*;
use div::task::spawn_local;
use div::{window, Notification, NotificationOptions, NotificationPermission};

fn build_button() -> ViewNode {
    let status = create_signal(String::from("Not built."));
    let build = move |_: &Event| {
        let window = window::current();
        spawn_local(async move {
            if Notification::request_permission().await != NotificationPermission::Granted {
                status.set("Built. Notifications are off.".into());
                return;
            }
            let options = NotificationOptions {
                body: "12 files, no errors".into(),
                // The next build's notification replaces this one.
                tag: "build".into(),
                ..Default::default()
            };
            let done = Notification::new("Build finished", options).expect("the options fit");
            done.on_click(move |_| {
                status.set("You came from the notification.".into());
                if let Some(window) = &window {
                    window.focus();
                }
            });
            done.on_error(move |event| {
                status.set(event.reason().unwrap_or("No notification.").to_owned());
            });
        })
        .detach();
    };
    view! {
        <div>
            <button on:click={build}>"Build"</button>
            <p>{status.get()}</p>
        </div>
    }
}
