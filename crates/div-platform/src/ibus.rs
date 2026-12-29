//! X11 IBus clients. XIM can lose the end of a cancelled preview and
//! deliver further conversions as plain text. Keep the context's own
//! preedit and commit signals when its D-Bus service is available.
use super::{ibus_events, Ime};
use zbus::zvariant::{OwnedValue, Value};
use zbus::Message;

#[path = "ibus_window.rs"]
mod window;
#[path = "ibus_worker.rs"]
mod worker;
pub(super) use window::Input;

const CONTEXT: &str = "org.freedesktop.IBus.InputContext";
const LIMIT: std::time::Duration = std::time::Duration::from_millis(500);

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
    fn append(&mut self, other: Self) {
        if !other.events.is_empty() || other.hidden {
            self.hidden = other.hidden;
        }
        self.events.extend(other.events);
        self.forwarded |= other.forwarded;
    }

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
        "CapsLock" => 0xffe5,
        "NumLock" => 0xff7f,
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
    use std::sync::mpsc;
    use zbus::blocking::{connection::Builder, MessageIterator};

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
        assert_eq!(keysym("CapsLock"), Some(0xffe5));
        assert_eq!(keysym("NumLock"), Some(0xff7f));
        assert_eq!(keysym("Dead"), None);
        assert_eq!(keysym("Compose"), None);
        assert_eq!(keysym(" "), Some(32));
    }
}
