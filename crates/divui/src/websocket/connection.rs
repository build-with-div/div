//! One connection: a background task that owns the stream, and the queues
//! between it and the UI thread.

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
/// stops, so that a busy app slows the server down.
const MAX_UNREAD: usize = 1024 * 1024;

/// How long the server may take to answer a Close frame, and to end the
/// stream after the closing handshake. RFC 6455, section 7.1.1, leaves the
/// time to the client.
const CLOSE_LIMIT: Duration = Duration::from_secs(5);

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
    /// The size of the messages in `events`.
    unread: usize,
    /// Bytes of messages written since the UI thread last looked.
    written: u64,
    ui: Option<Waker>,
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
                state.unread += message.len();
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
    let deadline = Instant::now() + request.connect_timeout;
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
        Err(error) => return shared.push(Event::Closed(Closed::abnormal(error))),
    };
    shared.push(Event::Open {
        protocol: accepted.protocol,
        extensions: accepted.extensions,
    });
    let mut connection = Connection {
        shared,
        stream,
        input: vec![0; CHUNK],
        decoder: Decoder::new(request.max_message),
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
async fn connect(
    request: &Request,
    deadline: Instant,
) -> Result<(Transport, Accepted, Vec<u8>), String> {
    let mut stream = transport::open(&request.url, deadline).await?;
    let mut nonce = [0; 16];
    fill_random(&mut nonce)?;
    let key = handshake::key(nonce);
    let head = handshake::request(&request.url, &key, &request.protocols, &request.headers);
    let (answer, received) = stream.exchange(&head).await?;
    let accepted = answer.accept(&key, &request.protocols)?;
    Ok((stream, accepted, received))
}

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
    /// section 7.1.5, gives it the code 1006.
    fn abnormal(error: String) -> Self {
        Self {
            error: Some(error),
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
    /// The stream ended or broke before one.
    Lost(String),
    /// The client fails the connection.
    Failed(Failure),
}

/// Frames that wait for the stream.
#[derive(Default)]
struct Output {
    bytes: Vec<u8>,
    /// How many of `bytes` the stream took.
    taken: usize,
    /// Where in `bytes` the payloads of messages are.
    payloads: VecDeque<std::ops::Range<usize>>,
    /// The stream may hold bytes that it has not sent.
    unflushed: bool,
}

impl Output {
    fn push(&mut self, opcode: u8, payload: &[u8], is_message: bool) -> Result<(), Failure> {
        let mut mask = [0; 4];
        fill_random(&mut mask).map_err(|error| Failure::new(1011, error))?;
        let start = frame::write(&mut self.bytes, opcode, mask, payload);
        if is_message {
            self.payloads.push_back(start..self.bytes.len());
        }
        Ok(())
    }

    fn waiting(&self) -> &[u8] {
        &self.bytes[self.taken..]
    }

    /// Note that the stream took `count` more bytes. Returns how many of
    /// them were payload of messages.
    fn take(&mut self, count: usize) -> u64 {
        let (from, to) = (self.taken, self.taken + count);
        let mut payload = 0;
        while let Some(range) = self.payloads.front() {
            payload += range.end.min(to).saturating_sub(range.start.max(from));
            if range.end > to {
                break;
            }
            self.payloads.pop_front();
        }
        self.taken = to;
        self.unflushed = true;
        if self.taken == self.bytes.len() {
            self.taken = 0;
            self.bytes.clear();
            // One large message should not hold its memory for good.
            self.bytes.shrink_to(CHUNK);
        }
        payload as u64
    }
}

struct Connection {
    shared: Arc<Shared>,
    stream: Transport,
    input: Vec<u8>,
    decoder: Decoder,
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
        for _ in 0..ROUNDS {
            match self.round(cx) {
                Ok(true) => {}
                Ok(false) => {
                    let late = self
                        .limit
                        .as_mut()
                        .is_some_and(|limit| Pin::new(limit).poll(cx).is_ready());
                    return if late {
                        Poll::Ready(self.ended("the server did not finish the closing handshake"))
                    } else {
                        Poll::Pending
                    };
                }
                Err(end) => return Poll::Ready(end),
            }
        }
        cx.waker().wake_by_ref();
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
        let mut state = self.shared.lock();
        state.connection = Some(cx.waker().clone());
        if self.close_sent {
            return Ok(false);
        }
        let mut queued = false;
        if let Some(payload) = self.pong.take() {
            self.output.push(frame::PONG, &payload, false)?;
            queued = true;
        }
        while self.output.waiting().len() < CHUNK {
            let Some(message) = state.outgoing.pop_front() else {
                break;
            };
            let opcode = match message {
                MessageData::Text(_) => frame::TEXT,
                MessageData::Binary(_) => frame::BINARY,
            };
            self.output.push(opcode, message.as_bytes(), true)?;
            queued = true;
        }
        if !state.outgoing.is_empty() {
            return Ok(queued);
        }
        match state.ending.take() {
            None => Ok(queued),
            Some(Ending::Fail) => Err(Failure::new(
                1001,
                "the socket was closed before the connection was established",
            )),
            Some(Ending::Handshake { code, reason }) => {
                drop(state);
                self.send_close(code, &reason)?;
                Ok(true)
            }
        }
    }

    fn send_close(&mut self, code: Option<u16>, reason: &str) -> Result<(), Failure> {
        let payload = frame::close_payload(code, reason);
        self.output.push(frame::CLOSE, &payload, false)?;
        self.close_sent = true;
        self.limit = Some(Timer::after(CLOSE_LIMIT));
        Ok(())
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
                    return Ok(true);
                }
                Poll::Ready(Ok(_)) => return Err(self.ended("the stream takes no more data")),
                Poll::Ready(Err(error)) => return self.write_failed(&error),
                Poll::Pending => return Ok(false),
            }
        }
        if self.output.unflushed {
            match self.stream.poll_flush(cx) {
                Poll::Ready(Ok(())) => self.output.unflushed = false,
                Poll::Ready(Err(error)) => return self.write_failed(&error),
                Poll::Pending => {}
            }
        }
        Ok(false)
    }

    /// The server may have closed the connection properly, and its last
    /// frames may wait to be read, so reading decides how it ended.
    fn write_failed(&mut self, error: &std::io::Error) -> Result<bool, End> {
        if self.close_sent && self.output.bytes.is_empty() {
            return Err(self.ended(&format!("the connection was lost: {error}")));
        }
        self.output = Output::default();
        self.close_sent = true;
        self.limit = Some(Timer::after(CLOSE_LIMIT));
        Ok(true)
    }

    fn read(&mut self, cx: &mut Context<'_>) -> Result<bool, End> {
        if self.shared.lock().unread >= MAX_UNREAD {
            return Ok(false);
        }
        let mut input = std::mem::take(&mut self.input);
        let result = match self.stream.poll_read(cx, &mut input) {
            Poll::Ready(Ok(0)) => Err(self.ended("the server ended the connection")),
            Poll::Ready(Ok(count)) => match self.take(&input[..count]) {
                Ok(()) => Ok(true),
                Err(failure) => Err(End::Failed(failure)),
            },
            Poll::Ready(Err(error)) => {
                Err(self.ended(&format!("the connection was lost: {error}")))
            }
            Poll::Pending => Ok(false),
        };
        self.input = input;
        result
    }

    /// Act on received bytes. Whatever follows a Close frame is ignored (RFC
    /// 6455, section 5.5.1).
    fn take(&mut self, mut bytes: &[u8]) -> Result<(), Failure> {
        while self.received_close.is_none() {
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
                        // The answer repeats the code (section 5.5.1). No
                        // message may follow it, so what waits is not sent.
                        self.shared.lock().outgoing.clear();
                        self.send_close(code, "")?;
                    }
                    self.limit = Some(Timer::after(CLOSE_LIMIT));
                    self.received_close = Some((code, reason));
                }
            }
        }
        Ok(())
    }

    /// The end of a stream that has nothing more to give.
    fn ended(&mut self, why: &str) -> End {
        match self.received_close.take() {
            Some((code, reason)) => End::Clean { code, reason },
            None => End::Lost(why.to_owned()),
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
            End::Lost(why) => (Closed::abnormal(why), None),
            End::Failed(failure) => (Closed::abnormal(failure.message), Some(failure.code)),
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
                Timer::after(CLOSE_LIMIT).await;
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
