//! A private Unix socket pair. The peer can withhold a reply after
//! publishing a signal, including during shutdown. No session bus needed.
use super::super::super::ibus_focus::{mask, unconsumed};
use super::*;
use crate::desktop::Ime;
use std::collections::HashMap;
use std::os::unix::net::UnixStream;
use zbus::blocking::{connection::Builder as Server, Connection as Peer, MessageIterator};
use zbus::zvariant::{OwnedValue, Value};

const PATH: &str = "/org/freedesktop/IBus/InputContext_1";
const OWNER: &str = ":1.42";

fn next(calls: &mut MessageIterator, name: &str) -> Message {
    let call = calls.next().unwrap().unwrap();
    assert_eq!(call.header().member().unwrap().as_str(), name);
    call
}

fn edit(peer: &Peer, name: &str, text: &str) {
    let attachments = HashMap::<String, OwnedValue>::new();
    let value = Value::from(("IBusText", attachments, text, Value::from("")));
    let builder = Message::signal(PATH, CONTEXT, name)
        .unwrap()
        .sender(OWNER)
        .unwrap();
    let signal = if name == "CommitText" {
        builder.build(&value)
    } else {
        builder.build(&(&value, 1u32, true))
    };
    peer.send(&signal.unwrap()).unwrap();
}

fn pair(
    script: impl FnOnce(&Peer, &mut MessageIterator) + Send + 'static,
) -> (Client, mpsc::Receiver<()>) {
    wire_pair(move |peer, calls, _| script(peer, calls))
}

fn wire_pair(
    script: impl FnOnce(&Peer, &mut MessageIterator, UnixStream) + Send + 'static,
) -> (Client, mpsc::Receiver<()>) {
    let (a, b) = UnixStream::pair().unwrap();
    let wire = b.try_clone().unwrap();
    let (ready, wait) = async_channel::bounded(1);
    let (done, closed) = mpsc::channel();
    std::thread::spawn(move || {
        let peer = Server::unix_stream(b)
            .server(zbus::Guid::generate())
            .unwrap()
            .p2p()
            .build()
            .unwrap();
        let mut calls = MessageIterator::from(&peer);
        ready.try_send(()).unwrap();
        let create = next(&mut calls, "CreateInputContext");
        assert_eq!(create.header().destination().unwrap().as_str(), PORTAL);
        assert_eq!(
            create.header().interface().unwrap().as_str(),
            "org.freedesktop.IBus.Portal"
        );
        let reply = Message::method_return(&create.header())
            .unwrap()
            .sender(OWNER)
            .unwrap()
            .build(&zbus::zvariant::ObjectPath::try_from(PATH).unwrap())
            .unwrap();
        peer.send(&reply).unwrap();
        for method in ["SetCapabilities", "FocusIn"] {
            let call = next(&mut calls, method);
            assert_eq!(call.header().interface().unwrap().as_str(), CONTEXT);
            if method == "SetCapabilities" {
                assert_eq!(call.body().deserialize::<u32>().unwrap(), 9);
            }
            peer.reply(&call.header(), &()).unwrap();
        }
        script(&peer, &mut calls, wire);
        assert!(
            !matches!(calls.next(), Some(Ok(_))),
            "unexpected request after retirement"
        );
        done.send(()).unwrap();
    });
    let client = Client::spawn(Weak::new(), async move {
        let conn = Builder::unix_stream(a)
            .internal_executor(false)
            .p2p()
            .build()
            .await
            .ok()?;
        wait.recv().await.ok()?;
        Some(conn)
    })
    .unwrap();
    assert!(matches!(
        client.updates.recv_timeout(OPEN),
        Ok(Update::Ready("portal"))
    ));
    client.focus().unwrap();
    (client, closed)
}

#[test]
fn ibus_slow_key_keeps_signal_order_and_unconsumed_text() {
    let (client, closed) = pair(|peer, calls| {
        let first = next(calls, "ProcessKeyEvent");
        edit(peer, "UpdatePreeditText", "に");
        std::thread::sleep(Duration::from_millis(35));
        edit(peer, "CommitText", "日");
        peer.reply(&first.header(), &true).unwrap();
        let second = next(calls, "ProcessKeyEvent");
        assert_eq!(second.body().deserialize::<Key>().unwrap(), (233, 18, 0x12));
        peer.reply(&second.header(), &false).unwrap();
    });
    let mut client = Some(client);
    let (batch, consumed) = Client::key(&mut client, (110, 49, 0), super::super::LIMIT).unwrap();
    assert!(consumed);
    assert!(
        matches!(&batch.events[..], [Ime::Preedit(p, _), Ime::Commit(c)] if p == "に" && c == "日")
    );
    let original = unconsumed("é", |_| {
        let state = mask(crate::Modifiers::default(), 0x112, false);
        Client::key(&mut client, (233, 18, state), super::super::LIMIT)
            .unwrap()
            .1
    });
    assert_eq!(original, Some("é"));
    drop(client);
    closed.recv_timeout(OPEN).unwrap();
}

#[test]
fn ibus_key_timeout_forwards_once_and_discards_the_late_commit() {
    let (release, wait) = mpsc::channel();
    let (client, closed) = pair(move |peer, calls| {
        let call = next(calls, "ProcessKeyEvent");
        edit(peer, "CommitText", "late");
        wait.recv_timeout(OPEN).unwrap();
        let _ = peer.reply(&call.header(), &true);
    });
    let mut client = Some(client);
    let mut text = String::new();
    for ch in ['a', 'b'] {
        if let Some(ch) = unconsumed(ch, |_| {
            if let Some((batch, consumed)) =
                Client::key(&mut client, (ch as u32, 38, 0), super::super::LIMIT)
            {
                for event in batch.events {
                    if let Ime::Commit(s) = event {
                        text.push_str(&s);
                    }
                }
                return consumed;
            }
            false
        }) {
            text.push(ch);
        }
    }
    assert!(client.is_none());
    release.send(()).unwrap();
    closed.recv_timeout(OPEN).unwrap();
    assert_eq!(text, "ab");
}

#[test]
fn ibus_windows_and_popup_never_share_an_editor_or_a_commit() {
    fn editor(value: &'static str) -> (Client, mpsc::Receiver<()>) {
        let (sent, wait) = mpsc::channel();
        let client = pair(move |peer, _| {
            edit(peer, "UpdatePreeditText", value);
            edit(peer, "CommitText", value);
            sent.send(()).unwrap();
        });
        wait.recv_timeout(OPEN).unwrap();
        client
    }
    let (first, gone) = editor("old");
    let (second, closed) = editor("other");
    assert!(
        matches!(first.updates.recv_timeout(OPEN), Ok(Update::Edit(b)) if matches!(&b.events[..], [Ime::Preedit(p, _)] if p == "old"))
    );
    drop(first);
    gone.recv_timeout(OPEN).unwrap();
    let (popup, retired) = editor("popup");
    for (editor, text) in [(second, "other"), (popup, "popup")] {
        assert!(
            matches!(editor.updates.recv_timeout(OPEN), Ok(Update::Edit(b)) if matches!(&b.events[..], [Ime::Preedit(p, _)] if p == text))
        );
        assert!(
            matches!(editor.updates.recv_timeout(OPEN), Ok(Update::Edit(b)) if matches!(&b.events[..], [Ime::Commit(c)] if c == text))
        );
    }
    closed.recv_timeout(OPEN).unwrap();
    retired.recv_timeout(OPEN).unwrap();
}

#[test]
fn ibus_closing_while_opening_cancels_the_worker() {
    let (guard, stopped) = mpsc::channel::<()>();
    let client = Client::spawn(Weak::new(), async move {
        let _hold = guard;
        std::future::pending::<Option<Connection>>().await
    })
    .unwrap();
    assert!(matches!(client.poll(), Ok(None)));
    drop(client);
    assert_eq!(
        stopped.recv_timeout(Duration::from_secs(2)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    );
}

#[test]
fn ibus_non_unique_sender_retires_the_context_before_a_key_reply() {
    use std::io::Write;
    let (client, closed) = wire_pair(|_, calls, mut wire| {
        let key = next(calls, "ProcessKeyEvent");
        let msg = Message::signal(PATH, CONTEXT, "HidePreeditText")
            .unwrap()
            .sender(OWNER)
            .unwrap()
            .build(&())
            .unwrap();
        let mut bytes = msg.data().bytes().to_vec();
        let pos = bytes
            .windows(OWNER.len())
            .position(|s| s == OWNER.as_bytes())
            .unwrap();
        bytes[pos..pos + OWNER.len()].copy_from_slice(b"a.bus");
        // Include a successful reply. Merely ignoring the foreign frame
        // would now swallow the key instead of taking the fallback.
        let answer = Message::method_return(&key.header())
            .unwrap()
            .build(&true)
            .unwrap();
        bytes.extend_from_slice(answer.data().bytes());
        wire.write_all(&bytes).unwrap();
    });
    let mut client = Some(client);
    assert_eq!(
        unconsumed("a", |_| Client::key(
            &mut client,
            (97, 38, 0),
            super::super::LIMIT
        )
        .is_some_and(|(_, consumed)| consumed)),
        Some("a")
    );
    assert!(client.is_none());
    closed.recv_timeout(OPEN).unwrap();
}
