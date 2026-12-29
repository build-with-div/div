//! WebSockets through the proxy the environment names. This is a test of its
//! own because the environment belongs to the whole process.
#![cfg(feature = "websocket")]

#[path = "../../../examples/rust/live-chat/src/wire.rs"]
#[allow(dead_code)]
mod wire;

use div::websocket::{ReadyState, WebSocket};
use div::{HeadlessApp, ViewportMetrics};
use std::cell::RefCell;
use std::io::Write;
use std::net::TcpListener;
use std::rc::Rc;
use std::thread;

#[test]
fn the_environment_names_a_proxy_and_its_exceptions() {
    // A proxy that connects to nothing: it answers as the server itself.
    let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = proxy.local_addr().unwrap();
    std::env::set_var("ALL_PROXY", format!("http://ada:secret@{address}"));
    std::env::set_var("NO_PROXY", "direct.invalid");
    let server = thread::spawn(move || {
        let (mut stream, _) = proxy.accept().unwrap();
        let tunnel = wire::read_head(&mut stream).unwrap();
        stream
            .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
            .unwrap();
        let request = wire::read_head(&mut stream).unwrap();
        let answer = wire::accept(&request, "").unwrap();
        stream.write_all(answer.as_bytes()).unwrap();
        let close = wire::read_frame(&mut stream).unwrap();
        wire::write_frame(&mut stream, close.opcode, &close.payload).unwrap();
        // The second request is refused.
        let (mut stream, _) = proxy.accept().unwrap();
        wire::read_head(&mut stream).unwrap();
        stream.write_all(b"HTTP/1.1 403 Forbidden\r\n\r\n").unwrap();
        (tunnel, request)
    });
    let mut app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(10.0, 10.0, 1.0).unwrap()).unwrap();

    // Only the proxy could find this name.
    let socket = WebSocket::new("ws://chat.invalid/live").unwrap();
    app.run_until_idle().unwrap();
    assert_eq!(socket.ready_state(), ReadyState::Open);
    socket.close();
    app.run_until_idle().unwrap();

    let error_for = |app: &mut HeadlessApp, url: &str| {
        let socket = WebSocket::new(url).unwrap();
        let message = Rc::new(RefCell::new(String::new()));
        socket.on_error({
            let message = message.clone();
            move |event| *message.borrow_mut() = event.message().to_owned()
        });
        app.run_until_idle().unwrap();
        assert_eq!(socket.ready_state(), ReadyState::Closed);
        message.take()
    };
    assert_eq!(
        error_for(&mut app, "ws://chat.invalid/live"),
        "the proxy answered 403"
    );
    // Not through the proxy, so nobody finds it.
    let error = error_for(&mut app, "ws://direct.invalid/");
    assert!(error.contains("could not find"), "{error}");

    let (tunnel, request) = server.join().unwrap();
    assert!(tunnel.starts_with("CONNECT chat.invalid:80 HTTP/1.1\r\n"));
    assert_eq!(wire::header(&tunnel, "Host"), Some("chat.invalid:80"));
    // "ada:secret" in base64.
    assert_eq!(
        wire::header(&tunnel, "Proxy-Authorization"),
        Some("Basic YWRhOnNlY3JldA==")
    );
    assert!(request.starts_with("GET /live HTTP/1.1\r\n"));
    assert_eq!(wire::header(&request, "Host"), Some("chat.invalid"));
    assert_eq!(wire::header(&request, "Proxy-Authorization"), None);
}
