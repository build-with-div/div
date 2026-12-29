//! X11 IBus clients. XIM can lose the end of a cancelled preview and
//! deliver further conversions as plain text. Keep the context's own
//! preedit and commit signals when its D-Bus service is available.
use super::{ibus_events, window_recovery, Ime, WindowState};
use crate::TextInputArea;
use std::sync::{mpsc, Arc};
use std::time::Duration;
use winit::event::{ElementState, KeyEvent};
use winit::platform::scancode::PhysicalKeyExtScancode;
use winit::window::Window;
use zbus::blocking::{connection::Builder, Connection, MessageIterator};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::Message;

const CONTEXT: &str = "org.freedesktop.IBus.InputContext";
const LIMIT: Duration = Duration::from_millis(500);

#[derive(Default)]
pub(super) enum Input {
    #[default]
    Untried,
    Xim,
    Bus(Client),
}

pub(super) struct Client {
    connection: Connection,
    destination: &'static str,
    path: OwnedObjectPath,
    messages: mpsc::Receiver<Message>,
    focused: bool,
    spot: Option<(i32, i32, i32, i32)>,
}

impl Input {
    pub(super) fn active(&self) -> bool {
        matches!(self, Self::Bus(_))
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // A private connection owns one context. Closing it releases the
        // server's context and stops the listener even on a lost display.
        let _ = self.connection.clone().close();
    }
}

impl Client {
    fn open(window: &Arc<Window>) -> Option<Self> {
        if std::env::var("XMODIFIERS").as_deref() != Ok("@im=ibus") {
            return None;
        }
        let (builder, destination, interface) = match std::env::var("IBUS_ADDRESS") {
            Ok(address) if !address.is_empty() => (
                Builder::address(address.as_str()).ok()?,
                "org.freedesktop.IBus",
                "org.freedesktop.IBus",
            ),
            _ => (
                Builder::session().ok()?,
                "org.freedesktop.portal.IBus",
                "org.freedesktop.IBus.Portal",
            ),
        };
        let connection = builder.method_timeout(LIMIT).build().ok()?;
        let created = connection
            .call_method(
                Some(destination),
                "/org/freedesktop/IBus",
                Some(interface),
                "CreateInputContext",
                &("Div",),
            )
            .ok()?;
        let path: OwnedObjectPath = created.body().deserialize().ok()?;
        let sender = created.header().sender()?.as_str().to_string();
        let target = path.clone();
        let weak = Arc::downgrade(window);
        // Context signals are unicast. Observe replies on the same stream
        // so a key that ends conversion can't overtake its CommitText.
        let stream = MessageIterator::from(&connection);
        let (tx, messages) = mpsc::channel();
        std::thread::Builder::new()
            .name("Div input context".into())
            .spawn(move || {
                for message in stream {
                    let Ok(message) = message else { break };
                    let header = message.header();
                    let signal = message.message_type() == zbus::message::Type::Signal;
                    if signal
                        && (header.sender().map(|s| s.as_str()) != Some(sender.as_str())
                            || header.path().map(|p| p.as_str()) != Some(target.as_str())
                            || header.interface().map(|i| i.as_str()) != Some(CONTEXT))
                    {
                        continue;
                    }
                    if tx.send(message).is_err() {
                        break;
                    }
                    if signal {
                        let Some(window) = weak.upgrade() else { break };
                        window.request_redraw();
                    }
                }
            })
            .ok()?;
        let client = Self {
            connection,
            destination,
            path,
            messages,
            focused: false,
            spot: None,
        };
        // PREEDIT_TEXT | FOCUS. IBus draws its own candidate list.
        client
            .connection
            .call_method(
                Some(destination),
                client.path.as_str(),
                Some(CONTEXT),
                "SetCapabilities",
                &(9u32,),
            )
            .ok()?;
        Some(client)
    }

    fn focus(&mut self, focused: bool) -> zbus::Result<()> {
        if self.focused != focused {
            self.connection.call_method(
                Some(self.destination),
                self.path.as_str(),
                Some(CONTEXT),
                if focused { "FocusIn" } else { "FocusOut" },
                &(),
            )?;
            self.focused = focused;
            self.spot = None;
        }
        Ok(())
    }

    fn locate(&mut self, window: &Window, area: TextInputArea) -> zbus::Result<()> {
        let Ok(origin) = window.inner_position() else {
            return Ok(());
        };
        let pixels = |n: f32| (f64::from(n) * window.scale_factor()).round() as i32;
        let spot = (
            origin.x + pixels(area.x),
            origin.y + pixels(area.y),
            pixels(area.width).max(1),
            pixels(area.height).max(1),
        );
        if self.spot != Some(spot) {
            self.connection.call_method(
                Some(self.destination),
                self.path.as_str(),
                Some(CONTEXT),
                "SetCursorLocation",
                &spot,
            )?;
            self.spot = Some(spot);
        }
        Ok(())
    }
}

// IBusText serializes as a tagged structure, with character offsets.
fn text(value: &OwnedValue) -> Option<String> {
    let Value::Structure(s) = &**value else {
        return None;
    };
    match s.fields() {
        [Value::Str(tag), _, Value::Str(s), ..] if tag.as_str() == "IBusText" => {
            Some(s.to_string())
        }
        _ => None,
    }
}

#[derive(Default)]
struct Batch {
    events: Vec<Ime>,
    hidden: bool,
    forwarded: bool,
}

impl Batch {
    fn read(&mut self, message: &Message) {
        let body = message.body();
        match message.header().member().map(|m| m.as_str()) {
            Some("CommitText") => {
                if let Ok(value) = body.deserialize::<OwnedValue>() {
                    if let Some(s) = text(&value) {
                        self.events.push(Ime::Commit(s));
                        self.hidden = false;
                    }
                }
            }
            Some("UpdatePreeditText") => {
                if let Ok((value, cursor, visible)) = body.deserialize::<(OwnedValue, u32, bool)>()
                {
                    if let Some(s) = text(&value) {
                        self.hidden = !visible || s.is_empty();
                        if !self.hidden {
                            self.events.push(ibus_events::preview(s, cursor));
                        }
                    }
                }
            }
            Some("HidePreeditText") => self.hidden = true,
            Some("ForwardKeyEvent") => self.forwarded = true,
            _ => {}
        }
    }
}

impl WindowState {
    fn fallback(&mut self) {
        if std::env::var_os("DIV_TRACE_IME").is_some() {
            eprintln!("Div input context: IBus disconnected, returning to winit");
        }
        self.ibus = Input::Xim;
        self.ime.deliver(Ime::Disabled, self.application.as_mut());
        self.window
            .set_ime_allowed(self.text_input.is_some_and(|a| !a.password));
    }

    pub(super) fn update_ibus(&mut self, area: Option<TextInputArea>) -> bool {
        let field = area.filter(|a| !a.password);
        if field.is_some() && matches!(self.ibus, Input::Untried) {
            self.ibus = Client::open(&self.window).map_or(Input::Xim, Input::Bus);
            if std::env::var_os("DIV_TRACE_IME").is_some() {
                eprintln!(
                    "Div input context: {}",
                    if self.ibus.active() { "IBus" } else { "winit" }
                );
            }
        }
        let Input::Bus(client) = &mut self.ibus else {
            return false;
        };
        let focus = self.ime.focused && field.is_some();
        if client.focus(focus).is_err() {
            self.fallback();
            return false;
        }
        if let Some(area) = field.filter(|_| focus) {
            if client.locate(&self.window, area).is_err() {
                self.fallback();
                return false;
            }
        }
        self.ime.enabled = focus;
        if !focus {
            self.ime.composing = false;
        }
        true
    }

    fn apply_input(&mut self, batch: Batch) {
        for event in batch.events {
            if self.ime.deliver(event, self.application.as_mut()) {
                self.request_redraw();
            }
        }
        if batch.hidden && self.ime.composing {
            self.ime
                .deliver(Ime::Commit(String::new()), self.application.as_mut());
            self.request_redraw();
        }
    }

    pub(super) fn ibus_pending(&mut self) {
        let Input::Bus(client) = &self.ibus else {
            return;
        };
        let mut batch = Batch::default();
        for msg in client.messages.try_iter() {
            if client.focused {
                batch.read(&msg);
            }
        }
        self.apply_input(batch);
    }

    pub(super) fn ibus_key(&mut self, key: &KeyEvent) -> bool {
        if !self.ibus.active() || !self.ime.focused {
            return false;
        }
        self.ibus_pending();
        // Focus can have moved since the last frame, including into a password.
        let Some(area) = window_recovery::call(self.application.as_mut(), "IME target", |app| {
            app.text_input_area()
        }) else {
            return false;
        };
        if !self.update_ibus(area) {
            return false;
        }
        let Input::Bus(client) = &self.ibus else {
            return false;
        };
        if !client.focused {
            return false;
        }
        let Some(name) = crate::key_names::event_key_text(key, self.modifiers.shift) else {
            return false;
        };
        let Some(sym) = keysym(&name) else {
            return false;
        };
        let code = key.physical_key.to_scancode().unwrap_or(0);
        let m = self.modifiers;
        let state = (m.shift as u32)
            | ((m.control as u32) << 2)
            | ((m.alt as u32) << 3)
            | ((m.meta as u32) << 6)
            | (((key.state == ElementState::Released) as u32) << 30);
        let Ok(reply) = client.connection.call_method(
            Some(client.destination),
            client.path.as_str(),
            Some(CONTEXT),
            "ProcessKeyEvent",
            &(sym, code, state),
        ) else {
            self.fallback();
            return false;
        };
        let mut batch = Batch::default();
        let deadline = std::time::Instant::now() + LIMIT;
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            let Ok(msg) = client.messages.recv_timeout(remaining) else {
                self.fallback();
                return false;
            };
            if msg.recv_position() == reply.recv_position() {
                break;
            }
            batch.read(&msg);
        }
        let consumed = reply.body().deserialize::<bool>().unwrap_or(false) && !batch.forwarded;
        if std::env::var_os("DIV_TRACE_IME").is_some() {
            eprintln!(
                "IBus key consumed={consumed} edits={} hidden={} forward={}",
                batch.events.len(),
                batch.hidden,
                batch.forwarded
            );
        }
        self.apply_input(batch);
        consumed
    }
}

fn keysym(key: &str) -> Option<u32> {
    Some(match key {
        "Backspace" => 0xff08,
        "Tab" => 0xff09,
        "Enter" => 0xff0d,
        "Escape" => 0xff1b,
        "Home" => 0xff50,
        "ArrowLeft" => 0xff51,
        "ArrowUp" => 0xff52,
        "ArrowRight" => 0xff53,
        "ArrowDown" => 0xff54,
        "PageUp" => 0xff55,
        "PageDown" => 0xff56,
        "End" => 0xff57,
        "Delete" => 0xffff,
        "Shift" => 0xffe1,
        "Control" => 0xffe3,
        "Alt" => 0xffe9,
        "Convert" => 0xff23,
        "NonConvert" => 0xff22,
        "Hankaku" => 0xff29,
        "ZenkakuHankaku" => 0xff2a,
        _ if key.starts_with('F') && key.len() > 1 => {
            let n = key[1..].parse::<u32>().ok()?;
            if !(1..=35).contains(&n) {
                return None;
            }
            0xffbd + n
        }
        _ if key.chars().count() == 1 => {
            let c = key.chars().next()? as u32;
            if c <= 255 {
                c
            } else {
                c | 0x01000000
            }
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn signal(member: &str) -> zbus::message::Builder<'_> {
        Message::signal("/org/freedesktop/IBus/InputContext_1", CONTEXT, member).unwrap()
    }

    #[test]
    fn ibus_signal_and_reply_share_the_same_ordered_stream() {
        use std::os::unix::net::UnixStream;
        let (a, b) = UnixStream::pair().unwrap();
        let guid = zbus::Guid::generate();
        let (ready, wait) = mpsc::channel();
        let peer = std::thread::spawn(move || {
            let server = Builder::unix_stream(b)
                .server(guid)
                .unwrap()
                .p2p()
                .build()
                .unwrap();
            let mut calls = MessageIterator::from(&server);
            ready.send(()).unwrap();
            let call = calls.next().unwrap().unwrap();
            server
                .send(&signal("HidePreeditText").build(&()).unwrap())
                .unwrap();
            server.reply(&call.header(), &true).unwrap();
            server
        });
        let connection = Builder::unix_stream(a)
            .p2p()
            .method_timeout(LIMIT)
            .build()
            .unwrap();
        let mut stream = MessageIterator::from(&connection);
        wait.recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        let reply = connection
            .call_method(
                None::<&str>,
                "/org/freedesktop/IBus/InputContext_1",
                Some(CONTEXT),
                "ProcessKeyEvent",
                &(0xff1bu32, 1u32, 0u32),
            )
            .unwrap();
        let server = peer.join().unwrap();
        let mut batch = Batch::default();
        batch.read(&stream.next().unwrap().unwrap());
        assert!(batch.hidden);
        server.close().unwrap();
        assert_eq!(
            stream.next().unwrap().unwrap().recv_position(),
            reply.recv_position()
        );
    }

    #[test]
    fn ibus_preedit_hidden_before_commit_is_one_edit() {
        let attachments = HashMap::<String, OwnedValue>::new();
        let value = Value::from(("IBusText", attachments, "日本", Value::from("")));
        let mut batch = Batch::default();
        batch.read(
            &signal("UpdatePreeditText")
                .build(&(&value, 1u32, true))
                .unwrap(),
        );
        batch.read(&signal("HidePreeditText").build(&()).unwrap());
        assert!(batch.hidden);
        batch.read(&signal("CommitText").build(&value).unwrap());
        assert!(!batch.hidden);
        assert!(
            matches!(batch.events.as_slice(), [Ime::Preedit(s, Some((3,3))), Ime::Commit(c)] if s == "日本" && s == c)
        );
        assert_eq!(keysym("Escape"), Some(0xff1b));
        assert_eq!(keysym(" "), Some(32));
    }
}
