//! Owning the X11 clipboard with several formats at once (ICCCM, section 2).
//!
//! A thread of its own answers the requests of other programs, on its own
//! connection: the owner of a selection has to answer for as long as it owns
//! it, also while the app is busy.

use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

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

struct Atoms {
    clipboard: Atom,
    targets: Atom,
    timestamp: Atom,
    multiple: Atom,
    atom_pair: Atom,
    incr: Atom,
    stop: Atom,
}

/// The clipboard's content while this program owns it.
pub(crate) struct SelectionOwner {
    connection: Arc<RustConnection>,
    window: Window,
    stop: Atom,
    clipboard: Atom,
    content: Arc<Mutex<Option<ClipboardContent>>>,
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
            Ok(connection.intern_atom(false, name.as_bytes())?.reply()?.atom)
        };
        let atoms = Atoms {
            clipboard: atom("CLIPBOARD")?,
            targets: atom("TARGETS")?,
            timestamp: atom("TIMESTAMP")?,
            multiple: atom("MULTIPLE")?,
            atom_pair: atom("ATOM_PAIR")?,
            incr: atom("INCR")?,
            stop: atom("DIV_CLIPBOARD_STOP")?,
        };
        connection.flush()?;
        let (stop, clipboard) = (atoms.stop, atoms.clipboard);
        let connection = Arc::new(connection);
        let content = Arc::new(Mutex::new(None));
        let mut server = Server {
            connection: connection.clone(),
            window,
            atoms,
            content: content.clone(),
            owned_since: CURRENT_TIME,
            sending: Vec::new(),
        };
        let thread = std::thread::Builder::new()
            .name("div-clipboard".into())
            .spawn(move || server.run())?;
        Ok(Self {
            connection,
            window,
            stop,
            clipboard,
            content,
            thread: Some(thread),
        })
    }

    /// Take the clipboard over with `content`.
    pub(crate) fn store(&self, content: ClipboardContent) -> Result<(), Failure> {
        *lock(&self.content) = Some(content);
        self.connection
            .set_selection_owner(self.window, self.clipboard, CURRENT_TIME)?
            .check()?;
        Ok(())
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

/// A poisoned lock still holds whole content: it is only replaced whole.
fn lock(
    content: &Mutex<Option<ClipboardContent>>,
) -> std::sync::MutexGuard<'_, Option<ClipboardContent>> {
    content
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// An answer that goes in parts (ICCCM, section 2.7.2).
struct Sending {
    requestor: Window,
    property: Atom,
    target: Atom,
    data: Vec<u8>,
    sent: usize,
}

struct Server {
    connection: Arc<RustConnection>,
    window: Window,
    atoms: Atoms,
    content: Arc<Mutex<Option<ClipboardContent>>>,
    owned_since: u32,
    sending: Vec<Sending>,
}

impl Server {
    fn run(&mut self) {
        while let Ok(event) = self.connection.wait_for_event() {
            let answered = match event {
                Event::SelectionRequest(request) => self.answer(&request),
                Event::SelectionClear(clear) if clear.selection == self.atoms.clipboard => {
                    self.owned_since = CURRENT_TIME;
                    // Another program owns the clipboard now, unless this
                    // one took it again since.
                    let owner = self
                        .connection
                        .get_selection_owner(self.atoms.clipboard)
                        .ok()
                        .and_then(|cookie| cookie.reply().ok());
                    if owner.is_some_and(|reply| reply.owner != self.window) {
                        *lock(&self.content) = None;
                    }
                    Ok(())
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
        let Some(content) = lock(&self.content).clone() else {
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
        if data.len() <= PART.min(self.connection.maximum_request_bytes() - 64) {
            self.connection
                .change_property8(PropMode::REPLACE, requestor, property, target, &data)?;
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
            target,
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
            sending.target,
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
