//! What a socket's listeners and its server see, compared with Chromium:
//! `tools/qualification/capture_websocket_oracle.py` ran the same scenarios
//! there, and its first lines explain the fixtures.
#![cfg(feature = "websocket")]

#[path = "../../../examples/rust/live-chat/src/wire.rs"]
#[allow(dead_code)]
mod wire;

use div::websocket::{MessageData, WebSocket};
use div::{DomException, HeadlessApp, ViewportMetrics};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

/// Scenarios whose frames differ. The messages that arrive are the same.
const OTHER_FRAMES: [&str; 1] = [
    // Div sends uncompressed messages to a server that asks for a smaller
    // window.
    "deflate_sent_small_window",
];

/// A minute long. `connection.rs` compares the limit with the capture.
const TOO_LONG: &str = "client_close_never_answered";

fn fixture(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn app() -> HeadlessApp {
    HeadlessApp::new(ViewportMetrics::from_logical_size(10.0, 10.0, 1.0).unwrap()).unwrap()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The capture's server, for one scenario.
struct Server {
    stream: TcpStream,
    /// The first byte and the payload of the last frame.
    last: (u8, Vec<u8>),
    frames: Vec<Value>,
}

impl Server {
    /// Read a frame. Returns its opcode, or `None` at the end of the stream.
    fn read(&mut self) -> io::Result<Option<u8>> {
        let mut head = [0; 2];
        match self.stream.read_exact(&mut head) {
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
            result => result?,
        }
        assert!(head[1] & 0x80 != 0, "a client's frame is masked");
        let mut length = u64::from(head[1] & 0x7f);
        if length >= 126 {
            let mut bytes = [0; 8];
            let start = if length == 126 { 6 } else { 0 };
            self.stream.read_exact(&mut bytes[start..])?;
            length = u64::from_be_bytes(bytes);
        }
        let mut mask = [0; 4];
        self.stream.read_exact(&mut mask)?;
        let mut payload = vec![0; length as usize];
        self.stream.read_exact(&mut payload)?;
        for (index, byte) in payload.iter_mut().enumerate() {
            *byte ^= mask[index % 4];
        }
        let shown = if head[0] & 0x40 != 0 {
            "compressed".into()
        } else if length <= 200 {
            hex(&payload)
        } else {
            format!("{length} bytes")
        };
        self.frames.push(json!([format!("{:02x}", head[0]), shown]));
        self.last = (head[0], payload);
        Ok(Some(head[0] & 0x0f))
    }

    fn follow(&mut self, scenario: &Value, head: &str) -> io::Result<()> {
        let answer = scenario["answer"].as_str().unwrap();
        let key = wire::accept_key(wire::header(head, "Sec-WebSocket-Key").unwrap());
        // The capture writes the answer in Latin-1.
        let sent: Vec<u8> = answer
            .replace("ACCEPT", &key)
            .chars()
            .map(|c| u8::try_from(c).unwrap())
            .collect();
        self.stream.write_all(&sent)?;
        if !answer.contains("ACCEPT") || !answer.replace('\r', "").contains("\n\n") {
            return Ok(());
        }
        let mut closed = false;
        let mut has_closed = false;
        for step in scenario["steps"].as_array().unwrap() {
            match step[0].as_str().unwrap() {
                "read" => closed |= self.read()? == Some(wire::CLOSE),
                "echo" => {
                    closed |= self.read()? == Some(wire::CLOSE);
                    // Not `write_frame`, which has no bit for compression.
                    let mut frame = Vec::new();
                    wire::write_frame(&mut frame, 0, &self.last.1)?;
                    frame[0] = self.last.0;
                    self.stream.write_all(&frame)?;
                }
                "write" => {
                    let bytes = unhex(step[1].as_str().unwrap());
                    self.stream.write_all(&bytes)?;
                    has_closed |= ends_with_close(&bytes);
                }
                "pause" => thread::sleep(Duration::from_millis(step[1].as_u64().unwrap())),
                "end" => return Ok(()),
                other => panic!("unknown step {other}"),
            }
        }
        while !closed {
            match self.read()? {
                None => return Ok(()),
                Some(opcode) => closed = opcode == wire::CLOSE,
            }
        }
        if !has_closed {
            match scenario["answer_close"].as_str() {
                Some(answer) => self.stream.write_all(&unhex(answer))?,
                None => wire::write_frame(&mut self.stream, wire::CLOSE, &self.last.1)?,
            }
        }
        if scenario["linger"] == true {
            while self.stream.read(&mut [0; 4096])? > 0 {}
        }
        Ok(())
    }
}

fn ends_with_close(mut frames: &[u8]) -> bool {
    let mut last = 0;
    while let [first, length, ..] = *frames {
        let (length, start): (usize, usize) = match length & 0x7f {
            126 => (usize::from(u16::from_be_bytes([frames[2], frames[3]])), 4),
            127 => (
                u64::from_be_bytes(frames[2..10].try_into().unwrap()) as usize,
                10,
            ),
            length => (usize::from(length), 2),
        };
        last = first & 0x0f;
        frames = frames.get(start.saturating_add(length)..).unwrap_or(&[]);
    }
    last == wire::CLOSE
}

/// Serve `scenario` until its connection ended. Returns the last request and
/// the frames.
fn serve(listener: &TcpListener, scenario: &Value) -> (String, Vec<Value>) {
    let mut challenge = scenario["challenge"].as_str();
    loop {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        let Ok(head) = wire::read_head(&mut stream) else {
            return (String::new(), Vec::new());
        };
        if let Some(challenge) = challenge.take() {
            stream.write_all(challenge.as_bytes()).unwrap();
            continue;
        }
        let mut server = Server {
            stream,
            last: (0, Vec::new()),
            frames: Vec::new(),
        };
        // The client may be gone before the script ends.
        let _ = server.follow(scenario, &head);
        return (head, server.frames);
    }
}

/// What the capture's page does.
#[derive(Clone)]
struct Client {
    socket: WebSocket,
    log: Rc<RefCell<Vec<Value>>>,
    script: Rc<Value>,
}

impl Client {
    fn act(&self, actions: &Value) {
        for action in actions.as_array().into_iter().flatten() {
            let name = action[0].as_str().unwrap();
            let text = action[1].as_str();
            let result = match name {
                "send" => self.socket.send(text.unwrap()),
                "send_bytes" => self.socket.send(unhex(text.unwrap())),
                "close" => close(&self.socket, &action.as_array().unwrap()[1..]),
                other => panic!("unknown action {other}"),
            };
            self.note(json!([
                name,
                self.socket.ready_state() as u16,
                self.socket.buffered_amount(),
                result.err().map(|error| error.name()),
            ]));
        }
    }

    fn note(&self, event: Value) {
        self.log.borrow_mut().push(event);
    }

    fn state(&self) -> u16 {
        self.socket.ready_state() as u16
    }

    fn listen(&self) {
        self.socket.on_open({
            let this = self.clone();
            move || {
                let socket = &this.socket;
                this.note(json!([
                    "on_open",
                    this.state(),
                    socket.protocol(),
                    socket.extensions()
                ]));
                this.act(&this.script["open"]);
            }
        });
        self.socket.on_message({
            let (this, count) = (self.clone(), Cell::new(0));
            move |event| {
                this.note(match event.data() {
                    MessageData::Text(text) => json!(["on_text", this.state(), text]),
                    MessageData::Binary(bytes) => json!(["on_bytes", this.state(), hex(bytes)]),
                });
                let index = count.replace(count.get() + 1);
                this.act(&this.script["messages"][index]);
            }
        });
        self.socket.on_error({
            let this = self.clone();
            move |_| this.note(json!(["on_error", this.state()]))
        });
        self.socket.on_close({
            let this = self.clone();
            move |event| {
                this.note(json!([
                    "on_close",
                    this.state(),
                    event.code(),
                    event.reason(),
                    event.was_clean()
                ]));
                this.act(&this.script["closed"]);
            }
        });
    }
}

fn close(socket: &WebSocket, arguments: &[Value]) -> Result<(), DomException> {
    match arguments {
        [] => {
            socket.close();
            Ok(())
        }
        [code] => socket.close_with(code.as_u64().unwrap() as u16, ""),
        [code, reason, ..] => {
            socket.close_with(code.as_u64().unwrap() as u16, reason.as_str().unwrap())
        }
    }
}

/// Without the reason in the Close frame of a client that fails the
/// connection, which each client words itself.
fn without_own_words(frames: &Value, failed: bool) -> Vec<Value> {
    let mut frames = frames.as_array().unwrap().clone();
    for frame in &mut frames {
        if failed && frame[0] == "88" {
            let code: String = frame[1].as_str().unwrap().chars().take(4).collect();
            frame[1] = code.into();
        }
    }
    frames
}

#[test]
fn events_and_frames_are_chromiums() {
    let fixture = fixture(include_str!(
        "../../../tests/fidelity/fixtures/websocket-v1/connections-linux.json"
    ));
    let mut app = app();
    let mut wrong = Vec::new();
    let mut requests = 0;
    for (name, scenario) in fixture["scenarios"].as_object().unwrap() {
        if name == TOO_LONG {
            continue;
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let server = thread::spawn({
            let scenario = scenario.clone();
            move || serve(&listener, &scenario)
        });
        let user = scenario["user"].as_str().unwrap_or("");
        let started = Instant::now();
        let client = Client {
            socket: WebSocket::with_protocols(
                format!("ws://{user}{address}/live?room=1"),
                scenario["protocols"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|protocol| protocol.as_str().unwrap()),
            )
            .unwrap(),
            log: Rc::default(),
            script: Rc::new(scenario["client"].clone()),
        };
        client.listen();
        client.act(&client.script["start"]);
        let mut closed = None;
        // A little longer than the last event, in case there is another.
        while closed.is_none_or(|at: Instant| at.elapsed() < Duration::from_millis(20)) {
            app.run_ready_tasks().unwrap();
            let is_last = |event: &Value| event[0] == "on_close";
            if closed.is_none() && client.log.borrow().iter().any(is_last) {
                closed = Some(Instant::now());
            }
            if started.elapsed() > Duration::from_secs(20) {
                break;
            }
            thread::sleep(Duration::from_millis(1));
        }
        if let (Some(seconds), Some(closed)) = (scenario["seconds"].as_f64(), closed) {
            let took = (closed - started).as_secs_f64();
            assert!(
                took > seconds - 0.5,
                "{name}: Chromium waits {seconds} s, not {took} s"
            );
        }
        if !scenario["frames"].is_array() {
            // The client gave up while it connected. If that was before it
            // reached the server, the server still waits for someone.
            let _ = TcpStream::connect(&address);
        }
        let (request, frames) = server.join().unwrap();
        let events = Value::Array(client.log.take());
        if events != scenario["events"] {
            wrong.push(format!(
                "{name}:\n  Div      {events}\n  Chromium {}",
                scenario["events"]
            ));
        }
        let failed = events
            .as_array()
            .unwrap()
            .iter()
            .any(|event| event[0] == "on_error");
        let frames = Value::Array(frames);
        if scenario["frames"].is_array() && !OTHER_FRAMES.contains(&&name[..]) {
            let (found, expected) = (
                without_own_words(&frames, failed),
                without_own_words(&scenario["frames"], failed),
            );
            if found != expected {
                wrong.push(format!(
                    "{name}, frames:\n  Div      {found:?}\n  Chromium {expected:?}"
                ));
            }
        }
        if let Some(expected) = scenario["request"].as_array() {
            requests += 1;
            check_request(name, &request.replace(&address, "HOST"), expected);
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(requests, 6);
}

/// Div sends the headers of Chromium's handshake except those that say who
/// asks: an app has no origin and no languages to tell, and reads the answer
/// uncompressed.
fn check_request(name: &str, request: &str, expected: &[Value]) {
    const NOT_SENT: [&str; 3] = ["Origin", "Accept-Encoding", "Accept-Language"];
    assert_eq!(request.lines().next(), expected[0].as_str(), "{name}");
    for header in &expected[1..] {
        let (header, value) = (header[0].as_str().unwrap(), header[1].as_str().unwrap());
        let expected = (!NOT_SENT.contains(&header)).then_some(value);
        assert_eq!(wire::header(request, header), expected, "{name}: {header}");
    }
    let sends_credentials = expected.iter().any(|header| header[0] == "Authorization");
    assert_eq!(
        wire::header(request, "Authorization").is_some(),
        sends_credentials,
        "{name}"
    );
}

#[test]
fn wrong_arguments_throw_as_in_chromium() {
    let fixture = fixture(include_str!(
        "../../../tests/fidelity/fixtures/websocket-v1/arguments-linux.json"
    ));
    let _app = app();
    // A server that never answers, so the sockets stay in CONNECTING.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("ws://{}/", listener.local_addr().unwrap());
    let name = |result: Result<(), DomException>| json!(result.err().map(|error| error.name()));
    for case in fixture["protocols"].as_array().unwrap() {
        let protocols: Vec<String> = match &case["protocols"] {
            Value::String(protocol) => vec![protocol.clone()],
            list => serde_json::from_value(list.clone()).unwrap(),
        };
        let result = WebSocket::with_protocols(url.clone(), protocols);
        assert_eq!(
            name(result.map(|socket| socket.close())),
            case["error"],
            "{case}"
        );
    }
    for case in fixture["closes"].as_array().unwrap() {
        let socket = WebSocket::new(url.clone()).unwrap();
        let result = close(&socket, case["arguments"].as_array().unwrap());
        assert_eq!(name(result), case["error"], "{case}");
    }
}
