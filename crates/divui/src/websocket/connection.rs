//! One connection: a background task that owns the stream, and the queues
//! between it and the UI thread.

use super::deflate::{Deflater, Inflater};
use super::frame::{self, Decoder, Failure, Incoming};
use super::handshake::{self, Accepted};
use super::transport::{self, Transport};
use super::url::Url;
use super::MessageData;
use async_io::Timer;
use futures_lite::future::or;
use rustls::crypto::SecureRandom;
use std::collections::VecDeque;
use std::future::{poll_fn, Future};
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

/// How many bytes one write or read of the stream may take.
const CHUNK: usize = 64 * 1024;

/// How many bytes of messages may wait for the UI thread before reading
/// stops, so that a busy app slows the server down. Each message also counts
/// for its place in the queue, or empty ones could wait without limit.
const MAX_UNREAD: usize = 1024 * 1024;

/// How long the server may take to answer a Close frame. RFC 6455, section
/// 7.1.1, leaves the time to the client; this and the next are Chrome's.
const ANSWER_LIMIT: Duration = Duration::from_secs(60);

/// How long the server may take to end the stream after the closing
/// handshake.
const END_LIMIT: Duration = Duration::from_secs(2);

/// The longest time to connect. More would overflow the clock.
const MAX_CONNECT: Duration = Duration::from_secs(24 * 60 * 60);

/// How many rounds of reading and writing run before other background tasks
/// get their turn.
const ROUNDS: usize = 32;

/// What to connect to, and how.
pub(super) struct Request {
    pub(super) url: Url,
    pub(super) protocols: Vec<String>,
    pub(super) headers: Vec<(String, String)>,
    pub(super) connect_timeout: Duration,
    pub(super) max_message: usize,
}

/// What the connection tells the UI thread.
#[derive(Debug)]
pub(super) enum Event {
    Open {
        protocol: String,
        extensions: String,
    },
    Message(MessageData),
    /// The server started the closing handshake.
    Closing,
    /// The last event.
    Closed(Closed),
}

#[derive(Debug)]
pub(super) struct Closed {
    /// Why the connection failed, if it did.
    pub(super) error: Option<String>,
    pub(super) code: u16,
    pub(super) reason: String,
    pub(super) was_clean: bool,
}

/// How the UI thread ends the connection.
#[derive(Debug)]
pub(super) enum Ending {
    /// The closing handshake, after the messages already queued.
    Handshake { code: Option<u16>, reason: String },
    /// Fail the connection: it was not established yet.
    Fail,
}

/// The queues between the UI thread and the connection's task.
#[derive(Default)]
pub(super) struct Shared {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    outgoing: VecDeque<MessageData>,
    ending: Option<Ending>,
    connection: Option<Waker>,
    events: VecDeque<Event>,
    /// The size of the messages in `events`, with their places.
    unread: usize,
    /// Bytes of messages written since the UI thread last looked.
    written: u64,
    ui: Option<Waker>,
    /// Nobody listens to the socket any more.
    abandoned: bool,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .expect("the socket's queue lock is not poisoned")
    }

    pub(super) fn send(&self, message: MessageData) {
        self.tell_connection(|state| state.outgoing.push_back(message));
    }

    pub(super) fn end(&self, ending: Ending) {
        self.tell_connection(|state| state.ending = Some(ending));
    }

    /// The scope of the socket is gone. What was sent before still goes out,
    /// for as long as the server takes it, and what arrives is dropped.
    pub(super) fn abandon(&self, ending: Option<Ending>) {
        self.tell_connection(|state| {
            state.abandoned = true;
            state
                .events
                .retain(|event| !matches!(event, Event::Message(_)));
            state.unread = 0;
            if ending.is_some() {
                state.ending = ending;
            }
        });
    }

    fn tell_connection(&self, change: impl FnOnce(&mut State)) {
        let waker = {
            let mut state = self.lock();
            change(&mut state);
            state.connection.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    fn tell_ui(&self, change: impl FnOnce(&mut State)) {
        let waker = {
            let mut state = self.lock();
            change(&mut state);
            state.ui.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    fn push(&self, event: Event) {
        self.tell_ui(|state| {
            if let Event::Message(message) = &event {
                if state.abandoned {
                    return;
                }
                state.unread += message.len() + size_of::<Event>();
            }
            state.events.push_back(event);
        });
    }

    /// The events since the last call, and how many bytes of messages were
    /// written to the stream. Waits until there is either.
    pub(super) async fn next(&self) -> (VecDeque<Event>, u64) {
        poll_fn(|cx| {
            let mut state = self.lock();
            if state.events.is_empty() && state.written == 0 {
                state.ui = Some(cx.waker().clone());
                return Poll::Pending;
            }
            let events = std::mem::take(&mut state.events);
            let written = std::mem::take(&mut state.written);
            // Reading goes on if it had stopped.
            let resumed = std::mem::take(&mut state.unread) >= MAX_UNREAD;
            let waker = resumed.then(|| state.connection.take()).flatten();
            drop(state);
            if let Some(waker) = waker {
                waker.wake();
            }
            Poll::Ready((events, written))
        })
        .await
    }

    /// Wait until the UI thread ends a connection that is being opened.
    async fn ended(&self) {
        poll_fn(|cx| {
            let mut state = self.lock();
            if state.ending.is_some() {
                return Poll::Ready(());
            }
            state.connection = Some(cx.waker().clone());
            Poll::Pending
        })
        .await
    }
}

/// Open the connection and serve it to its end. The last event is
/// [`Event::Closed`].
pub(super) async fn run(request: Request, shared: Arc<Shared>) {
    let deadline = Instant::now() + request.connect_timeout.min(MAX_CONNECT);
    let opened = or(
        connect(&request, deadline),
        or(
            async {
                Timer::at(deadline).await;
                Err("connecting took too long".to_owned())
            },
            async {
                shared.ended().await;
                Err("the socket was closed before the connection was established".to_owned())
            },
        ),
    )
    .await;
    let (stream, accepted, received) = match opened {
        Ok(opened) => opened,
        Err(error) => return shared.push(Event::Closed(Closed::abnormal(Some(error)))),
    };
    shared.push(Event::Open {
        protocol: accepted.protocol,
        extensions: accepted.extensions,
    });
    let mut connection = Connection {
        shared,
        stream,
        input: vec![0; CHUNK],
        decoder: Decoder::new(
            request.max_message,
            accepted.deflate.map(|_| Inflater::new()),
        ),
        deflater: accepted.deflate.and_then(Deflater::new),
        output: Output::default(),
        pong: None,
        close_sent: false,
        received_close: None,
        limit: None,
    };
    let end = match connection.take(&received) {
        Ok(()) => poll_fn(|cx| connection.poll(cx)).await,
        Err(failure) => End::Failed(failure),
    };
    connection.finish(end).await;
}

/// The opening handshake, from the host's name to the server's answer. Also
/// returns the bytes that followed the answer.
///
/// The name and password of a URL are sent when the server asks for them, as
/// Chrome does, on a second connection.
async fn connect(
    request: &Request,
    deadline: Instant,
) -> Result<(Transport, Accepted, Vec<u8>), String> {
    let mut headers = request.headers.clone();
    loop {
        let mut stream = transport::open(&request.url, deadline).await?;
        let mut nonce = [0; 16];
        fill_random(&mut nonce)?;
        let key = handshake::key(nonce);
        let head = handshake::request(&request.url, &key, &request.protocols, &headers);
        let (answer, received) = stream.exchange(&head).await?;
        if answer.asks_for_credentials() && !handshake::has_header(&headers, AUTHORIZATION) {
            if let Some(credentials) = request.url.credentials() {
                headers.push((AUTHORIZATION.into(), handshake::basic(&credentials)));
                continue;
            }
        }
        let accepted = answer.accept(&key, &request.protocols)?;
        return Ok((stream, accepted, received));
    }
}

const AUTHORIZATION: &str = "Authorization";

/// Bytes from the system's secure generator, as RFC 6455, section 10.3,
/// wants for masks.
fn fill_random(bytes: &mut [u8]) -> Result<(), String> {
    static RANDOM: OnceLock<&'static dyn SecureRandom> = OnceLock::new();
    RANDOM
        .get_or_init(|| rustls::crypto::ring::default_provider().secure_random)
        .fill(bytes)
        .map_err(|_| "the system gave no random numbers".to_owned())
}

impl Closed {
    /// The end of a connection without a closing handshake. RFC 6455,
    /// section 7.1.5, gives it the code 1006. Only a connection that the
    /// client fails has an `error`.
    fn abnormal(error: Option<String>) -> Self {
        Self {
            error,
            code: 1006,
            reason: String::new(),
            was_clean: false,
        }
    }
}

/// How an open connection ended.
enum End {
    /// After a closing handshake.
    Clean { code: Option<u16>, reason: String },
    /// The stream ended or broke before one, or the server took too long.
    Lost,
    /// The client fails the connection.
    Failed(Failure),
}

/// A message that waits for the stream.
struct Waiting {
    /// Where its payload starts and ends, counted from the first byte of the
    /// connection.
    start: u64,
    end: u64,
    /// The size of the message as the app gave it.
    size: u64,
    /// How much of that was reported as written.
    reported: u64,
}

/// Frames that wait for the stream.
#[derive(Default)]
struct Output {
    bytes: Vec<u8>,
    /// How many of `bytes` the stream took.
    taken: usize,
    /// How many bytes the stream took since the connection opened.
    sent: u64,
    messages: VecDeque<Waiting>,
    /// The stream may hold bytes that it has not sent.
    unflushed: bool,
}

impl Output {
    /// Add a frame. Returns where its payload starts.
    fn push(&mut self, opcode: u8, payload: &[u8]) -> Result<usize, Failure> {
        let mut mask = [0; 4];
        fill_random(&mut mask).map_err(|error| Failure::new(1011, error))?;
        Ok(frame::write(&mut self.bytes, opcode, mask, payload))
    }

    /// Add the frame of a whole message, compressed if there is a `deflater`
    /// that takes it.
    fn push_message(
        &mut self,
        message: &MessageData,
        deflater: Option<&mut Deflater>,
    ) -> Result<(), Failure> {
        let opcode = match message {
            MessageData::Text(_) => frame::TEXT,
            MessageData::Binary(_) => frame::BINARY,
        };
        let bytes = message.as_bytes();
        let start = match deflater.filter(|deflater| deflater.takes(bytes)) {
            Some(deflater) => self.push(opcode | frame::COMPRESSED, &deflater.deflate(bytes)?)?,
            None => self.push(opcode, bytes)?,
        };
        self.messages.push_back(Waiting {
            start: self.sent + (start - self.taken) as u64,
            end: self.sent + self.waiting().len() as u64,
            size: bytes.len() as u64,
            reported: 0,
        });
        Ok(())
    }

    fn waiting(&self) -> &[u8] {
        &self.bytes[self.taken..]
    }

    /// Note that the stream took `count` more bytes. Returns how many bytes
    /// of messages that were. A compressed message counts at its end.
    fn take(&mut self, count: usize) -> u64 {
        self.taken += count;
        self.sent += count as u64;
        let mut written = 0;
        while let Some(message) = self.messages.front_mut() {
            let done = self.sent >= message.end;
            let so_far = if done {
                message.size
            } else if message.size == message.end - message.start {
                self.sent.saturating_sub(message.start)
            } else {
                0
            };
            written += so_far - message.reported;
            message.reported = so_far;
            if !done {
                break;
            }
            self.messages.pop_front();
        }
        self.unflushed = true;
        if self.taken == self.bytes.len() {
            self.taken = 0;
            self.bytes.clear();
            // One large message should not hold its memory for good.
            self.bytes.shrink_to(CHUNK);
        } else if self.taken >= CHUNK && self.taken >= self.bytes.len() / 2 {
            // There may always be more to send, so do not wait for the end.
            self.bytes.drain(..self.taken);
            self.taken = 0;
        }
        written
    }
}

struct Connection {
    shared: Arc<Shared>,
    stream: Transport,
    input: Vec<u8>,
    decoder: Decoder,
    /// Set if messages are sent compressed.
    deflater: Option<Deflater>,
    output: Output,
    /// The payload of the latest Ping without an answer. RFC 6455, section
    /// 5.5.3, lets one Pong answer all that came before it.
    pong: Option<Vec<u8>>,
    close_sent: bool,
    received_close: Option<(Option<u16>, String)>,
    /// When to stop waiting for the server to end the connection.
    limit: Option<Timer>,
}

impl Connection {
    fn poll(&mut self, cx: &mut Context<'_>) -> Poll<End> {
        let mut moved = true;
        for _ in 0..ROUNDS {
            moved = match self.round(cx) {
                Ok(moved) => moved,
                Err(end) => return Poll::Ready(end),
            };
            if !moved {
                break;
            }
        }
        if self.limit.is_none() && self.shared.lock().abandoned {
            // The Close frame may wait behind messages that the server does
            // not take, and nobody else would give them up.
            self.limit_wait();
        }
        // A server that never stops sending has no more time than a silent
        // one.
        let late = self
            .limit
            .as_mut()
            .is_some_and(|limit| Pin::new(limit).poll(cx).is_ready());
        if late {
            return Poll::Ready(self.ended());
        }
        if moved {
            cx.waker().wake_by_ref();
        }
        Poll::Pending
    }

    /// Queue, write and read once. Returns whether anything moved; if not,
    /// the task is woken when something can.
    fn round(&mut self, cx: &mut Context<'_>) -> Result<bool, End> {
        let mut moved = self.queue_output(cx).map_err(End::Failed)?;
        moved |= self.write(cx)?;
        moved |= self.read(cx)?;
        Ok(moved)
    }

    /// Turn what the UI thread sent into frames.
    fn queue_output(&mut self, cx: &mut Context<'_>) -> Result<bool, Failure> {
        // The UI thread needs the lock to send, so it is never held for long.
        self.shared.lock().connection = Some(cx.waker().clone());
        if self.close_sent {
            return Ok(false);
        }
        let mut queued = false;
        if let Some(payload) = self.pong.take() {
            self.output.push(frame::PONG, &payload)?;
            queued = true;
        }
        while self.output.waiting().len() < CHUNK {
            let message = self.shared.lock().outgoing.pop_front();
            let Some(message) = message else {
                break;
            };
            self.output.push_message(&message, self.deflater.as_mut())?;
            queued = true;
        }
        let ending = {
            let mut state = self.shared.lock();
            if !state.outgoing.is_empty() {
                return Ok(queued);
            }
            state.ending.take()
        };
        match ending {
            None => Ok(queued),
            Some(Ending::Fail) => Err(Failure::new(
                1001,
                "the socket was closed before the connection was established",
            )),
            Some(Ending::Handshake { code, reason }) => {
                self.send_close(code, &reason)?;
                Ok(true)
            }
        }
    }

    fn send_close(&mut self, code: Option<u16>, reason: &str) -> Result<(), Failure> {
        let payload = frame::close_payload(code, reason);
        self.output.push(frame::CLOSE, &payload)?;
        self.close_sent = true;
        self.limit_wait();
        Ok(())
    }

    /// Start to wait for the server, which has a Close frame or will get one.
    fn limit_wait(&mut self) {
        self.limit = Some(Timer::after(if self.received_close.is_some() {
            END_LIMIT
        } else {
            ANSWER_LIMIT
        }));
    }

    fn write(&mut self, cx: &mut Context<'_>) -> Result<bool, End> {
        let waiting = self.output.waiting();
        if !waiting.is_empty() {
            let chunk = &waiting[..waiting.len().min(CHUNK)];
            match self.stream.poll_write(cx, chunk) {
                Poll::Ready(Ok(count)) if count > 0 => {
                    let written = self.output.take(count);
                    if written > 0 {
                        self.shared.tell_ui(|state| state.written += written);
                    }
                    if self.limit.is_some() {
                        // The server cannot answer before it has everything.
                        self.limit_wait();
                    }
                    return Ok(true);
                }
                Poll::Ready(Ok(_)) => return Err(self.ended()),
                Poll::Ready(Err(_)) => return self.write_failed(),
                Poll::Pending => return Ok(false),
            }
        }
        if self.output.unflushed {
            match self.stream.poll_flush(cx) {
                Poll::Ready(Ok(())) => self.output.unflushed = false,
                Poll::Ready(Err(_)) => return self.write_failed(),
                Poll::Pending => {}
            }
        }
        Ok(false)
    }

    /// The server may have closed the connection properly, and its last
    /// frames may wait to be read, so reading decides how it ended.
    fn write_failed(&mut self) -> Result<bool, End> {
        if self.close_sent && self.output.bytes.is_empty() {
            return Err(self.ended());
        }
        self.output = Output::default();
        self.close_sent = true;
        self.limit = Some(Timer::after(END_LIMIT));
        Ok(true)
    }

    fn read(&mut self, cx: &mut Context<'_>) -> Result<bool, End> {
        if self.shared.lock().unread >= MAX_UNREAD {
            return Ok(false);
        }
        let mut input = std::mem::take(&mut self.input);
        let result = match self.stream.poll_read(cx, &mut input) {
            Poll::Ready(Ok(0)) | Poll::Ready(Err(_)) => Err(self.ended()),
            Poll::Ready(Ok(count)) => match self.take(&input[..count]) {
                Ok(()) => Ok(true),
                Err(failure) => Err(End::Failed(failure)),
            },
            Poll::Pending => Ok(false),
        };
        self.input = input;
        result
    }

    /// Act on received bytes. Nothing may follow a Close frame: RFC 6455,
    /// section 5.5.1, discards it, but Chrome fails the connection.
    fn take(&mut self, mut bytes: &[u8]) -> Result<(), Failure> {
        loop {
            if self.received_close.is_some() && !bytes.is_empty() {
                return Err(Failure::protocol(
                    "the server sent more after a Close frame",
                ));
            }
            let Some(item) = self.decoder.read(&mut bytes)? else {
                break;
            };
            match item {
                Incoming::Message(message) => self.shared.push(Event::Message(message)),
                Incoming::Ping(payload) => self.pong = Some(payload),
                Incoming::Pong => {}
                Incoming::Close { code, reason } => {
                    self.shared.push(Event::Closing);
                    if !self.close_sent {
                        // The answer repeats the code and reason. No message
                        // may follow it, so what waits is not sent.
                        self.shared.lock().outgoing.clear();
                        self.send_close(code, &reason)?;
                    }
                    self.received_close = Some((code, reason));
                    self.limit_wait();
                }
            }
        }
        Ok(())
    }

    /// The end of a stream that has nothing more to give.
    fn ended(&mut self) -> End {
        match self.received_close.take() {
            Some((code, reason)) => End::Clean { code, reason },
            None => End::Lost,
        }
    }

    /// Tell the UI thread first, then say goodbye to the server.
    async fn finish(mut self, end: End) {
        let (closed, goodbye) = match end {
            End::Clean { code, reason } => (
                Closed {
                    error: None,
                    // RFC 6455, section 7.1.5: 1005 is "no code".
                    code: code.unwrap_or(1005),
                    reason,
                    was_clean: true,
                },
                None,
            ),
            End::Lost => (Closed::abnormal(None), None),
            End::Failed(failure) => (Closed::abnormal(Some(failure.message)), Some(failure.code)),
        };
        let lost = goodbye.is_none() && !closed.was_clean;
        self.shared.push(Event::Closed(closed));
        if lost {
            return;
        }
        if let (Some(code), false) = (goodbye, self.close_sent) {
            if self.send_close(Some(code), "").is_err() {
                return;
            }
        }
        // A stream that is dropped while it holds unread data is reset, and
        // the server would lose the Close frame. So end the writing side
        // first and read to the end.
        or(
            async {
                let _ = self.drain(goodbye.is_some()).await;
            },
            async {
                Timer::after(END_LIMIT).await;
            },
        )
        .await;
    }

    async fn drain(&mut self, until_end: bool) -> std::io::Result<()> {
        while !self.output.waiting().is_empty() {
            let count = poll_fn(|cx| {
                let waiting = self.output.waiting();
                self.stream
                    .poll_write(cx, &waiting[..waiting.len().min(CHUNK)])
            })
            .await?;
            if count == 0 {
                return Ok(());
            }
            self.output.take(count);
        }
        self.stream.finish_writing().await?;
        while until_end && poll_fn(|cx| self.stream.poll_read(cx, &mut self.input)).await? > 0 {}
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_closing_handshake_takes_as_long_as_in_chromium() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../tests/fidelity/fixtures/websocket-v1/connections-linux.json"
        ))
        .unwrap();
        for (name, limit) in [
            ("client_close_never_answered", ANSWER_LIMIT),
            ("client_close_server_lingers", END_LIMIT),
            ("server_close_lingers", END_LIMIT),
        ] {
            let seconds = fixture["scenarios"][name]["seconds"].as_u64();
            assert_eq!(seconds, Some(limit.as_secs()), "{name}");
        }
    }

    #[test]
    fn output_that_never_runs_dry_does_not_pile_up() {
        let mut output = Output::default();
        let message = MessageData::Binary(vec![1; 10_000]);
        let (mut given, mut written) = (0, 0);
        for _ in 0..1000 {
            while output.waiting().len() < CHUNK {
                output.push_message(&message, None).unwrap();
                given += 10_000;
            }
            written += output.take(9_999);
            assert!(output.bytes.len() < 4 * CHUNK, "{}", output.bytes.len());
        }
        let left = output.waiting().len();
        assert!(left > 0 && written < given);
        assert_eq!(written + output.take(left), given);
    }

    #[test]
    fn what_was_written_counts_in_the_size_of_the_messages() {
        let mut output = Output::default();
        let text = |length| MessageData::Text("a".repeat(length));
        output.push(frame::PONG, b"abc").unwrap();
        output.push_message(&text(10), None).unwrap();
        output.push_message(&text(0), None).unwrap();
        output.push_message(&text(5), None).unwrap();
        // A frame's header and mask are 6 bytes.
        assert_eq!(output.take(9 + 6), 0);
        assert_eq!(output.take(4), 4);
        assert_eq!(output.take(6 + 6 + 6 + 2), 8);
        assert_eq!(output.take(3), 3);
        assert!(output.waiting().is_empty() && output.messages.is_empty());

        let mut deflater =
            Deflater::new(super::super::deflate::Parameters::parse("permessage-deflate").unwrap());
        output.push_message(&text(1000), deflater.as_mut()).unwrap();
        let length = output.waiting().len();
        assert!(length < 100);
        assert_eq!(output.take(length - 1), 0);
        assert_eq!(output.take(1), 1000);
    }

    #[test]
    fn a_flood_of_empty_messages_stops_reading_too() {
        let shared = Shared::default();
        let mut count = 0;
        while shared.lock().unread < MAX_UNREAD {
            assert!(count < 100_000, "nothing stops the server");
            shared.push(Event::Message(MessageData::Text(String::new())));
            count += 1;
        }
    }

    /// An open connection, and the server's end of it.
    fn connection() -> (Connection, std::net::TcpStream) {
        use std::net::{TcpListener, TcpStream};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let connection = Connection {
            shared: Arc::default(),
            stream: Transport::Tcp(async_io::Async::new(client).unwrap()),
            input: vec![0; CHUNK],
            decoder: Decoder::new(1 << 20, None),
            deflater: None,
            output: Output::default(),
            pong: None,
            close_sent: false,
            received_close: None,
            limit: None,
        };
        (connection, listener.accept().unwrap().0)
    }

    #[test]
    fn a_server_that_never_stops_sending_gets_no_more_time() {
        use std::io::Write;
        let (mut connection, mut server) = connection();
        // More Pings than one turn reads with this small buffer.
        server.write_all(&b"\x89\x00".repeat(4096)).unwrap();
        connection.input = vec![0; 16];
        connection.close_sent = true;
        connection.limit = Some(Timer::after(Duration::ZERO));
        let end = connection.poll(&mut Context::from_waker(Waker::noop()));
        assert!(matches!(end, Poll::Ready(End::Lost)));
    }

    #[test]
    fn messages_of_a_socket_whose_scope_is_gone_do_not_wait_forever() {
        // The server's end stays open and reads nothing.
        let (mut connection, _server) = connection();
        let mut cx = Context::from_waker(Waker::noop());
        // The Close frame has to wait behind the second message.
        for _ in 0..2 {
            let message = MessageData::Binary(vec![0; 32 << 20]);
            connection.shared.send(message);
        }
        let started = Instant::now();
        while started.elapsed() < Duration::from_millis(200) {
            assert!(connection.poll(&mut cx).is_pending());
        }
        assert!(connection.limit.is_none(), "an app may take its time");
        connection.shared.abandon(Some(Ending::Handshake {
            code: Some(1001),
            reason: String::new(),
        }));
        assert!(connection.poll(&mut cx).is_pending());
        assert!(!connection.close_sent && connection.limit.is_some());
        connection.limit = Some(Timer::after(Duration::ZERO));
        assert!(matches!(connection.poll(&mut cx), Poll::Ready(End::Lost)));
    }

    #[test]
    fn what_arrives_for_nobody_is_dropped() {
        let shared = Shared::default();
        let message = || Event::Message(MessageData::Binary(vec![0; MAX_UNREAD]));
        shared.push(message());
        shared.abandon(None);
        shared.push(message());
        assert_eq!(shared.lock().unread, 0);
        assert!(shared.lock().events.is_empty());
        // The last event still comes, so that the UI task ends.
        shared.push(Event::Closed(Closed::abnormal(None)));
        assert_eq!(shared.lock().events.len(), 1);
    }
}
