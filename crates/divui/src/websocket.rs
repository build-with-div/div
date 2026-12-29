//! WebSockets: messages both ways over one connection that stays open.
//!
//! [`WebSocket`] is the web's `WebSocket` in Rust. It connects as soon as it
//! is made, a background task owns the connection, and its events run on the
//! UI thread between input events and frames, so a listener can update
//! signals. The names, states, errors and order of events are the web's.
//!
//! ```no_run
//! use div::create_signal;
//! use div::websocket::{MessageData, WebSocket};
//!
//! # fn demo() -> Result<(), div::DomException> {
//! let last = create_signal(String::new());
//! let socket = WebSocket::new("wss://example.com/prices")?;
//! socket.on_open({
//!     let socket = socket.clone();
//!     move || {
//!         let _ = socket.send("subscribe");
//!     }
//! });
//! socket.on_message(move |event| {
//!     if let MessageData::Text(text) = event.data() {
//!         last.set(text.clone());
//!     }
//! });
//! socket.on_close(|event| println!("closed: {} {}", event.code(), event.reason()));
//! # Ok(())
//! # }
//! ```
//!
//! # How long a socket lives
//!
//! A socket made while a reactive scope is current, for example inside a
//! component, belongs to that scope: when the component unmounts or its
//! window closes, the connection is closed with the code 1001 ("going away")
//! and no listener runs any more. Messages already sent still go out, unless
//! the server takes none of them for a minute. Without a scope the socket stays open until
//! [`close`](WebSocket::close) or the server ends it. As on the web,
//! dropping the last [`WebSocket`] does not close it.
//!
//! # TLS and proxies
//!
//! They work as in [`http`](crate::http): certificates are checked against
//! the operating system's store, and the environment variables `ALL_PROXY`,
//! `HTTPS_PROXY`, `HTTP_PROXY` and `NO_PROXY` name a proxy, which is asked
//! for a tunnel with `CONNECT` for both `ws:` and `wss:`. A SOCKS proxy is
//! ignored: the connection is made without it.
//!
//! # Differences from the web
//!
//! - An app has no page address. So a URL has to be absolute, and no `Origin`
//!   header or cookie is sent. [`WebSocketBuilder::header`] adds either for a
//!   server that asks for it.
//! - A host name outside ASCII has to be written in its `xn--` form.
//! - Binary messages are always bytes; there is no `binaryType`.
//! - A message larger than [`DEFAULT_MAX_MESSAGE`] fails the connection,
//!   unless [`WebSocketBuilder::max_message`] allows it.
//! - [`ErrorEvent::message`] says what went wrong, which script cannot read.

mod connection;
mod deadline;
mod deflate;
mod frame;
mod handshake;
mod sha1;
mod transport;
mod url;

use crate::document::DocumentInner;
use crate::task::Live;
use crate::{Document, DomException};
use connection::{Ending, Event, Shared};
use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The largest message received by default: 64 MiB.
pub const DEFAULT_MAX_MESSAGE: usize = 64 * 1024 * 1024;

/// How long the events of one socket may run before the UI thread's other
/// tasks get their turn.
const TURN: Duration = Duration::from_millis(4);

/// The longest reason [`WebSocket::close_with`] takes, in bytes: a control
/// frame's payload without the code.
const MAX_REASON: usize = frame::MAX_CONTROL - 2;

/// The state of a socket, the web's `readyState`. The numbers are the web's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum ReadyState {
    /// `CONNECTING`: the connection is not established yet.
    Connecting = 0,
    /// `OPEN`: messages can be sent and received.
    Open = 1,
    /// `CLOSING`: the closing handshake is under way, or `close` was called.
    Closing = 2,
    /// `CLOSED`: the connection has ended or could not be opened.
    Closed = 3,
}

/// The content of a message: text or bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageData {
    /// A text message.
    Text(String),
    /// A binary message.
    Binary(Vec<u8>),
}

impl MessageData {
    /// The text of a text message.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            Self::Binary(_) => None,
        }
    }

    /// The message's bytes; a text's are UTF-8.
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Text(text) => text.as_bytes(),
            Self::Binary(bytes) => bytes,
        }
    }

    fn len(&self) -> usize {
        self.as_bytes().len()
    }
}

impl From<String> for MessageData {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<&str> for MessageData {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<Vec<u8>> for MessageData {
    fn from(bytes: Vec<u8>) -> Self {
        Self::Binary(bytes)
    }
}

impl From<&[u8]> for MessageData {
    fn from(bytes: &[u8]) -> Self {
        Self::Binary(bytes.to_vec())
    }
}

/// A `message` event, the web's `MessageEvent`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageEvent {
    data: MessageData,
    origin: Rc<str>,
}

impl MessageEvent {
    /// The message.
    pub fn data(&self) -> &MessageData {
        &self.data
    }

    /// The message's text, or `None` for a binary message.
    pub fn text(&self) -> Option<&str> {
        self.data.as_text()
    }

    /// The origin of the socket's URL, such as `wss://example.com`.
    pub fn origin(&self) -> &str {
        &self.origin
    }
}

/// An `error` event: the connection could not be opened, or the server broke
/// the protocol. A `close` event follows it. A connection that is merely lost
/// has no `error` event, only a `close` event with the code 1006.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorEvent {
    message: String,
}

impl ErrorEvent {
    /// What went wrong, in English, for a log. On the web only the browser's
    /// console shows this.
    pub fn message(&self) -> &str {
        &self.message
    }
}

/// A `close` event, the web's `CloseEvent`. It is a socket's last event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloseEvent {
    code: u16,
    reason: String,
    was_clean: bool,
}

impl CloseEvent {
    /// The server's status code. 1005 means that it gave none, and 1006 that
    /// the connection ended without a closing handshake.
    pub fn code(&self) -> u16 {
        self.code
    }

    /// The server's reason, often empty.
    pub fn reason(&self) -> &str {
        &self.reason
    }

    /// Whether the connection ended with the closing handshake (`wasClean`).
    pub fn was_clean(&self) -> bool {
        self.was_clean
    }
}

/// Settings for a [`WebSocket`] beyond its URL, from [`WebSocket::builder`].
#[derive(Debug, Clone)]
#[must_use = "nothing connects before connect()"]
pub struct WebSocketBuilder {
    url: String,
    protocols: Vec<String>,
    headers: Vec<(String, String)>,
    connect_timeout: Duration,
    max_message: usize,
}

impl WebSocketBuilder {
    /// Offer a subprotocol. Call it again to offer several, the favourite
    /// first. The connection fails unless the server chooses one of them;
    /// [`WebSocket::protocol`] says which.
    pub fn protocol(mut self, protocol: impl Into<String>) -> Self {
        self.protocols.push(protocol.into());
        self
    }

    /// Send this header with the opening handshake, for example
    /// `Authorization`. Script cannot do this; a native app often has to.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// The longest that connecting may take, up to the server's answer. 30
    /// seconds by default, as in the HTTP client.
    pub fn connect_timeout(mut self, timeout: Duration) -> Self {
        self.connect_timeout = timeout;
        self
    }

    /// The largest message to receive, in bytes. A larger one fails the
    /// connection, and the server gets the code 1009.
    pub fn max_message(mut self, bytes: usize) -> Self {
        self.max_message = bytes;
        self
    }

    /// Make the socket and start to connect, on the UI thread.
    ///
    /// Fails with [`DomException::SYNTAX`] as [`WebSocket::new`] does, and
    /// for a subprotocol that is given twice or is not an HTTP token. Fails
    /// with [`DomException::TYPE`] for a header that is not valid or that the
    /// handshake sets itself.
    pub fn connect(self) -> Result<WebSocket, DomException> {
        let url = url::Url::parse(&self.url).ok_or(DomException::SYNTAX)?;
        for (index, protocol) in self.protocols.iter().enumerate() {
            if !handshake::is_token(protocol) || self.protocols[..index].contains(protocol) {
                return Err(DomException::SYNTAX);
            }
        }
        if !self.headers.iter().all(|(name, value)| {
            handshake::may_set_header(name) && handshake::is_header_value(value)
        }) {
            return Err(DomException::TYPE);
        }
        let shared = Arc::new(Shared::default());
        let inner = Rc::new(Inner {
            url: url.href(),
            origin: url.origin().into(),
            ready_state: Cell::new(ReadyState::Connecting),
            protocol: RefCell::default(),
            extensions: RefCell::default(),
            buffered: Cell::new(0),
            shared: shared.clone(),
            document: crate::context::current_document_weak(),
            listeners: RefCell::default(),
            next_listener: Cell::new(0),
            live: RefCell::new(Some(Live::new(&crate::task::ui_queue()))),
        });
        let request = connection::Request {
            url,
            protocols: self.protocols,
            headers: self.headers,
            connect_timeout: self.connect_timeout,
            max_message: self.max_message,
        };
        if crate::runtime::current_scope().is_some() {
            // At once: a listener that disposes the scope is the last to run,
            // though more events may wait.
            let socket = Rc::downgrade(&inner);
            crate::on_cleanup(move || {
                if let Some(socket) = socket.upgrade() {
                    socket.abandon();
                }
            });
        }
        crate::task::spawn(connection::run(request, shared)).detach();
        crate::task::spawn_local_listener(deliver_events(EndsWithTask(inner.clone()))).detach();
        Ok(WebSocket { inner })
    }
}

/// A listener of a [`WebSocket`]. Dropping it leaves the listener in place;
/// [`Self::remove`] removes exactly this one.
#[derive(Clone)]
pub struct WebSocketListener {
    socket: Weak<Inner>,
    id: u64,
}

impl WebSocketListener {
    /// Remove this listener. If it is removed while an event is dispatched,
    /// it is not called for that event any more. Removing it again does
    /// nothing.
    pub fn remove(&self) {
        let Some(socket) = self.socket.upgrade() else {
            return;
        };
        let removed = {
            let mut listeners = socket.listeners.borrow_mut();
            listeners
                .iter()
                .position(|listener| listener.id == self.id)
                .map(|index| listeners.remove(index))
        };
        // The callback may own anything, so it is dropped with no borrow.
        crate::runtime::drop_unowned(removed);
    }
}

impl fmt::Debug for WebSocketListener {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("WebSocketListener")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// A connection to a server that carries messages both ways, the web's
/// `WebSocket`. See the [module](self) for an example.
///
/// Clones share one connection. A socket belongs to the UI thread; a
/// background task gives it messages through
/// [`spawn_local`](crate::task::spawn_local), by awaiting them there.
#[derive(Clone)]
pub struct WebSocket {
    inner: Rc<Inner>,
}

enum SocketEvent {
    Open,
    Message(MessageEvent),
    Error(ErrorEvent),
    Close(CloseEvent),
}

struct Listener {
    id: u64,
    callback: Rc<dyn Fn(&SocketEvent)>,
}

struct Inner {
    url: String,
    origin: Rc<str>,
    ready_state: Cell<ReadyState>,
    protocol: RefCell<String>,
    extensions: RefCell<String>,
    buffered: Cell<u64>,
    shared: Arc<Shared>,
    /// The document that was current when the socket was made, for the
    /// listeners.
    document: Option<Weak<DocumentInner>>,
    listeners: RefCell<Vec<Listener>>,
    next_listener: Cell<u64>,
    /// Held while the socket connects or closes, so that a test that waits
    /// for the app to be idle waits for that, and not for an open socket.
    live: RefCell<Option<Live>>,
}

impl WebSocket {
    /// Connect to `url`, as the web's `new WebSocket(url)`.
    ///
    /// Returns at once; [`on_open`](Self::on_open) or
    /// [`on_error`](Self::on_error) tells the outcome. No event comes before
    /// the current code returns to the event loop, so listeners added right
    /// after this miss none.
    ///
    /// The scheme is `ws`, `wss`, `http` or `https`; the last two mean the
    /// first two. Fails with [`DomException::SYNTAX`] for another scheme, a
    /// URL that is not valid or not absolute, and one with a fragment (`#`).
    pub fn new(url: impl Into<String>) -> Result<Self, DomException> {
        Self::builder(url).connect()
    }

    /// Connect and offer subprotocols, as `new WebSocket(url, protocols)`.
    /// See [`WebSocketBuilder::protocol`].
    pub fn with_protocols<P: Into<String>>(
        url: impl Into<String>,
        protocols: impl IntoIterator<Item = P>,
    ) -> Result<Self, DomException> {
        protocols
            .into_iter()
            .fold(Self::builder(url), WebSocketBuilder::protocol)
            .connect()
    }

    /// Start with `url` and add settings before connecting.
    pub fn builder(url: impl Into<String>) -> WebSocketBuilder {
        WebSocketBuilder {
            url: url.into(),
            protocols: Vec::new(),
            headers: Vec::new(),
            connect_timeout: Duration::from_secs(30),
            max_message: DEFAULT_MAX_MESSAGE,
        }
    }

    /// The URL, serialized: `ws://example.com` reads `ws://example.com/`.
    pub fn url(&self) -> &str {
        &self.inner.url
    }

    /// The connection's state (`readyState`). It changes only between
    /// events, never while a listener runs, except by the listener's own
    /// `close`. Reading it does not subscribe an effect: set a signal in the
    /// listeners to show it.
    pub fn ready_state(&self) -> ReadyState {
        self.inner.ready_state.get()
    }

    /// The subprotocol the server chose; empty until the socket opens, and
    /// when none was offered.
    pub fn protocol(&self) -> String {
        self.inner.protocol.borrow().clone()
    }

    /// The extensions the server chose; empty until the socket opens. The one
    /// offered is `permessage-deflate`, which compresses messages.
    pub fn extensions(&self) -> String {
        self.inner.extensions.borrow().clone()
    }

    /// How many bytes given to [`send`](Self::send) are not yet written to
    /// the network (`bufferedAmount`). Framing does not count. After the
    /// connection closed it only grows, as on the web.
    pub fn buffered_amount(&self) -> u64 {
        self.inner.buffered.get()
    }

    /// Send a text (`&str`, `String`) or bytes (`&[u8]`, `Vec<u8>`) as one
    /// message.
    ///
    /// Never blocks: the message waits in memory until the network takes it.
    /// An app that sends a lot watches
    /// [`buffered_amount`](Self::buffered_amount).
    ///
    /// Fails with [`DomException::INVALID_STATE`] while the socket is
    /// connecting. Once it is closing or closed the message is dropped, and
    /// only `buffered_amount` shows it, as on the web.
    pub fn send(&self, data: impl Into<MessageData>) -> Result<(), DomException> {
        let inner = &self.inner;
        if inner.ready_state.get() == ReadyState::Connecting {
            return Err(DomException::INVALID_STATE);
        }
        let data = data.into();
        inner
            .buffered
            .set(inner.buffered.get().saturating_add(data.len() as u64));
        if inner.ready_state.get() == ReadyState::Open {
            inner.shared.send(data);
        }
        Ok(())
    }

    /// Close the connection without a code (`close()`). Messages already
    /// sent go out first. While the socket is still connecting this gives
    /// up, with an `error` and a `close` event. Closing twice does nothing.
    pub fn close(&self) {
        self.inner.end(None, String::new());
    }

    /// Close the connection with a code and a reason for the server
    /// (`close(code, reason)`).
    ///
    /// Fails with [`DomException::INVALID_ACCESS`] unless the code is 1000 or
    /// from 3000 to 4999, and with [`DomException::SYNTAX`] for a reason
    /// longer than 123 bytes of UTF-8.
    pub fn close_with(&self, code: u16, reason: &str) -> Result<(), DomException> {
        if code != 1000 && !(3000..=4999).contains(&code) {
            return Err(DomException::INVALID_ACCESS);
        }
        if reason.len() > MAX_REASON {
            return Err(DomException::SYNTAX);
        }
        self.inner.end(Some(code), reason.to_owned());
        Ok(())
    }

    /// Listen for `open`: the connection is established, and messages can be
    /// sent.
    ///
    /// Each `on_` call adds a listener, as `addEventListener` does. Listeners
    /// run with the document current that was current when the socket was
    /// made, and are dropped after the `close` event.
    pub fn on_open(&self, callback: impl Fn() + 'static) -> WebSocketListener {
        self.listen(move |event| {
            if let SocketEvent::Open = event {
                callback();
            }
        })
    }

    /// Listen for `message`: one call for each message, in order.
    pub fn on_message(&self, callback: impl Fn(&MessageEvent) + 'static) -> WebSocketListener {
        self.listen(move |event| {
            if let SocketEvent::Message(event) = event {
                callback(event);
            }
        })
    }

    /// Listen for `error`: the connection could not be opened or was failed.
    /// `close` follows, and comes without an `error` when the connection was
    /// only lost, so an app that connects again does it in
    /// [`on_close`](Self::on_close).
    pub fn on_error(&self, callback: impl Fn(&ErrorEvent) + 'static) -> WebSocketListener {
        self.listen(move |event| {
            if let SocketEvent::Error(event) = event {
                callback(event);
            }
        })
    }

    /// Listen for `close`: the connection ended, or could not be opened.
    pub fn on_close(&self, callback: impl Fn(&CloseEvent) + 'static) -> WebSocketListener {
        self.listen(move |event| {
            if let SocketEvent::Close(event) = event {
                callback(event);
            }
        })
    }

    fn listen(&self, callback: impl Fn(&SocketEvent) + 'static) -> WebSocketListener {
        let inner = &self.inner;
        let id = inner.next_listener.get();
        inner.next_listener.set(id + 1);
        // After the last event nothing can call it, so it is not kept.
        if inner.ready_state.get() != ReadyState::Closed {
            inner.listeners.borrow_mut().push(Listener {
                id,
                callback: Rc::new(callback),
            });
        }
        WebSocketListener {
            socket: Rc::downgrade(inner),
            id,
        }
    }
}

/// The same connection: clones of one socket.
impl PartialEq for WebSocket {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }
}

impl Eq for WebSocket {}

impl fmt::Debug for WebSocket {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("WebSocket")
            .field("origin", &self.inner.origin)
            .field("ready_state", &self.ready_state())
            .finish_non_exhaustive()
    }
}

impl Inner {
    /// `close()`, after its arguments were checked.
    fn end(&self, code: Option<u16>, reason: String) {
        let ending = match self.ready_state.get() {
            ReadyState::Connecting => Ending::Fail,
            ReadyState::Open => Ending::Handshake { code, reason },
            ReadyState::Closing | ReadyState::Closed => return,
        };
        self.start_closing();
        self.shared.end(ending);
    }

    /// Nobody listens any more: the socket's scope was disposed, or its last
    /// event was delivered.
    fn abandon(&self) {
        let ending = match self.ready_state.replace(ReadyState::Closed) {
            ReadyState::Connecting => Some(Ending::Fail),
            // The WebSockets Standard closes the sockets of a document that
            // goes away with this code.
            ReadyState::Open => Some(Ending::Handshake {
                code: Some(1001),
                reason: String::new(),
            }),
            ReadyState::Closing | ReadyState::Closed => None,
        };
        self.shared.abandon(ending);
        self.live.replace(None);
        // A listener often owns a clone of the socket. Dropping it here ends
        // that cycle.
        let listeners = std::mem::take(&mut *self.listeners.borrow_mut());
        crate::runtime::drop_unowned(listeners);
    }

    fn start_closing(&self) {
        self.ready_state.set(ReadyState::Closing);
        let live = Live::new(&crate::task::ui_queue());
        self.live.replace(Some(live));
    }

    /// Update the state for `event` and call the listeners. Returns whether
    /// it was the last one.
    fn deliver(&self, event: Event) -> bool {
        match event {
            // `close` was called before this arrived: the connection fails.
            Event::Open { .. } if self.ready_state.get() != ReadyState::Connecting => {}
            Event::Open {
                protocol,
                extensions,
            } => {
                self.ready_state.set(ReadyState::Open);
                self.protocol.replace(protocol);
                self.extensions.replace(extensions);
                self.live.replace(None);
                self.dispatch(&SocketEvent::Open);
            }
            // A message that arrives after `close` is dropped.
            Event::Message(data) => {
                if self.ready_state.get() == ReadyState::Open {
                    self.dispatch(&SocketEvent::Message(MessageEvent {
                        data,
                        origin: self.origin.clone(),
                    }));
                }
            }
            Event::Closing => {
                if self.ready_state.get() == ReadyState::Open {
                    self.start_closing();
                }
            }
            Event::Closed(closed) => {
                self.ready_state.set(ReadyState::Closed);
                if let Some(message) = closed.error {
                    self.dispatch(&SocketEvent::Error(ErrorEvent { message }));
                }
                self.dispatch(&SocketEvent::Close(CloseEvent {
                    code: closed.code,
                    reason: closed.reason,
                    was_clean: closed.was_clean,
                }));
                return true;
            }
        }
        false
    }

    /// Call the listeners there are now, in order, except those that an
    /// earlier one removes.
    fn dispatch(&self, event: &SocketEvent) {
        let listeners: Vec<_> = self
            .listeners
            .borrow()
            .iter()
            .map(|listener| (listener.id, listener.callback.clone()))
            .collect();
        for (id, callback) in listeners {
            let registered = self
                .listeners
                .borrow()
                .iter()
                .any(|listener| listener.id == id);
            if !registered {
                continue;
            }
            match self.document.as_ref().and_then(Weak::upgrade) {
                Some(inner) => {
                    // A panic is reported, and the other listeners run.
                    crate::context::run_callback(
                        &Document { inner },
                        || "a WebSocket listener".into(),
                        || callback(event),
                    );
                }
                None => crate::runtime::unowned(|| callback(event)),
            }
        }
    }
}

/// Ends the socket with the task that delivers its events: after the last
/// event, or when the task is dropped.
struct EndsWithTask(Rc<Inner>);

impl Drop for EndsWithTask {
    fn drop(&mut self) {
        self.0.abandon();
    }
}

/// The UI task of a socket: wait for the connection's events and call the
/// listeners.
async fn deliver_events(socket: EndsWithTask) {
    let inner = &socket.0;
    loop {
        let (events, written) = inner.shared.next().await;
        inner
            .buffered
            .set(inner.buffered.get().saturating_sub(written));
        let mut started = Instant::now();
        for event in events {
            if inner.deliver(event) {
                return;
            }
            if started.elapsed() >= TURN {
                futures_lite::future::yield_now().await;
                started = Instant::now();
            }
        }
    }
}
