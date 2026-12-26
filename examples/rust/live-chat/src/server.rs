//! A chat room inside this process, so that the example needs no network.
//!
//! Everyone in the room gets every line, as text: `name: words`. Robin, who
//! is always there, answers.

use crate::wire::{self, CLOSE, TEXT};
use std::io;
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

const PING: u8 = 9;
const PONG: u8 = 10;

/// Everyone's connection.
#[derive(Clone, Default)]
struct Room(Arc<Mutex<Vec<TcpStream>>>);

impl Room {
    /// Send `line` to everyone. Whoever has left is taken off the list.
    fn say(&self, line: &str) {
        let mut guests = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        guests.retain_mut(|guest| wire::write_frame(guest, TEXT, line.as_bytes()).is_ok());
    }

    /// Answer one guest, between the lines of the room.
    fn answer(&self, guest: &mut TcpStream, opcode: u8, payload: &[u8]) -> io::Result<()> {
        let _guests = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        wire::write_frame(guest, opcode, payload)
    }
}

/// Open a room on a free port of this PC and return its URL.
pub fn open() -> io::Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let url = format!("ws://{}/", listener.local_addr()?);
    let room = Room::default();
    thread::spawn(move || {
        for guest in listener.incoming().flatten() {
            let room = room.clone();
            // An error is a guest who left.
            thread::spawn(move || serve(guest, &room));
        }
    });
    Ok(url)
}

fn serve(mut guest: TcpStream, room: &Room) -> io::Result<()> {
    let head = wire::read_head(&mut guest)?;
    let Some(answer) = wire::accept(&head, "") else {
        return io::Write::write_all(&mut guest, b"HTTP/1.1 426 Upgrade Required\r\n\r\n");
    };
    io::Write::write_all(&mut guest, answer.as_bytes())?;
    room.answer(&mut guest, TEXT, b"Robin: Hello! Say something.")?;
    room.0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(guest.try_clone()?);
    loop {
        let frame = wire::read_frame(&mut guest)?;
        match frame.opcode {
            TEXT => {
                room.say(&String::from_utf8_lossy(&frame.payload));
                let room = room.clone();
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(700));
                    room.say(reply(&frame.payload));
                });
            }
            CLOSE => return room.answer(&mut guest, CLOSE, &frame.payload),
            PING => room.answer(&mut guest, PONG, &frame.payload)?,
            _ => {}
        }
    }
}

fn reply(line: &[u8]) -> &'static str {
    if line.ends_with(b"?") {
        "Robin: Good question. I'll think about it."
    } else {
        "Robin: I can hear you."
    }
}
