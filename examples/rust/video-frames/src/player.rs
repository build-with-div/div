//! The player: a thread that makes the frames and pushes each one when it is
//! due. The buttons send it commands.

use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use div::video::{VideoFrame, VideoSource};

use crate::clip;

/// What the page asks of the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Play,
    Pause,
    /// Go to a frame and stay as it was, playing or paused.
    Seek(u32),
}

/// The time of a frame in the film.
pub fn time_of(number: u32) -> Duration {
    Duration::from_secs(1) * number / clip::RATE
}

fn show(source: &VideoSource, number: u32) {
    let pixels = clip::frame(number);
    match VideoFrame::rgba(clip::WIDTH, clip::HEIGHT, &pixels) {
        Ok(frame) => source.push(frame.with_timestamp(time_of(number))),
        Err(error) => source.fail(error.to_string()),
    }
}

/// Starts the player, paused before the first frame. It ends with the last
/// sender.
pub fn start(source: VideoSource) -> Sender<Command> {
    let (sender, commands) = channel();
    thread::spawn(move || run(&source, &commands));
    sender
}

fn run(source: &VideoSource, commands: &Receiver<Command>) {
    let mut next = 0;
    // While it plays: when frame 0 was due, had it played from there.
    let mut clock: Option<Instant> = None;
    loop {
        let command = match clock {
            None => commands.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(start) => commands.recv_timeout(time_of(next).saturating_sub(start.elapsed())),
        };
        let from = |number| Instant::now().checked_sub(time_of(number));
        match command {
            Ok(Command::Play) => {
                if next >= clip::LENGTH {
                    next = 0;
                }
                clock = clock.or_else(|| from(next));
            }
            Ok(Command::Pause) => clock = None,
            Ok(Command::Seek(number)) => {
                next = number.min(clip::LENGTH - 1);
                show(source, next);
                clock = clock.and_then(|_| from(next));
                next += 1;
            }
            Err(RecvTimeoutError::Timeout) => {
                // A late frame is left out, so the film keeps its time.
                let elapsed = clock.map_or(Duration::ZERO, |start| start.elapsed());
                let due = (elapsed.as_secs_f64() * f64::from(clip::RATE)) as u32;
                next = next.max(due.min(clip::LENGTH - 1));
                show(source, next);
                next += 1;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if next >= clip::LENGTH && clock.is_some() {
            source.end();
            clock = None;
        }
    }
}
