//! One private connection per focused editor. A worker owns all I/O,
//! including authentication, cursor movement and closing the connection.
use super::super::ibus_address;
use super::{Batch, CONTEXT};
use async_channel::{Receiver, Sender};
use futures_lite::{future, StreamExt};
use std::sync::{mpsc, Weak};
use std::time::{Duration, Instant};
use winit::window::Window;
use zbus::zvariant::OwnedObjectPath;
use zbus::{connection::Builder, Connection, Message, MessageStream};

type Spot = (i32, i32, i32, i32);
type Key = (u32, u32, u32);
const OPEN: Duration = Duration::from_secs(5);
// An old address can still accept the socket but stall on authentication.
// Reserve time for D-Bus activation even if both direct routes are stale.
const DIRECT: Duration = Duration::from_secs(2);
const SERVICE: &str = "org.freedesktop.IBus";
const PORTAL: &str = "org.freedesktop.portal.IBus";
const ROOT: &str = "/org/freedesktop/IBus";

enum Request {
    Focus,
    Locate(Spot),
    Key(Key),
}

pub(super) enum Update {
    Ready(&'static str),
    Edit(Batch),
    Answer(Batch, bool),
}

pub(super) struct Client {
    requests: Sender<Request>,
    updates: mpsc::Receiver<Update>,
    // Dropping the last sender interrupts even a stuck handshake. No
    // connection, window or event receiver is shared with the next field.
    _stop: Sender<()>,
    spot: Option<Spot>,
}

impl Client {
    pub fn start(window: Weak<Window>) -> Option<Self> {
        Self::spawn(window, open())
    }

    fn spawn(
        window: Weak<Window>,
        connect: impl std::future::Future<Output = Option<Bus>> + Send + 'static,
    ) -> Option<Self> {
        let (requests, rx) = async_channel::unbounded();
        let (tx, updates) = mpsc::channel();
        let (stop, cancel) = async_channel::bounded(1);
        std::thread::Builder::new()
            .name("Div input context".into())
            .spawn(move || {
                let work = async {
                    if let Some(mut bus) = limited(OPEN + DIRECT * 2, connect).await {
                        bus.run(rx, &tx, &window).await;
                    }
                };
                async_io::block_on(future::or(
                    async {
                        let _ = cancel.recv().await;
                    },
                    work,
                ));
                drop(tx);
                wake(&window);
            })
            .ok()?;
        Some(Self {
            requests,
            updates,
            _stop: stop,
            spot: None,
        })
    }

    pub fn poll(&self) -> Result<Option<Update>, ()> {
        match self.updates.try_recv() {
            Ok(update) => Ok(Some(update)),
            Err(mpsc::TryRecvError::Empty) => Ok(None),
            Err(mpsc::TryRecvError::Disconnected) => Err(()),
        }
    }

    pub fn focus(&self) -> Result<(), ()> {
        self.requests.try_send(Request::Focus).map_err(|_| ())
    }

    pub fn locate(&mut self, spot: Spot) -> Result<(), ()> {
        if self.spot != Some(spot) {
            self.requests
                .try_send(Request::Locate(spot))
                .map_err(|_| ())?;
            self.spot = Some(spot);
        }
        Ok(())
    }

    // A single deadline includes waiting for the worker, the call, and all
    // preceding signals. Only a complete answer restores the context.
    pub fn key(client: &mut Option<Self>, key: Key, limit: Duration) -> Option<(Batch, bool)> {
        let current = client.take()?;
        let answer = current.wait_for_key(key, limit)?;
        *client = Some(current);
        Some(answer)
    }

    fn wait_for_key(&self, key: Key, limit: Duration) -> Option<(Batch, bool)> {
        let deadline = Instant::now() + limit;
        self.requests.try_send(Request::Key(key)).ok()?;
        let mut batch = Batch::default();
        loop {
            let remaining = deadline.checked_duration_since(Instant::now())?;
            match self.updates.recv_timeout(remaining).ok()? {
                Update::Ready(_) => return None,
                Update::Edit(edit) => batch.append(edit),
                Update::Answer(edit, consumed) => {
                    batch.append(edit);
                    return Some((batch, consumed));
                }
            }
        }
    }
}

fn wake(window: &Weak<Window>) {
    if let Some(window) = window.upgrade() {
        window.request_redraw();
    }
}

async fn limited<T>(
    limit: Duration,
    work: impl std::future::Future<Output = Option<T>>,
) -> Option<T> {
    future::or(work, async {
        async_io::Timer::after(limit).await;
        None
    })
    .await
}

struct Bus {
    connection: Connection,
    stream: MessageStream,
    path: OwnedObjectPath,
    sender: String,
    destination: &'static str,
    route: &'static str,
}

async fn direct(address: &str, route: &'static str) -> Option<Bus> {
    limited(DIRECT, async {
        let connection = Builder::address(address).ok()?.build().await.ok()?;
        Bus::create(connection, SERVICE, SERVICE, route).await
    })
    .await
}

async fn open() -> Option<Bus> {
    if let Ok(address) = std::env::var("IBUS_ADDRESS") {
        if !address.is_empty() {
            if let Some(bus) = direct(&address, "environment").await {
                return Some(bus);
            }
        }
    }
    let session = Connection::session().await.ok()?;
    let machine = session
        .call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus.Peer"),
            "GetMachineId",
            &(),
        )
        .await
        .ok()
        .and_then(|reply| reply.body().deserialize::<String>().ok());
    if let Some(address) = machine.as_deref().and_then(ibus_address::desktop) {
        if let Some(bus) = direct(&address, "display-file").await {
            return Some(bus);
        }
    }
    limited(
        OPEN,
        Bus::create(session, PORTAL, "org.freedesktop.IBus.Portal", "portal"),
    )
    .await
}

impl Bus {
    async fn create(
        connection: Connection,
        destination: &'static str,
        interface: &str,
        route: &'static str,
    ) -> Option<Self> {
        let reply = connection
            .call_method(
                Some(destination),
                ROOT,
                Some(interface),
                "CreateInputContext",
                &("Div",),
            )
            .await
            .ok()?;
        let path: OwnedObjectPath = reply.body().deserialize().ok()?;
        let sender = reply.header().sender()?.as_str().to_owned();
        let stream = MessageStream::from(&connection);
        let mut bus = Self {
            connection,
            stream,
            path,
            sender,
            destination,
            route,
        };
        // PREEDIT_TEXT | FOCUS. The engine draws its own candidate list.
        let call = bus.call("SetCapabilities")?.build(&(9u32,)).ok()?;
        bus.exchange(call).await?;
        Some(bus)
    }

    fn call<'a>(&'a self, name: &'static str) -> Option<zbus::message::Builder<'a>> {
        let call = Message::method_call(self.path.as_str(), name)
            .ok()?
            .interface(CONTEXT)
            .ok()?
            .destination(self.destination)
            .ok()?;
        match self.connection.unique_name() {
            Some(sender) => call.sender(sender.as_str()).ok(),
            None => Some(call),
        }
    }

    fn signal(&self, msg: &Message, batch: &mut Batch) {
        let header = msg.header();
        if msg.message_type() == zbus::message::Type::Signal
            && header.sender().map(|s| s.as_str()) == Some(self.sender.as_str())
            && header.path().map(|s| s.as_str()) == Some(self.path.as_str())
            && header.interface().map(|s| s.as_str()) == Some(CONTEXT)
        {
            batch.read(msg);
        }
    }

    // Read the reply on the same stream as the context's unicast signals.
    // No edit caused by a key is published before its matching reply.
    async fn exchange(&mut self, call: Message) -> Option<(Batch, Message)> {
        let serial = call.primary_header().serial_num();
        self.connection.send(&call).await.ok()?;
        let mut batch = Batch::default();
        loop {
            let msg = self.stream.next().await?.ok()?;
            if msg.header().reply_serial() == Some(serial) {
                return (msg.message_type() == zbus::message::Type::MethodReturn)
                    .then_some((batch, msg));
            }
            self.signal(&msg, &mut batch);
        }
    }

    async fn run(
        &mut self,
        rx: Receiver<Request>,
        tx: &mpsc::Sender<Update>,
        window: &Weak<Window>,
    ) -> Option<()> {
        tx.send(Update::Ready(self.route)).ok()?;
        wake(window);
        enum Next {
            Request(Request),
            Signal(Message),
        }
        loop {
            let next = future::or(async { rx.recv().await.ok().map(Next::Request) }, async {
                self.stream.next().await?.ok().map(Next::Signal)
            })
            .await?;
            let batch = match next {
                Next::Signal(msg) => {
                    let mut batch = Batch::default();
                    self.signal(&msg, &mut batch);
                    batch
                }
                Next::Request(request) => {
                    let call = match request {
                        Request::Focus => self.call("FocusIn")?.build(&()),
                        Request::Locate(spot) => self.call("SetCursorLocation")?.build(&spot),
                        Request::Key(key) => self.call("ProcessKeyEvent")?.build(&key),
                    }
                    .ok()?;
                    let (batch, reply) = limited(OPEN, self.exchange(call)).await?;
                    if matches!(request, Request::Key(_)) {
                        let consumed = reply.body().deserialize::<bool>().ok()? && !batch.forwarded;
                        tx.send(Update::Answer(batch, consumed)).ok()?;
                        continue;
                    }
                    batch
                }
            };
            if batch.hidden || !batch.events.is_empty() {
                tx.send(Update::Edit(batch)).ok()?;
                wake(window);
            }
        }
    }
}

#[cfg(test)]
#[path = "ibus_peer.rs"]
mod tests;
