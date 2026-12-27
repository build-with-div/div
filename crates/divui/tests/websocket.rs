//! WebSockets against servers written here: what is sent, what the events
//! say, and how a connection ends. `websocket_oracle.rs` compares the events
//! with Chromium's.
#![cfg(feature = "websocket")]

#[path = "../../../examples/rust/live-chat/src/wire.rs"]
#[allow(dead_code)]
mod wire;

/// The cookbook's recipe, which connects again.
#[path = "../../../examples/guides/cookbook/live_feed.rs"]
mod live_feed;

use div::prelude::*;
use div::websocket::{MessageData, ReadyState, WebSocket};
use div::{create_scope, dispose_scope, DomException};
use std::cell::{Cell, RefCell};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::rc::Rc;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use wire::{Frame, CLOSE, TEXT};

const BINARY: u8 = 2;
const PING: u8 = 9;
const PONG: u8 = 10;

/// The server's end of an accepted connection.
struct Peer {
    stream: TcpStream,
    /// The request's head.
    head: String,
}

impl Peer {
    fn write(&mut self, opcode: u8, payload: &[u8]) {
        wire::write_frame(&mut self.stream, opcode, payload).unwrap();
    }

    fn read(&mut self) -> Frame {
        wire::read_frame(&mut self.stream).unwrap()
    }

    /// Answer the client's Close frame and end the stream. Returns the
    /// frame's payload.
    fn finish(&mut self) -> Vec<u8> {
        let close = self.read();
        assert_eq!(close.opcode, CLOSE);
        self.write(CLOSE, &close.payload);
        close.payload
    }
}

fn listen() -> (TcpListener, String) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("ws://{}/", listener.local_addr().unwrap());
    (listener, url)
}

fn accept(listener: &TcpListener, extra: &str) -> Peer {
    let (mut stream, _) = listener.accept().unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    let head = wire::read_head(&mut stream).unwrap();
    let answer = wire::accept(&head, extra).unwrap();
    stream.write_all(answer.as_bytes()).unwrap();
    Peer { stream, head }
}

/// Accept one WebSocket and run `script` with it on a thread.
fn serve<T: Send + 'static>(
    script: impl FnOnce(Peer) -> T + Send + 'static,
) -> (String, JoinHandle<T>) {
    let (listener, url) = listen();
    (url, thread::spawn(move || script(accept(&listener, ""))))
}

/// Answer one request with `response` as it is.
fn answer(response: &'static str) -> String {
    let (listener, url) = listen();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        wire::read_head(&mut stream).unwrap();
        stream.write_all(response.as_bytes()).unwrap();
    });
    url
}

fn app() -> HeadlessApp {
    HeadlessApp::new(ViewportMetrics::from_logical_size(100.0, 100.0, 1.0).unwrap()).unwrap()
}

/// Run UI tasks until `done`, as an event loop does.
fn run_until(app: &mut HeadlessApp, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    loop {
        app.run_ready_tasks().unwrap();
        if done() {
            return;
        }
        assert!(started.elapsed() < Duration::from_secs(20), "timed out");
        thread::sleep(Duration::from_millis(1));
    }
}

fn run_until_closed(app: &mut HeadlessApp, socket: &WebSocket) {
    run_until(app, || socket.ready_state() == ReadyState::Closed);
}

type Log = Rc<RefCell<Vec<String>>>;

/// Write every event of `socket`, with its state then, to a log.
fn log(socket: &WebSocket) -> Log {
    let log = Log::default();
    let note = {
        let (log, socket) = (log.clone(), socket.clone());
        move |event: String| {
            let state = socket.ready_state();
            log.borrow_mut().push(format!("{state:?}: {event}"));
        }
    };
    socket.on_open({
        let note = note.clone();
        move || note("open".into())
    });
    socket.on_message({
        let note = note.clone();
        move |event| match event.data() {
            MessageData::Text(text) => note(format!("text {text}")),
            MessageData::Binary(bytes) => note(format!("bytes {bytes:?}")),
        }
    });
    socket.on_error({
        let note = note.clone();
        move |_| note("error".into())
    });
    socket.on_close(move |event| {
        note(format!(
            "close {} {:?} {}",
            event.code(),
            event.reason(),
            event.was_clean()
        ))
    });
    log
}

#[test]
fn messages_go_both_ways() {
    let (url, server) = serve(|mut peer| {
        for _ in 0..3 {
            let frame = peer.read();
            peer.write(frame.opcode, &frame.payload);
        }
        (peer.finish(), peer.head)
    });
    let mut app = app();
    let socket = WebSocket::new(url.clone()).unwrap();
    assert_eq!(socket.ready_state(), ReadyState::Connecting);
    assert_eq!(socket.url(), url);
    let log = log(&socket);
    socket.on_open({
        let socket = socket.clone();
        move || {
            socket.send("héllo").unwrap();
            socket.send(String::new()).unwrap();
            socket.send(vec![0, 255]).unwrap();
        }
    });
    let received = create_signal(0);
    socket.on_message({
        let (socket, origin) = (socket.clone(), url.trim_end_matches('/').to_owned());
        move |event| {
            assert_eq!(event.origin(), origin);
            received.update(|count| *count += 1);
            if received.get() == 3 {
                socket.close_with(3001, "enough").unwrap();
            }
        }
    });
    run_until_closed(&mut app, &socket);
    assert_eq!(
        *log.borrow(),
        [
            "Open: open",
            "Open: text héllo",
            "Open: text ",
            "Open: bytes [0, 255]",
            "Closed: close 3001 \"enough\" true",
        ]
    );
    assert_eq!(socket.buffered_amount(), 0);
    let (close, head) = server.join().unwrap();
    assert_eq!(close, b"\x0b\xb9enough");
    assert!(head.starts_with("GET / HTTP/1.1\r\n"));
    assert_eq!(wire::header(&head, "Host").unwrap(), &url[5..url.len() - 1]);
    assert_eq!(wire::header(&head, "Sec-WebSocket-Version"), Some("13"));
    assert_eq!(wire::header(&head, "Origin"), None);
}

#[test]
fn subprotocols_headers_and_credentials_reach_the_server() {
    let (listener, url) = listen();
    let server = thread::spawn(move || {
        let mut peer = accept(&listener, "Sec-WebSocket-Protocol: chat.v1\r\n");
        peer.finish();
        peer.head
    });
    let mut app = app();
    let url = url.replace("ws://", "ws://ada:s%20cret@") + "room?id=1 2";
    let socket = WebSocket::builder(url)
        .protocol("chat.v2")
        .protocol("chat.v1")
        .header("X-Client", "divui")
        .connect()
        .unwrap();
    assert_eq!(socket.protocol(), "");
    run_until(&mut app, || socket.ready_state() == ReadyState::Open);
    assert_eq!(socket.protocol(), "chat.v1");
    assert_eq!(socket.extensions(), "");
    socket.close();
    assert_eq!(socket.ready_state(), ReadyState::Closing);
    run_until_closed(&mut app, &socket);
    let head = server.join().unwrap();
    assert!(head.starts_with("GET /room?id=1%202 HTTP/1.1\r\n"));
    let header = |name| wire::header(&head, name);
    assert_eq!(header("Sec-WebSocket-Protocol"), Some("chat.v2, chat.v1"));
    assert_eq!(header("X-Client"), Some("divui"));
    // Only a server that asks for the name and password gets them.
    assert_eq!(header("Authorization"), None);
}

#[test]
fn a_ping_is_answered_between_the_fragments_of_a_message() {
    let (url, server) = serve(|mut peer| {
        // "Hel", a Ping, "lo": RFC 6455, section 5.7.
        peer.stream.write_all(b"\x01\x03Hel").unwrap();
        peer.write(PING, b"are you there");
        let pong = peer.read();
        peer.stream.write_all(b"\x80\x02lo").unwrap();
        peer.finish();
        pong
    });
    let mut app = app();
    let socket = WebSocket::new(url).unwrap();
    let log = log(&socket);
    run_until(&mut app, || log.borrow().len() == 2);
    assert_eq!(*log.borrow(), ["Open: open", "Open: text Hello"]);
    socket.close();
    run_until_closed(&mut app, &socket);
    let pong = server.join().unwrap();
    assert_eq!(pong.opcode, PONG);
    assert_eq!(pong.payload, b"are you there");
}

#[test]
fn the_server_can_close() {
    let (url, server) = serve(|mut peer| {
        peer.write(TEXT, b"last");
        peer.write(CLOSE, b"\x0f\xa1bye");
        peer.read()
    });
    let mut app = app();
    let socket = WebSocket::new(url).unwrap();
    let log = log(&socket);
    run_until_closed(&mut app, &socket);
    assert_eq!(
        *log.borrow(),
        [
            "Open: open",
            "Open: text last",
            "Closed: close 4001 \"bye\" true"
        ]
    );
    let answer = server.join().unwrap();
    assert_eq!(answer.opcode, CLOSE);
    assert_eq!(answer.payload, b"\x0f\xa1bye");
}

#[test]
fn a_connection_that_cannot_open_gives_error_then_close() {
    let refused = {
        let (listener, url) = listen();
        drop(listener);
        url
    };
    for (url, why) in [
        (refused, "could not connect"),
        (
            answer("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n"),
            "answered 404",
        ),
        (
            answer(
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\
                 Connection: Upgrade\r\nSec-WebSocket-Accept: AAAAAAAAAAAAAAAAAAAAAAAAAAA=\r\n\r\n",
            ),
            "Sec-WebSocket-Accept",
        ),
        (answer(""), "closed the connection"),
    ] {
        let mut app = app();
        let socket = WebSocket::new(url).unwrap();
        let log = log(&socket);
        let message = Rc::new(RefCell::new(String::new()));
        socket.on_error({
            let message = message.clone();
            move |event| message.replace(event.message().to_owned()).clear()
        });
        // An app is not idle while a socket connects.
        app.run_until_idle().unwrap();
        assert_eq!(
            *log.borrow(),
            ["Closed: error", "Closed: close 1006 \"\" false"]
        );
        assert!(message.borrow().contains(why), "{message:?}");
    }
}

#[test]
fn connecting_has_a_time_limit() {
    let (listener, url) = listen();
    let mut app = app();
    let started = Instant::now();
    let socket = WebSocket::builder(url)
        .connect_timeout(Duration::from_millis(300))
        .connect()
        .unwrap();
    let log = log(&socket);
    run_until_closed(&mut app, &socket);
    assert!(started.elapsed() >= Duration::from_millis(300));
    assert_eq!(log.borrow().len(), 2);
    drop(listener);
}

#[test]
fn closing_while_connecting_fails_the_connection() {
    let (listener, url) = listen();
    let mut app = app();
    let socket = WebSocket::new(url).unwrap();
    let log = log(&socket);
    assert_eq!(socket.send("early"), Err(DomException::INVALID_STATE));
    assert_eq!(socket.buffered_amount(), 0);
    socket.close();
    assert_eq!(socket.ready_state(), ReadyState::Closing);
    run_until_closed(&mut app, &socket);
    assert_eq!(
        *log.borrow(),
        ["Closed: error", "Closed: close 1006 \"\" false"]
    );
    drop(listener);
}

// The WebSockets Standard's steps for the constructor and for `close`.
#[test]
fn wrong_arguments_are_refused() {
    for url in ["/chat", "ftp://example.com", "ws://example.com/#top"] {
        assert_eq!(WebSocket::new(url), Err(DomException::SYNTAX), "{url}");
    }
    for protocols in [&["a", "a"][..], &["a b"], &[""]] {
        assert_eq!(
            WebSocket::with_protocols("ws://127.0.0.1:9/", protocols.iter().copied()),
            Err(DomException::SYNTAX),
            "{protocols:?}"
        );
    }
    for (name, value) in [("Upgrade", "h2c"), ("a b", "c"), ("X-A", "b\r\nX-C: d")] {
        assert_eq!(
            WebSocket::builder("ws://127.0.0.1:9/")
                .header(name, value)
                .connect(),
            Err(DomException::TYPE),
            "{name}"
        );
    }
    let (_listener, url) = listen();
    let socket = WebSocket::new(url).unwrap();
    for code in [0, 999, 1001, 1005, 2999, 5000] {
        assert_eq!(
            socket.close_with(code, ""),
            Err(DomException::INVALID_ACCESS),
            "{code}"
        );
    }
    assert_eq!(
        socket.close_with(3000, &"é".repeat(62)),
        Err(DomException::SYNTAX)
    );
    assert_eq!(socket.ready_state(), ReadyState::Connecting);
    assert_eq!(socket.close_with(1000, &"a".repeat(123)), Ok(()));
}

#[test]
fn the_buffered_amount_falls_as_the_network_takes_the_data() {
    const SIZE: usize = 32 * 1024 * 1024;
    let (go, gone) = mpsc::channel();
    let (url, server) = serve(move |mut peer| {
        gone.recv().unwrap();
        let message = peer.read();
        peer.write(TEXT, b"got it");
        peer.finish();
        (message.opcode, message.payload)
    });
    let mut app = app();
    let socket = WebSocket::new(url).unwrap();
    let log = log(&socket);
    run_until(&mut app, || socket.ready_state() == ReadyState::Open);
    let data: Vec<u8> = (0..SIZE).map(|index| (index % 251) as u8).collect();
    socket.send(data.clone()).unwrap();
    assert_eq!(socket.buffered_amount(), SIZE as u64);
    // The server does not read, so only the system's buffers fill.
    run_until(&mut app, || socket.buffered_amount() < SIZE as u64);
    let quiet = Instant::now();
    run_until(&mut app, || quiet.elapsed() > Duration::from_millis(300));
    let waiting = socket.buffered_amount();
    assert!(waiting > 0 && waiting < SIZE as u64, "{waiting}");
    go.send(()).unwrap();
    run_until(&mut app, || log.borrow().len() == 2);
    assert_eq!(socket.buffered_amount(), 0);
    socket.close();
    // A message after `close` only counts.
    socket.send("lost").unwrap();
    assert_eq!(socket.buffered_amount(), 4);
    run_until_closed(&mut app, &socket);
    assert_eq!(socket.buffered_amount(), 4);
    let (opcode, received) = server.join().unwrap();
    assert_eq!(opcode, BINARY);
    assert!(received == data);
}

#[test]
fn a_flood_of_messages_arrives_whole_and_in_order() {
    const COUNT: usize = 200;
    let (url, server) = serve(|mut peer| {
        for index in 0..COUNT {
            peer.write(BINARY, &vec![index as u8; 100_000]);
        }
        peer.finish()
    });
    let mut app = app();
    let socket = WebSocket::new(url).unwrap();
    let seen = Rc::new(RefCell::new(Vec::new()));
    socket.on_message({
        let (seen, socket) = (seen.clone(), socket.clone());
        move |event| {
            let bytes = event.data().as_bytes();
            assert_eq!(bytes.len(), 100_000);
            assert!(bytes.iter().all(|byte| *byte == bytes[0]));
            seen.borrow_mut().push(usize::from(bytes[0]));
            if seen.borrow().len() == COUNT {
                socket.close();
            }
        }
    });
    run_until_closed(&mut app, &socket);
    assert!(seen.borrow().iter().copied().eq(0..COUNT));
    assert!(server.join().unwrap().is_empty());
}

#[test]
fn what_the_client_refuses_ends_with_its_code() {
    for (bytes, code) in [
        (&b"\x81\x02\xc3\x28"[..], 1002_u16),
        (b"\x83\x00", 1002),
        (b"\x82\x05abcde", 1009),
    ] {
        let (url, server) = serve(move |mut peer| {
            peer.stream.write_all(bytes).unwrap();
            peer.read()
        });
        let mut app = app();
        let socket = WebSocket::builder(url).max_message(4).connect().unwrap();
        let log = log(&socket);
        run_until_closed(&mut app, &socket);
        assert_eq!(
            *log.borrow(),
            [
                "Open: open",
                "Closed: error",
                "Closed: close 1006 \"\" false"
            ]
        );
        let close = server.join().unwrap();
        assert_eq!(close.opcode, CLOSE);
        assert_eq!(close.payload, code.to_be_bytes());
    }
}

#[test]
fn a_disposed_scope_closes_its_socket() {
    let (url, server) = serve(|mut peer| {
        peer.write(TEXT, b"one");
        let close = peer.finish();
        let _ = peer.stream.read(&mut [0]);
        close
    });
    let mut app = app();
    let kept = Rc::new(RefCell::new(None));
    let scope = create_scope({
        let kept = kept.clone();
        move || {
            let socket = WebSocket::new(url).unwrap();
            let log = log(&socket);
            kept.replace(Some((socket, log)));
        }
    });
    let (socket, log) = kept.take().unwrap();
    run_until(&mut app, || log.borrow().len() == 2);
    dispose_scope(scope);
    app.run_ready_tasks().unwrap();
    assert_eq!(socket.ready_state(), ReadyState::Closed);
    assert_eq!(server.join().unwrap(), b"\x03\xe9");
    app.run_until_idle().unwrap();
    assert_eq!(*log.borrow(), ["Open: open", "Open: text one"]);
}

#[test]
fn no_listener_runs_once_one_of_them_disposed_the_scope() {
    let (url, server) = serve(|mut peer| {
        // In one piece, so that both can wait for the UI thread together.
        let mut frames = Vec::new();
        for text in ["one", "two"] {
            wire::write_frame(&mut frames, TEXT, text.as_bytes()).unwrap();
        }
        peer.stream.write_all(&frames).unwrap();
        peer.finish()
    });
    let mut app = app();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let scope = Rc::new(Cell::new(None));
    scope.set(Some(create_scope({
        let (calls, scope) = (calls.clone(), scope.clone());
        move || {
            let socket = WebSocket::new(url).unwrap();
            for name in ["first", "second"] {
                let (calls, scope) = (calls.clone(), scope.clone());
                socket.on_message(move |event| {
                    calls
                        .borrow_mut()
                        .push(format!("{name}: {}", event.text().unwrap()));
                    if let Some(scope) = scope.take() {
                        dispose_scope(scope);
                    }
                });
            }
        }
    })));
    run_until(&mut app, || !calls.borrow().is_empty());
    assert_eq!(server.join().unwrap(), b"\x03\xe9");
    app.run_until_idle().unwrap();
    assert_eq!(*calls.borrow(), ["first: one"]);
}

#[test]
fn an_open_socket_does_not_keep_the_app_busy() {
    let (url, server) = serve(|mut peer| peer.finish());
    let mut app = app();
    let socket = WebSocket::new(url).unwrap();
    let started = Instant::now();
    app.run_until_idle().unwrap();
    assert_eq!(socket.ready_state(), ReadyState::Open);
    assert!(started.elapsed() < Duration::from_secs(10));
    socket.close();
    app.run_until_idle().unwrap();
    assert_eq!(socket.ready_state(), ReadyState::Closed);
    server.join().unwrap();
}

#[test]
fn listeners_are_removed_one_by_one() {
    let (url, server) = serve(|mut peer| {
        peer.write(TEXT, b"one");
        peer.finish()
    });
    let mut app = app();
    let socket = WebSocket::new(url).unwrap();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let note = |name: &'static str| {
        let calls = calls.clone();
        move || calls.borrow_mut().push(name)
    };
    let gone = socket.on_open(note("gone"));
    let later = Rc::new(RefCell::new(None));
    socket.on_open({
        let (note, later) = (note("first"), later.clone());
        move || {
            note();
            let later: std::cell::Ref<'_, Option<div::websocket::WebSocketListener>> =
                later.borrow();
            later.as_ref().unwrap().remove();
        }
    });
    later.replace(Some(socket.on_open(note("removed by the first"))));
    socket.on_open(note("last"));
    gone.remove();
    gone.remove();
    run_until(&mut app, || socket.ready_state() == ReadyState::Open);
    app.run_ready_tasks().unwrap();
    assert_eq!(*calls.borrow(), ["first", "last"]);
    socket.close();
    run_until_closed(&mut app, &socket);
    server.join().unwrap();
}

#[test]
fn the_live_feed_recipe_connects_again_and_closes_with_its_component() {
    let (listener, url) = listen();
    let (go, gone) = mpsc::channel();
    let server = thread::spawn(move || {
        let mut first = accept(&listener, "");
        gone.recv().unwrap();
        first.write(TEXT, b"one");
        gone.recv().unwrap();
        drop(first);
        gone.recv().unwrap();
        let mut again = accept(&listener, "");
        again.write(TEXT, b"two");
        again.finish()
    });
    // Returns once the app is idle: connected, and nothing to do.
    let mut app =
        div::testing::TestApp::new(div::LogicalSize::new(300.0, 200.0)).mount(move || {
            let shown = create_signal(true);
            let feed = Show(
                move || shown.get(),
                || ViewNode::Empty,
                move || live_feed::feed(url.clone()),
            );
            view! {
                <div>
                    <button id="leave" on:click={move |_| shown.set(false)}>"Leave"</button>
                    {feed}
                </div>
            }
        });
    for text in ["Online", "one", "Offline", "two", "Online"] {
        app.wait_for_with(Duration::from_secs(20), |app| app.find_text(text).is_some());
        // The server may be done with its script.
        let _ = go.send(());
    }
    app.click(&app.by_id("leave"));
    // 1001: the component went away.
    assert_eq!(server.join().unwrap(), b"\x03\xe9");
}
