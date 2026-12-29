//! A live chat over a WebSocket.
//!
//! The app opens a chat room inside itself and joins it, so it needs no
//! network. It prints the room's address: start it a second time with
//! `DIV_CHAT_URL` set to that address, and the two windows talk to each
//! other. `DIV_CHAT_NAME` sets your name.
//!
//! Set `DIV_SMOKE_EXIT=1` to send one line, wait for it to come back and
//! exit, as CI does: the app only exits if the message wakes the event loop.

// A release build with a window opens no console on Windows.
#![cfg_attr(
    all(feature = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

#[cfg(test)]
mod accessibility_tests;
mod server;
mod wire;

use div::StylePreset;
use div::prelude::*;
use div::websocket::{ReadyState, WebSocket};

stylesheet!(styles, "src/chat.css");

const SIZE: (f64, f64) = (420.0, 560.0);

/// One line of the chat.
#[derive(Clone)]
struct Line {
    id: usize,
    name: String,
    words: String,
}

/// The chat's connection and what it shows. All of it are signals, so the
/// view follows them.
#[derive(Clone, Copy)]
struct Chat {
    socket: Signal<Option<WebSocket>>,
    state: Signal<ReadyState>,
    lines: Signal<Vec<Line>>,
}

impl Chat {
    fn new() -> Self {
        Self {
            socket: create_signal(None),
            state: create_signal(ReadyState::Closed),
            lines: create_signal(Vec::new()),
        }
    }

    /// Join the room at `url`, for the first time or again.
    fn join(self, url: &str) {
        let Self {
            socket: current,
            state,
            lines,
        } = self;
        let socket = match WebSocket::new(url) {
            Ok(socket) => socket,
            Err(error) => {
                eprintln!("live-chat: {url}: {error}");
                return;
            }
        };
        state.set(socket.ready_state());
        socket.on_open(move || state.set(ReadyState::Open));
        socket.on_message(move |event| {
            let Some((name, words)) = event.text().and_then(|text| text.split_once(": ")) else {
                return;
            };
            lines.update(|lines| {
                lines.push(Line {
                    id: lines.len(),
                    name: name.to_owned(),
                    words: words.to_owned(),
                });
            });
        });
        socket.on_error(|event| eprintln!("live-chat: {}", event.message()));
        socket.on_close(move |_| state.set(ReadyState::Closed));
        current.set(Some(socket));
    }

    /// Send `words`. They are shown when the room sends them back.
    fn say(self, name: &str, words: &str) {
        let sent = self.socket.with(|socket| {
            socket
                .as_ref()
                .map(|socket| socket.send(format!("{name}: {words}")))
        });
        if let Some(Err(error)) = sent {
            eprintln!("live-chat: could not send: {error}");
        }
    }
}

fn chat_app(url: String, name: String) -> ViewNode {
    current_document()
        .adopt_stylesheet(&styles::SHEET)
        .expect("the style sheet applies");
    let chat = Chat::new();
    chat.join(&url);
    chat_view(chat, url, name)
}

fn chat_view(chat: Chat, url: String, name: String) -> ViewNode {
    let Chat { state, lines, .. } = chat;

    let draft = create_signal(String::new());
    let typed = move |event: &Event| {
        if let Some(Ok(Some(text))) = event.target().map(|field| field.control_value()) {
            draft.set(text);
        }
    };
    let send = {
        let name = name.clone();
        move |event: &Event| {
            event.prevent_default();
            let words = draft.get().trim().to_owned();
            if state.get() == ReadyState::Open && !words.is_empty() {
                chat.say(&name, &words);
                draft.set(String::new());
            }
        }
    };

    // Show the last line whenever there is a new one.
    let list = create_node_ref();
    create_effect(move || {
        lines.with(Vec::len);
        current_document().request_animation_frame(move |_| {
            if let Some(list) = list.get() {
                let end = list.scroll_height().unwrap_or(0);
                let _ = list.scroll_to(0.0, f64::from(end));
            }
        });
    });

    let rows = For(
        move || lines.get(),
        |line| line.id,
        move |line| {
            let mine = line.name == name;
            view! {
                <li class:mine={mine}>
                    <span class="name">{line.name}</span>
                    <span>{line.words}</span>
                </li>
            }
        },
    );
    let again = Show(
        move || state.get() == ReadyState::Closed,
        || ViewNode::Empty,
        move || {
            let url = url.clone();
            view! {
                <button id="again" on:click={move |_| chat.join(&url)}>"Join again"</button>
            }
        },
    );
    let status = move || match state.get() {
        ReadyState::Connecting => "Joining…",
        ReadyState::Open => "In the room",
        ReadyState::Closing | ReadyState::Closed => "Not connected",
    };
    view! {
        <main>
            <header>
                <span class="dot" class:online={state.get() == ReadyState::Open}
                    class:offline={state.get() == ReadyState::Closed}></span>
                <span id="status" role="status">{status()}</span>
                {again}
            </header>
            <ul id="lines" aria-label="Messages" aria-live="polite" aria-relevant="additions" ref={list}>{rows}</ul>
            <form on:submit={send}>
                <input id="words" aria-label="Your message" placeholder="Say something"
                    prop:value={draft.get()} on:input={typed} />
                <button id="send" disabled={state.get() != ReadyState::Open
                    || draft.with(|words| words.trim().is_empty())}>"Send"</button>
            </form>
        </main>
    }
}

/// The room to join, and your name in it.
#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
fn settings() -> std::io::Result<(String, String)> {
    let url = match std::env::var("DIV_CHAT_URL") {
        Ok(url) => url,
        Err(_) => {
            let url = server::open()?;
            println!("live-chat: the room is at {url}");
            url
        }
    };
    let name = std::env::var("DIV_CHAT_NAME")
        .unwrap_or_else(|_| format!("Guest {}", std::process::id() % 1000));
    Ok((url, name))
}

/// Say hello in `url`'s room and exit once it came back.
#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
fn smoke(url: &str) {
    let socket = WebSocket::new(url).expect("the room has a URL");
    let guest = socket.clone();
    socket.on_open(move || {
        let _ = guest.send("Smoke: hello");
    });
    socket.on_message(|event| {
        if event.text() == Some("Smoke: hello") {
            println!("live-chat: hello came back");
            div::app::exit();
        }
    });
    socket.on_error(|event| {
        println!("live-chat: failed: {}", event.message());
        div::app::exit();
    });
}

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
fn main() -> Result<(), Error> {
    let (url, name) = settings().expect("there is a free local port");
    App::builder()
        .title("Live chat")
        .size(LogicalSize::new(SIZE.0, SIZE.1))
        .style_preset(StylePreset::BROWSER)
        .build()?
        .run(move || {
            if std::env::var_os("DIV_SMOKE_EXIT").is_some() {
                smoke(&url);
            }
            chat_app(url.clone(), name.clone())
        })
}

/// Without a window, draw the chat as it looks after one line and its answer.
#[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
fn main() -> Result<(), Error> {
    let url = server::open().expect("there is a free local port");
    let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0)?)?;
    app.document().set_style_preset(StylePreset::BROWSER)?;
    app.mount(move || {
        let view = chat_app(url.clone(), "Ada".to_owned());
        let socket = WebSocket::new(url).expect("the room has a URL");
        let guest = socket.clone();
        socket.on_open(move || {
            let _ = guest.send("Ada: Is anybody here?");
        });
        view
    })?;
    // The room answers after 0.7 s.
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_secs(2) {
        app.run_ready_tasks()?;
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.render_png_to(start.elapsed().as_secs_f64() * 1000.0, "live-chat.png")?;
    println!("Rendered live-chat.png");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use div::testing::TestApp;
    use std::time::Duration;

    #[test]
    fn a_line_is_sent_shown_and_answered() {
        let url = server::open().unwrap();
        let mut ui = TestApp::new(LogicalSize::new(SIZE.0, SIZE.1))
            .style_preset(StylePreset::BROWSER)
            .mount(move || chat_app(url, "Ada".to_owned()));
        ui.find_by_text("In the room");
        ui.find_by_text("Hello! Say something.");
        let field = ui.by_id("words");
        ui.click(&field);
        ui.type_text("Is anybody here?");
        ui.press(Key::Enter);
        ui.find_by_text("Is anybody here?");
        assert_eq!(field.control_value().unwrap().as_deref(), Some(""));
        ui.wait_for_with(Duration::from_secs(10), |ui| {
            ui.find_text("Good question. I'll think about it.")
                .is_some()
        });
        let mine = ui.document().elements_with_class("mine").unwrap();
        assert_eq!(mine.len(), 1);
    }

    #[test]
    fn a_lost_room_can_be_joined_again() {
        // A port that was free a moment ago, with no server.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|listener| listener.local_addr())
            .unwrap()
            .port();
        let url = format!("ws://127.0.0.1:{port}/");
        let mut ui = TestApp::new(LogicalSize::new(SIZE.0, SIZE.1))
            .style_preset(StylePreset::BROWSER)
            .mount(move || chat_app(url, "Ada".to_owned()));
        ui.find_by_text("Not connected");
        ui.find_by_id("again");
        assert!(ui.find_text("In the room").is_none());
    }
}
