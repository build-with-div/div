//! Compressed messages: the `permessage-deflate` extension (RFC 7692), as a
//! client offers and uses it.

use super::frame::Failure;
use miniz_oxide::deflate::core::{
    compress_to_output, create_comp_flags_from_zip_params, CompressorOxide, TDEFLFlush, TDEFLStatus,
};
use miniz_oxide::inflate::core::{
    decompress, inflate_flags::TINFL_FLAG_HAS_MORE_INPUT, DecompressorOxide,
};
use miniz_oxide::inflate::TINFLStatus;

/// What the client offers. The server may ask for a smaller window than the
/// largest; [`Parameters::can_compress`] says what follows from that.
pub(super) const OFFER: &str = "permessage-deflate; client_max_window_bits";

/// The end of a flushed block, which a message leaves out (RFC 7692,
/// section 7.2.1).
const TAIL: [u8; 4] = [0, 0, 0xff, 0xff];

/// The largest window, 2 to the 15 bytes.
const WINDOW: usize = 1 << 15;

/// Larger messages are sent as they are, so that one of them does not keep a
/// background thread for long. RFC 7692, section 6, leaves the choice to the
/// sender.
const MAX_COMPRESSED: usize = 1024 * 1024;

/// What the server's answer says about the client's side. Its own side needs
/// nothing: the client keeps the largest window from message to message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Parameters {
    client_context_takeover: bool,
    client_window_bits: u8,
}

impl Parameters {
    /// Read the value of the server's `Sec-WebSocket-Extensions` header.
    /// `None` if it is anything but one `permessage-deflate` with parameters
    /// that answer [`OFFER`] (RFC 7692, section 7.1).
    pub(super) fn parse(value: &str) -> Option<Self> {
        let mut parts = value.split(';').map(|part| part.trim_matches([' ', '\t']));
        if parts.next()? != "permessage-deflate" {
            return None;
        }
        let mut parameters = Self {
            client_context_takeover: true,
            client_window_bits: 15,
        };
        let mut seen = Vec::new();
        for part in parts {
            let (name, value) = match part.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (part, None),
            };
            if seen.contains(&name) {
                return None;
            }
            seen.push(name);
            match (name, value) {
                ("server_no_context_takeover", None) => {}
                ("client_no_context_takeover", None) => {
                    parameters.client_context_takeover = false;
                }
                ("server_max_window_bits", Some(bits)) => {
                    window_bits(bits)?;
                }
                ("client_max_window_bits", Some(bits)) => {
                    parameters.client_window_bits = window_bits(bits)?;
                }
                _ => return None,
            }
        }
        Some(parameters)
    }

    /// Whether messages can be sent compressed. The compressor has only the
    /// largest window, so for a server that wants a smaller one they are not,
    /// which section 6 allows.
    fn can_compress(self) -> bool {
        self.client_window_bits == 15
    }
}

/// 8 to 15, which may stand in quotes.
fn window_bits(text: &str) -> Option<u8> {
    let text = text
        .strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
        .unwrap_or(text);
    (8..=15).find(|bits| bits.to_string() == text)
}

/// Decompresses the server's messages.
pub(super) struct Inflater {
    state: Box<DecompressorOxide>,
    /// The last output, which the next message may refer to.
    window: Vec<u8>,
    at: usize,
    /// Whether some of the current message has arrived.
    started: bool,
}

impl Inflater {
    pub(super) fn new() -> Self {
        Self {
            state: Box::default(),
            window: vec![0; WINDOW],
            at: 0,
            started: false,
        }
    }

    /// Decompress some of a message to the end of `message`, which may not
    /// grow beyond `limit`.
    pub(super) fn push(
        &mut self,
        mut input: &[u8],
        message: &mut Vec<u8>,
        limit: usize,
    ) -> Result<(), Failure> {
        self.started |= !input.is_empty();
        loop {
            let (status, read, written) = decompress(
                &mut self.state,
                input,
                &mut self.window,
                self.at,
                TINFL_FLAG_HAS_MORE_INPUT,
            );
            input = &input[read..];
            if written > limit.saturating_sub(message.len()) {
                return Err(Failure::too_large(limit));
            }
            message.extend_from_slice(&self.window[self.at..self.at + written]);
            self.at = (self.at + written) % WINDOW;
            match status {
                TINFLStatus::NeedsMoreInput if input.is_empty() => return Ok(()),
                TINFLStatus::HasMoreOutput => {}
                // A final block. What follows starts a new stream, and still
                // sees the window (RFC 7692, section 7.2.3.5).
                TINFLStatus::Done => {
                    self.state.init();
                    if input.is_empty() {
                        return Ok(());
                    }
                }
                _ => return Err(Failure::protocol("a compressed message is not valid")),
            }
        }
    }

    /// Finish a message. One without any payload is empty, as in Chrome; it
    /// has no block that the tail could finish.
    pub(super) fn finish(&mut self, message: &mut Vec<u8>, limit: usize) -> Result<(), Failure> {
        if std::mem::take(&mut self.started) {
            self.push(&TAIL, message, limit)?;
            self.started = false;
        }
        Ok(())
    }
}

/// Compresses the client's messages.
pub(super) struct Deflater {
    state: Box<CompressorOxide>,
    context_takeover: bool,
}

impl Deflater {
    /// `None` if messages have to be sent as they are.
    pub(super) fn new(parameters: Parameters) -> Option<Self> {
        // Level 6, and a negative window for a stream without a header.
        let flags = create_comp_flags_from_zip_params(6, -15, 0);
        parameters.can_compress().then(|| Self {
            state: Box::new(CompressorOxide::new(flags)),
            context_takeover: parameters.client_context_takeover,
        })
    }

    pub(super) fn takes(&self, message: &[u8]) -> bool {
        message.len() <= MAX_COMPRESSED
    }

    /// The payload that stands for `message`.
    pub(super) fn deflate(&mut self, message: &[u8]) -> Result<Vec<u8>, Failure> {
        if message.is_empty() {
            // RFC 7692, section 7.2.3.6.
            return Ok(vec![0]);
        }
        let mut payload = Vec::with_capacity(message.len() / 2);
        let (status, read) =
            compress_to_output(&mut self.state, message, TDEFLFlush::Sync, |bytes| {
                payload.extend_from_slice(bytes);
                true
            });
        if status != TDEFLStatus::Okay || read != message.len() || !payload.ends_with(&TAIL) {
            return Err(Failure::new(1011, "a message could not be compressed"));
        }
        payload.truncate(payload.len() - TAIL.len());
        if !self.context_takeover {
            self.state.reset();
        }
        Ok(payload)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inflate(inflater: &mut Inflater, payload: &[u8]) -> Result<Vec<u8>, Failure> {
        let mut message = Vec::new();
        for piece in payload.chunks(3) {
            inflater.push(piece, &mut message, 1 << 20)?;
        }
        inflater.finish(&mut message, 1 << 20)?;
        Ok(message)
    }

    // The payloads are the examples of RFC 7692, sections 7.2.3.1 to 7.2.3.5.
    #[test]
    fn the_examples_of_the_rfc_are_read() {
        let mut inflater = Inflater::new();
        for payload in [
            &b"\xf2\x48\xcd\xc9\xc9\x07\x00"[..],
            // Refers to the message before it.
            b"\xf2\x00\x11\x00\x00",
            // Not compressed.
            b"\x00\x05\x00\xfa\xff\x48\x65\x6c\x6c\x6f\x00",
            // A final block, and the message after it.
            b"\xf3\x48\xcd\xc9\xc9\x07\x00\x00",
            b"\xf2\x00\x11\x00\x00",
            // Two blocks.
            b"\xf2\x48\x05\x00\x00\x00\xff\xff\xca\xc9\xc9\x07\x00",
        ] {
            assert_eq!(
                inflate(&mut inflater, payload).unwrap(),
                b"Hello",
                "{payload:x?}"
            );
        }
        assert_eq!(inflate(&mut inflater, b"").unwrap(), b"");
        assert_eq!(inflate(&mut inflater, b"\x00").unwrap(), b"");
        assert_eq!(
            inflate(&mut inflater, b"\xf2\x00\x11\x00\x00").unwrap(),
            b"Hello"
        );
        assert_eq!(
            inflate(&mut inflater, b"\xff\xff\xff").unwrap_err().code,
            1002
        );
    }

    #[test]
    fn what_is_compressed_is_read_again() {
        let words: Vec<u8> = (0..60_000_u32)
            .flat_map(|index| (index * index % 977).to_string().into_bytes())
            .collect();
        for context_takeover in [true, false] {
            let mut deflater = Deflater::new(Parameters {
                client_context_takeover: context_takeover,
                client_window_bits: 15,
            })
            .unwrap();
            let mut inflater = Inflater::new();
            let mut sizes = Vec::new();
            for message in [
                &b"Hello"[..],
                b"Hello",
                b"",
                &words,
                b"\0",
                b"Hello",
                &words,
            ] {
                let payload = deflater.deflate(message).unwrap();
                sizes.push(payload.len());
                assert!(inflate(&mut inflater, &payload).unwrap() == message);
            }
            assert!(sizes[3] < words.len() / 2, "{sizes:?}");
            // The second "Hello" is shorter only if it can refer to the first.
            assert_eq!(sizes[1] < sizes[0], context_takeover, "{sizes:?}");
        }
    }

    #[test]
    fn a_small_payload_cannot_grow_without_limit() {
        let mut deflater = Deflater::new(Parameters::parse("permessage-deflate").unwrap()).unwrap();
        let payload = deflater.deflate(&vec![b'a'; 1 << 20]).unwrap();
        assert!(payload.len() < 5000);
        let mut message = Vec::new();
        let failure = Inflater::new()
            .push(&payload, &mut message, 100_000)
            .unwrap_err();
        assert_eq!(failure.code, 1009);
        assert!(message.len() <= 100_000);
    }

    #[test]
    fn a_smaller_window_turns_compression_off() {
        let parameters = Parameters::parse("permessage-deflate;client_max_window_bits=9").unwrap();
        assert!(Deflater::new(parameters).is_none());
    }
}
