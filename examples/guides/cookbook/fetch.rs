//! Fetch over HTTP and show loading, the result and errors.

use div::create_resource;
use div::http;
use div::prelude::*;
#[cfg(test)]
use div::testing::TestApp;

fn status_line(url: String) -> ViewNode {
    let url = create_signal(url);
    let body = create_resource(
        move || url.get(),
        |url| async move {
            let response = http::get(url)
                .send()
                .await
                .and_then(|response| response.error_for_status())
                .map_err(|error| error.to_string())?;
            response.text().map_err(|error| error.to_string())
        },
    );
    let shown = move || match body.get() {
        None => "Loading…".to_owned(),
        Some(Ok(text)) => text,
        Some(Err(_)) => "Could not load.".to_owned(),
    };
    view! {
        <div>
            <p id="status">{shown()}</p>
            <button id="again" on:click={move |_| body.refetch()}>"Again"</button>
        </div>
    }
}

/// A server on this machine that answers one request with `status`.
#[cfg(test)]
fn serve_once(status: &'static str) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a local port");
    let address = listener.local_addr().expect("an address");
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("a request");
        let mut request = [0; 1024];
        let _ = stream.read(&mut request);
        let reply =
            format!("HTTP/1.1 {status}\r\nContent-Length: 5\r\nConnection: close\r\n\r\nready");
        stream
            .write_all(reply.as_bytes())
            .expect("the reply is sent");
    });
    format!("http://{address}/")
}

#[test]
fn a_reply_and_an_error_status_are_shown() {
    for (status, shown) in [("200 OK", "ready"), ("500 Oops", "Could not load.")] {
        let url = serve_once(status);
        let mut app = TestApp::new(LogicalSize::new(300.0, 200.0)).mount(move || status_line(url));
        app.wait_for(|app| app.find_text(shown).is_some());
    }
}
