//! WebSocket frames (RFC 6455, section 5), as a client reads and writes
//! them.

use super::deflate::Inflater;
use super::MessageData;

const CONTINUATION: u8 = 0x0;
pub(super) const TEXT: u8 = 0x1;
pub(super) const BINARY: u8 = 0x2;
pub(super) const CLOSE: u8 = 0x8;
const PING: u8 = 0x9;
pub(super) const PONG: u8 = 0xa;

/// The bit of a frame's first byte that says its message is compressed (RFC
/// 7692, section 6).
pub(super) const COMPRESSED: u8 = 0x40;

/// The longest payload of a control frame (section 5.5).
pub(super) const MAX_CONTROL: usize = 125;

/// The most memory set aside for a frame because its header says it needs
/// it; the rest follows as the bytes arrive.
const MAX_RESERVED: usize = 64 * 1024;

/// Append a frame with the whole `payload`, masked with `mask`, to `output`.
/// Returns where in `output` the payload starts.
pub(super) fn write(output: &mut Vec<u8>, opcode: u8, mask: [u8; 4], payload: &[u8]) -> usize {
    output.push(0x80 | opcode);
    match payload.len() {
        length @ 0..=125 => output.push(0x80 | length as u8),
        length @ 126..=0xffff => {
            output.push(0x80 | 126);
            output.extend((length as u16).to_be_bytes());
        }
        length => {
            output.push(0x80 | 127);
            output.extend((length as u64).to_be_bytes());
        }
    }
    output.extend(mask);
    let start = output.len();
    output.extend_from_slice(payload);
    for (index, byte) in output[start..].iter_mut().enumerate() {
        *byte ^= mask[index % 4];
    }
    start
}

/// The payload of a Close frame.
pub(super) fn close_payload(code: Option<u16>, reason: &str) -> Vec<u8> {
    let Some(code) = code else {
        return Vec::new();
    };
    let mut payload = code.to_be_bytes().to_vec();
    payload.extend(reason.as_bytes());
    payload
}

/// Why the client fails the connection, with the code its own Close frame
/// gives (section 7.4.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Failure {
    pub(super) code: u16,
    pub(super) message: String,
}

impl Failure {
    pub(super) fn new(code: u16, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    /// What the protocol forbids. Chrome gives all of it the code 1002, text
    /// that is not UTF-8 as well.
    pub(super) fn protocol(message: &str) -> Self {
        Self::new(1002, message)
    }

    pub(super) fn too_large(limit: usize) -> Self {
        Self::new(1009, format!("a message is larger than {limit} bytes"))
    }
}

/// What the server sent.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Incoming {
    Message(MessageData),
    Ping(Vec<u8>),
    Pong,
    Close { code: Option<u16>, reason: String },
}

struct Frame {
    opcode: u8,
    fin: bool,
    remaining: usize,
}

/// A message of which more has to arrive.
struct Message {
    opcode: u8,
    compressed: bool,
    bytes: Vec<u8>,
    /// How many of a text's `bytes` are known to be UTF-8.
    checked: usize,
}

impl Message {
    /// Fail as soon as a text cannot be UTF-8 any more. Only the last
    /// character of what is there may be incomplete, unless it is `whole`.
    fn check(&mut self, whole: bool) -> Result<(), Failure> {
        if self.opcode != TEXT {
            return Ok(());
        }
        match std::str::from_utf8(&self.bytes[self.checked..]) {
            Ok(_) => self.checked = self.bytes.len(),
            Err(error) if whole || error.error_len().is_some() => {
                return Err(Failure::protocol("a text message is not UTF-8"));
            }
            Err(error) => self.checked += error.valid_up_to(),
        }
        Ok(())
    }

    fn finish(self) -> Result<Incoming, Failure> {
        let data = if self.opcode == BINARY {
            MessageData::Binary(self.bytes)
        } else {
            let text = String::from_utf8(self.bytes)
                .map_err(|_| Failure::protocol("a text message is not UTF-8"))?;
            MessageData::Text(text)
        };
        Ok(Incoming::Message(data))
    }
}

/// Reads frames from bytes that arrive in any pieces, and joins fragments
/// into messages.
pub(super) struct Decoder {
    max_message: usize,
    header: Vec<u8>,
    frame: Option<Frame>,
    /// The payload of the control frame being read. It may arrive between
    /// two fragments of a message.
    control: Vec<u8>,
    message: Option<Message>,
    /// Set if the server may compress messages.
    inflater: Option<Inflater>,
}

impl Decoder {
    pub(super) fn new(max_message: usize, inflater: Option<Inflater>) -> Self {
        Self {
            max_message,
            header: Vec::with_capacity(10),
            frame: None,
            control: Vec::new(),
            message: None,
            inflater,
        }
    }

    /// Take bytes from the front of `input`, up to the end of the next whole
    /// item. `Ok(None)` means `input` is used up.
    pub(super) fn read(&mut self, input: &mut &[u8]) -> Result<Option<Incoming>, Failure> {
        loop {
            let frame = match &mut self.frame {
                Some(frame) => frame,
                None => {
                    let Some(frame) = self.read_header(input)? else {
                        return Ok(None);
                    };
                    self.frame.insert(frame)
                }
            };
            let (now, later) = input.split_at(frame.remaining.min(input.len()));
            *input = later;
            frame.remaining -= now.len();
            let control = frame.opcode >= CLOSE;
            let (opcode, fin, whole) = (frame.opcode, frame.fin, frame.remaining == 0);
            match &mut self.message {
                Some(message) if !control => {
                    match self.inflater.as_mut().filter(|_| message.compressed) {
                        Some(inflater) => {
                            inflater.push(now, &mut message.bytes, self.max_message)?;
                            if whole && fin {
                                inflater.finish(&mut message.bytes, self.max_message)?;
                            }
                        }
                        None => message.bytes.extend_from_slice(now),
                    }
                    message.check(whole && fin)?;
                }
                _ => self.control.extend_from_slice(now),
            }
            if !whole {
                return Ok(None);
            }
            self.frame = None;
            if control {
                return self.finish_control(opcode).map(Some);
            }
            if fin {
                if let Some(message) = self.message.take() {
                    return message.finish().map(Some);
                }
            }
        }
    }

    /// The next frame's header, checked, or `None` when more has to arrive.
    fn read_header(&mut self, input: &mut &[u8]) -> Result<Option<Frame>, Failure> {
        let wanted = loop {
            let wanted = match self.header.get(1).map(|byte| byte & 0x7f) {
                None => 2,
                Some(126) => 4,
                Some(127) => 10,
                Some(_) => 2,
            };
            if self.header.len() >= wanted {
                break wanted;
            }
            let Some((byte, rest)) = input.split_first() else {
                return Ok(None);
            };
            self.header.push(*byte);
            *input = rest;
        };
        let (first, second) = (self.header[0], self.header[1]);
        let length = match wanted {
            2 => u64::from(second & 0x7f),
            _ => self.header[2..]
                .iter()
                .fold(0, |length, byte| (length << 8) | u64::from(*byte)),
        };
        self.header.clear();

        let (fin, opcode) = (first & 0x80 != 0, first & 0x0f);
        let compressed = first & COMPRESSED != 0;
        let may_be_compressed = self.inflater.is_some() && matches!(opcode, TEXT | BINARY);
        if first & 0x30 != 0 || (compressed && !may_be_compressed) {
            return Err(Failure::protocol("a frame has a reserved bit set"));
        }
        if second & 0x80 != 0 {
            return Err(Failure::protocol("a frame from the server is masked"));
        }
        // Section 5.2: the shortest form, and the top bit of 64 is zero.
        let shortest = match wanted {
            2 => true,
            4 => length > 125,
            _ => length > 0xffff && length >> 63 == 0,
        };
        if !shortest {
            return Err(Failure::protocol("a frame's length is not valid"));
        }
        match opcode {
            CONTINUATION if self.message.is_none() => {
                return Err(Failure::protocol("a fragment continues no message"));
            }
            TEXT | BINARY if self.message.is_some() => {
                return Err(Failure::protocol(
                    "a message starts before the last one ended",
                ));
            }
            CONTINUATION | TEXT | BINARY => {}
            CLOSE | PING | PONG => {
                if !fin {
                    return Err(Failure::protocol("a control frame is fragmented"));
                }
                if length > MAX_CONTROL as u64 {
                    return Err(Failure::protocol("a control frame is too long"));
                }
                self.control.clear();
                return Ok(Some(Frame {
                    opcode,
                    fin,
                    remaining: length as usize,
                }));
            }
            _ => return Err(Failure::protocol("a frame has an unknown opcode")),
        }

        let message = self.message.get_or_insert_with(|| Message {
            opcode,
            compressed,
            bytes: Vec::new(),
            checked: 0,
        });
        // A compressed message is measured as it is decompressed.
        let room = if message.compressed {
            usize::MAX
        } else {
            self.max_message.saturating_sub(message.bytes.len())
        };
        let remaining = usize::try_from(length)
            .ok()
            .filter(|length| *length <= room)
            .ok_or_else(|| Failure::too_large(self.max_message))?;
        message.bytes.reserve(remaining.min(MAX_RESERVED));
        Ok(Some(Frame {
            opcode,
            fin,
            remaining,
        }))
    }

    fn finish_control(&mut self, opcode: u8) -> Result<Incoming, Failure> {
        let payload = std::mem::take(&mut self.control);
        match opcode {
            PING => Ok(Incoming::Ping(payload)),
            PONG => Ok(Incoming::Pong),
            _ => read_close(&payload),
        }
    }
}

/// The body of a Close frame (section 5.5.1). Chrome takes any code but the
/// three that section 7.4.1 keeps out of frames.
fn read_close(payload: &[u8]) -> Result<Incoming, Failure> {
    let (code, reason) = match payload {
        [] => {
            return Ok(Incoming::Close {
                code: None,
                reason: String::new(),
            })
        }
        [_] => return Err(Failure::protocol("a Close frame has half a status code")),
        [high, low, reason @ ..] => (u16::from_be_bytes([*high, *low]), reason),
    };
    if matches!(code, 1005 | 1006 | 1015) {
        return Err(Failure::protocol("a Close frame's status code is not valid"));
    }
    let reason = std::str::from_utf8(reason)
        .map_err(|_| Failure::protocol("a Close frame's reason is not UTF-8"))?;
    Ok(Incoming::Close {
        code: Some(code),
        reason: reason.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Read `input` in pieces of `step` bytes until it ends or fails.
    fn read_all(input: &[u8], step: usize) -> Result<Vec<Incoming>, Failure> {
        let mut decoder = Decoder::new(1 << 20, None);
        let mut found = Vec::new();
        for mut piece in input.chunks(step) {
            while let Some(item) = decoder.read(&mut piece)? {
                found.push(item);
            }
            assert!(piece.is_empty());
        }
        Ok(found)
    }

    fn text(text: &str) -> Incoming {
        Incoming::Message(MessageData::Text(text.into()))
    }

    // The bytes are the examples of RFC 6455, section 5.7.
    #[test]
    fn the_examples_of_the_rfc_are_read() {
        let mut medium = vec![0x82, 0x7e, 0x01, 0x00];
        medium.extend([7; 256]);
        let mut large = vec![0x82, 0x7f, 0, 0, 0, 0, 0, 1, 0, 0];
        large.extend(vec![9; 65536]);
        let cases: Vec<(Vec<u8>, Incoming)> = vec![
            (b"\x81\x05Hello".to_vec(), text("Hello")),
            (b"\x01\x03Hel\x80\x02lo".to_vec(), text("Hello")),
            (
                b"\x89\x05Hello".to_vec(),
                Incoming::Ping(b"Hello".to_vec()),
            ),
            (
                medium,
                Incoming::Message(MessageData::Binary(vec![7; 256])),
            ),
            (
                large,
                Incoming::Message(MessageData::Binary(vec![9; 65536])),
            ),
        ];
        for (bytes, expected) in cases {
            for step in [1, 3, bytes.len()] {
                let found = read_all(&bytes, step).unwrap();
                assert_eq!(found.len(), 1);
                assert!(found[0] == expected, "{:?}, step {step}", &bytes[..4]);
            }
        }
    }

    #[test]
    fn a_masked_frame_is_written_as_in_the_rfc() {
        let mut output = vec![0xff];
        let start = write(&mut output, TEXT, [0x37, 0xfa, 0x21, 0x3d], b"Hello");
        assert_eq!(start, 7);
        assert_eq!(
            output[1..],
            [0x81, 0x85, 0x37, 0xfa, 0x21, 0x3d, 0x7f, 0x9f, 0x4d, 0x51, 0x58]
        );
        for (length, header) in [
            (125, vec![0x82, 0x80 | 125]),
            (126, vec![0x82, 0xfe, 0, 126]),
            (65535, vec![0x82, 0xfe, 0xff, 0xff]),
            (65536, vec![0x82, 0xff, 0, 0, 0, 0, 0, 1, 0, 0]),
        ] {
            let mut output = Vec::new();
            let start = write(&mut output, BINARY, [0; 4], &vec![0; length]);
            assert_eq!(output[..start - 4], header, "{length}");
            assert_eq!(output.len(), start + length);
        }
    }

    #[test]
    fn a_control_frame_may_come_between_fragments() {
        let found = read_all(b"\x01\x02ab\x89\x01!\x00\x01c\x8a\x00\x80\x01d", 1).unwrap();
        assert_eq!(
            found,
            [Incoming::Ping(b"!".to_vec()), Incoming::Pong, text("abcd")]
        );
    }

    #[test]
    fn close_frames_give_their_code_and_reason() {
        let close = |code, reason: &str| Incoming::Close {
            code,
            reason: reason.into(),
        };
        assert_eq!(read_all(b"\x88\x00", 1).unwrap(), [close(None, "")]);
        assert_eq!(
            read_all(b"\x88\x05\x0f\xa0bye", 2).unwrap(),
            [close(Some(4000), "bye")]
        );
        assert_eq!(close_payload(Some(4000), "bye"), b"\x0f\xa0bye");
        assert!(close_payload(None, "").is_empty());
    }

    #[test]
    fn what_the_protocol_forbids_fails_the_connection() {
        let mut long_ping = b"\x89\x7e\x00\x7e".to_vec();
        long_ping.extend([0; 126]);
        let cases: [(&[u8], u16, &str); 16] = [
            (b"\xc1\x00", 1002, "reserved bit"),
            (b"\x81\x80\0\0\0\0", 1002, "masked"),
            (b"\x83\x00", 1002, "unknown opcode"),
            (b"\x8b\x00", 1002, "unknown opcode"),
            (b"\x80\x00", 1002, "continues no message"),
            (b"\x01\x00\x81\x00", 1002, "before the last one ended"),
            (b"\x09\x00", 1002, "fragmented"),
            (&long_ping, 1002, "too long"),
            (b"\x81\x7e\x00\x05Hello", 1002, "length"),
            (b"\x82\x7f\xff\0\0\0\0\0\0\0", 1002, "length"),
            (b"\x82\x7f\0\0\0\0\0\x20\0\0", 1009, "larger than"),
            (b"\x81\x01\xff", 1002, "not UTF-8"),
            (b"\x88\x01\x03", 1002, "half a status code"),
            (b"\x88\x02\x03\xed", 1002, "not valid"),
            (b"\x88\x02\x03\xee", 1002, "not valid"),
            (b"\x88\x03\x03\xe8\xff", 1002, "reason"),
        ];
        for (bytes, code, message) in cases {
            for step in [1, bytes.len()] {
                let failure = read_all(bytes, step).unwrap_err();
                assert_eq!(failure.code, code, "{bytes:?}");
                assert!(failure.message.contains(message), "{failure:?}");
            }
        }
    }

    #[test]
    fn the_size_limit_counts_all_fragments() {
        let read = |bytes: &[u8]| {
            let mut decoder = Decoder::new(4, Some(Inflater::new()));
            let mut input = bytes;
            decoder.read(&mut input)
        };
        // "Hello", compressed.
        let compressed = read(b"\xc1\x07\xf2\x48\xcd\xc9\xc9\x07\x00");
        assert_eq!(compressed.unwrap_err().code, 1009);
        assert!(read(b"\x82\x04abcd").is_ok());
        assert_eq!(read(b"\x82\x05abcde").unwrap_err().code, 1009);
        assert_eq!(read(b"\x02\x03abc\x80\x02de").unwrap_err().code, 1009);
    }
}
