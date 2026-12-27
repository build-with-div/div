//! Owning the X11 clipboard with several formats at once (ICCCM, section 2).
//!
//! A thread of its own answers the requests of other programs, on its own
//! connection: the owner of a selection has to answer for as long as it owns
//! it, also while the app is busy.

use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ChangeWindowAttributesAux, ClientMessageEvent, ConnectionExt, CreateWindowAux,
    EventMask, PropMode, Property, PropertyNotifyEvent, SelectionNotifyEvent,
    SelectionRequestEvent, Window, WindowClass, SELECTION_NOTIFY_EVENT,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, CURRENT_TIME, NONE};

use crate::clipboard_formats::{encode_linux_target, linux_targets, ClipboardContent};

type Failure = Box<dyn std::error::Error + Send + Sync>;

/// The most bytes that go in one property; more goes in parts. Every server
/// takes requests of 256 KiB at least, and this leaves room for the header.
const PART: usize = 200 * 1024;

/// How long a copy waits for the server to say that the clipboard is taken.
const TAKE_LIMIT: Duration = Duration::from_secs(1);

/// Content that waits for the thread, and who wants to know whether the
/// clipboard was taken with it.
type Waiting = Arc<Mutex<Option<(ClipboardContent, mpsc::Sender<bool>)>>>;

struct Atoms {
    clipboard: Atom,
    targets: Atom,
    timestamp: Atom,
    multiple: Atom,
    atom_pair: Atom,
    incr: Atom,
    take: Atom,
    stop: Atom,
}

/// The clipboard's content while this program owns it.
pub(crate) struct SelectionOwner {
    connection: Arc<RustConnection>,
    window: Window,
    take: Atom,
    stop: Atom,
    waiting: Waiting,
    /// The targets of the last content stored.
    targets: Mutex<Vec<&'static str>>,
    thread: Option<JoinHandle<()>>,
}

impl SelectionOwner {
    pub(crate) fn new() -> Result<Self, Failure> {
        let (connection, screen) = x11rb::connect(None)?;
        let window = connection.generate_id()?;
        let root = connection.setup().roots[screen].root;
        connection.create_window(
            COPY_DEPTH_FROM_PARENT,
            window,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
        )?;
        let atom = |name: &str| -> Result<Atom, Failure> {
            Ok(connection
                .intern_atom(false, name.as_bytes())?
                .reply()?
                .atom)
        };
        let atoms = Atoms {
            clipboard: atom("CLIPBOARD")?,
            targets: atom("TARGETS")?,
            timestamp: atom("TIMESTAMP")?,
            multiple: atom("MULTIPLE")?,
            atom_pair: atom("ATOM_PAIR")?,
            incr: atom("INCR")?,
            take: atom("DIV_CLIPBOARD_TAKE")?,
            stop: atom("DIV_CLIPBOARD_STOP")?,
        };
        connection.flush()?;
        let (take, stop) = (atoms.take, atoms.stop);
        let connection = Arc::new(connection);
        let waiting = Waiting::default();
        let mut server = Server {
            connection: connection.clone(),
            window,
            atoms,
            waiting: waiting.clone(),
            content: None,
            owned_since: CURRENT_TIME,
            sending: Vec::new(),
        };
        let thread = std::thread::Builder::new()
            .name("div-clipboard".into())
            .spawn(move || server.run())?;
        Ok(Self {
            connection,
            window,
            take,
            stop,
            waiting,
            targets: Mutex::default(),
            thread: Some(thread),
        })
    }

    /// Take the clipboard over with `content`.
    pub(crate) fn store(&self, content: ClipboardContent) -> Result<(), Failure> {
        *lock(&self.targets) = linux_targets(&content);
        let (done, taken) = mpsc::channel();
        *lock(&self.waiting) = Some((content, done));
        // ICCCM, section 2.1: a client gets the time to take a selection at
        // by adding nothing to a property, whose event has the time.
        self.connection.change_property8(
            PropMode::APPEND,
            self.window,
            self.take,
            AtomEnum::STRING,
            &[],
        )?;
        self.connection.flush()?;
        match taken.recv_timeout(TAKE_LIMIT) {
            Ok(true) => Ok(()),
            Ok(false) => Err("another program took the clipboard".into()),
            Err(_) => Err("the X server did not answer".into()),
        }
    }

    /// The window that owns the clipboard while this program does.
    pub(crate) fn window(&self) -> Window {
        self.window
    }

    /// The names of the targets this program offers.
    pub(crate) fn targets(&self) -> Vec<&'static str> {
        lock(&self.targets).clone()
    }
}

impl Drop for SelectionOwner {
    fn drop(&mut self) {
        let message = ClientMessageEvent::new(32, self.window, self.stop, [0; 5]);
        let sent = self
            .connection
            .send_event(false, self.window, EventMask::NO_EVENT, message)
            .is_ok()
            && self.connection.flush().is_ok();
        if let Some(thread) = self.thread.take().filter(|_| sent) {
            // The thread ends at the message; it holds nothing to save.
            let _ = thread.join();
        }
    }
}

/// A poisoned lock still holds a whole value: it is only replaced whole.
fn lock<T>(value: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    value
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// An answer that goes in parts (ICCCM, section 2.7.2).
struct Sending {
    requestor: Window,
    property: Atom,
    /// The type of the data.
    kind: Atom,
    data: Vec<u8>,
    sent: usize,
}

struct Server {
    connection: Arc<RustConnection>,
    window: Window,
    atoms: Atoms,
    waiting: Waiting,
    /// What the clipboard holds, while this program owns it.
    content: Option<ClipboardContent>,
    owned_since: u32,
    sending: Vec<Sending>,
}

impl Server {
    fn run(&mut self) {
        while let Ok(event) = self.connection.wait_for_event() {
            let answered = match event {
                Event::SelectionRequest(request) => self.answer(&request),
                Event::SelectionClear(clear) if clear.selection == self.atoms.clipboard => {
                    // Another program owns the clipboard now, unless this
                    // one took it again since.
                    if self.owner().is_some_and(|owner| owner != self.window) {
                        self.owned_since = CURRENT_TIME;
                        self.content = None;
                    }
                    Ok(())
                }
                Event::PropertyNotify(event)
                    if event.window == self.window && event.atom == self.atoms.take =>
                {
                    self.take(event.time)
                }
                Event::PropertyNotify(event) if event.state == Property::DELETE => {
                    self.send_part(&event)
                }
                Event::DestroyNotify(event) => {
                    self.sending
                        .retain(|sending| sending.requestor != event.window);
                    Ok(())
                }
                Event::ClientMessage(message) if message.type_ == self.atoms.stop => break,
                _ => Ok(()),
            };
            // A requestor can go away at any time; the others still count.
            let _ = answered;
        }
    }

    fn owner(&self) -> Option<Window> {
        let cookie = self
            .connection
            .get_selection_owner(self.atoms.clipboard)
            .ok()?;
        Some(cookie.reply().ok()?.owner)
    }

    /// Own the clipboard from `time` on with the content that waits.
    fn take(&mut self, time: u32) -> Result<(), Failure> {
        let Some((content, done)) = lock(&self.waiting).take() else {
            return Ok(());
        };
        self.connection
            .set_selection_owner(self.window, self.atoms.clipboard, time)?;
        let taken = self.owner() == Some(self.window);
        if taken {
            self.owned_since = time;
            self.content = Some(content);
        }
        // Whoever stored it may have stopped waiting.
        let _ = done.send(taken);
        Ok(())
    }

    fn answer(&mut self, request: &SelectionRequestEvent) -> Result<(), Failure> {
        // An old client may give no property; the target stands in for it.
        let property = if request.property == NONE {
            request.target
        } else {
            request.property
        };
        let done = self
            .convert(request.requestor, request.target, property)
            .unwrap_or(false);
        let notify = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: request.time,
            requestor: request.requestor,
            selection: request.selection,
            target: request.target,
            property: if done { property } else { NONE },
        };
        self.connection
            .send_event(false, request.requestor, EventMask::NO_EVENT, notify)?;
        self.connection.flush()?;
        Ok(())
    }

    /// Put the data for `target` in the requestor's property. Whether there
    /// is any.
    fn convert(
        &mut self,
        requestor: Window,
        target: Atom,
        property: Atom,
    ) -> Result<bool, Failure> {
        if target == self.atoms.multiple {
            return self.convert_several(requestor, property);
        }
        if target == self.atoms.timestamp {
            self.connection.change_property32(
                PropMode::REPLACE,
                requestor,
                property,
                AtomEnum::INTEGER,
                &[self.owned_since],
            )?;
            return Ok(true);
        }
        let Some(content) = self.content.clone() else {
            return Ok(false);
        };
        if target == self.atoms.targets {
            let mut offered = vec![
                self.atoms.targets,
                self.atoms.timestamp,
                self.atoms.multiple,
            ];
            for name in linux_targets(&content) {
                offered.push(self.atom(name)?);
            }
            self.connection.change_property32(
                PropMode::REPLACE,
                requestor,
                property,
                AtomEnum::ATOM,
                &offered,
            )?;
            return Ok(true);
        }
        let name = self.connection.get_atom_name(target)?.reply()?.name;
        let name = String::from_utf8_lossy(&name).into_owned();
        let Some(data) = encode_linux_target(&content, &name) else {
            return Ok(false);
        };
        // An answer to `TEXT` has the type of its encoding (ICCCM, 2.6.2).
        let kind = if name == "TEXT" {
            self.atom("UTF8_STRING")?
        } else {
            target
        };
        if data.len() <= PART.min(self.connection.maximum_request_bytes() - 64) {
            self.connection.change_property8(
                PropMode::REPLACE,
                requestor,
                property,
                kind,
                &data,
            )?;
            return Ok(true);
        }
        // The requestor deletes the property to ask for each part.
        self.connection.change_window_attributes(
            requestor,
            &ChangeWindowAttributesAux::new()
                .event_mask(EventMask::PROPERTY_CHANGE | EventMask::STRUCTURE_NOTIFY),
        )?;
        self.connection.change_property32(
            PropMode::REPLACE,
            requestor,
            property,
            self.atoms.incr,
            &[u32::try_from(data.len()).unwrap_or(u32::MAX)],
        )?;
        self.sending
            .retain(|sending| (sending.requestor, sending.property) != (requestor, property));
        self.sending.push(Sending {
            requestor,
            property,
            kind,
            data,
            sent: 0,
        });
        Ok(true)
    }

    /// `MULTIPLE`: the property lists pairs of a target and a property.
    fn convert_several(&mut self, requestor: Window, property: Atom) -> Result<bool, Failure> {
        let reply = self
            .connection
            .get_property(false, requestor, property, AtomEnum::ANY, 0, 1024)?
            .reply()?;
        let Some(pairs) = reply.value32() else {
            return Ok(false);
        };
        let mut pairs: Vec<u32> = pairs.collect();
        for pair in pairs.chunks_exact_mut(2) {
            // One inside another is nothing the protocol knows.
            let done = pair[0] != self.atoms.multiple
                && self.convert(requestor, pair[0], pair[1]).unwrap_or(false);
            if !done {
                pair[1] = NONE;
            }
        }
        self.connection.change_property32(
            PropMode::REPLACE,
            requestor,
            property,
            self.atoms.atom_pair,
            &pairs,
        )?;
        Ok(true)
    }

    fn send_part(&mut self, event: &PropertyNotifyEvent) -> Result<(), Failure> {
        let Some(index) = self.sending.iter().position(|sending| {
            (sending.requestor, sending.property) == (event.window, event.atom)
        }) else {
            return Ok(());
        };
        let sending = &mut self.sending[index];
        let end = sending.data.len().min(sending.sent + PART);
        // The last part is empty: it says that the data ended.
        let last = sending.sent == end;
        self.connection.change_property8(
            PropMode::REPLACE,
            sending.requestor,
            sending.property,
            sending.kind,
            &sending.data[sending.sent..end],
        )?;
        sending.sent = end;
        if last {
            self.sending.remove(index);
        }
        self.connection.flush()?;
        Ok(())
    }

    fn atom(&self, name: &str) -> Result<Atom, Failure> {
        Ok(self
            .connection
            .intern_atom(false, name.as_bytes())?
            .reply()?
            .atom)
    }
}
