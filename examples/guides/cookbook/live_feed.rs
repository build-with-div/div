//! Follow a feed over a WebSocket, and connect again when it is lost.

use std::time::Duration;

use div::prelude::*;
use div::task::{spawn_local, time};
use div::websocket::WebSocket;

/// How long to wait before connecting again.
const PAUSE: Duration = Duration::from_secs(1);

pub fn feed(url: String) -> ViewNode {
    let last = create_signal(String::new());
    let online = create_signal(false);
    let losses = create_signal(0);
    let attempts = create_signal(0);

    // Runs again for every attempt. The socket belongs to the effect, so it
    // is closed when the component goes away.
    create_effect(move || {
        attempts.get();
        let socket = WebSocket::new(url.as_str()).expect("the feed's address is a URL");
        socket.on_open(move || online.set(true));
        socket.on_message(move |event| {
            if let Some(text) = event.text() {
                last.set(text.to_owned());
            }
        });
        // Comes after every end, also when the server was never reached.
        socket.on_close(move |_| {
            online.set(false);
            losses.update(|losses| *losses += 1);
        });
    });
    create_effect(move || {
        if losses.get() > 0 {
            spawn_local(async move {
                time::sleep(PAUSE).await;
                attempts.update(|attempts| *attempts += 1);
            })
            .detach();
        }
    });

    view! {
        <div>
            <p id="state">{if online.get() { "Online" } else { "Offline" }}</p>
            <p id="last">{last.get()}</p>
        </div>
    }
}
