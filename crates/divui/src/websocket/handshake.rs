//! The opening handshake (RFC 6455, section 4), as a client: the request,
//! and the checks of the response.

use super::deflate::{self, Parameters};
use super::sha1;
use super::url::Url;
use crate::canvas::export::base64;

/// The largest response head read, in bytes.
pub(super) const MAX_HEAD: usize = 64 * 1024;

/// What the server chose.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Accepted {
    pub(super) protocol: String,
    pub(super) extensions: String,
    /// Set if messages may be compressed.
    pub(super) deflate: Option<Parameters>,
}

/// Whether `text` is an HTTP token: a header's name, or a subprotocol.
pub(super) fn is_token(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && !b"\"(),/:;<=>?@[\\]{}".contains(&byte))
}

/// Whether an app may add the header `name`. The handshake writes the others
/// itself, or they would change what the request means.
pub(super) fn may_set_header(name: &str) -> bool {
    const RESERVED: [&str; 8] = [
        "connection",
        "content-length",
        "expect",
        "host",
        "te",
        "trailer",
        "transfer-encoding",
        "upgrade",
    ];
    let name = name.to_ascii_lowercase();
    is_token(&name) && !RESERVED.contains(&name.as_str()) && !name.starts_with("sec-websocket-")
}

/// Whether `value` can be a header's value.
pub(super) fn is_header_value(value: &str) -> bool {
    !value.chars().any(|c| c.is_ascii_control() && c != '\t')
}

/// The `Sec-WebSocket-Key` for a 16-byte nonce.
pub(super) fn key(nonce: [u8; 16]) -> String {
    base64(&nonce)
}

/// The value of an `Authorization: Basic` header.
pub(super) fn basic(credentials: &[u8]) -> String {
    format!("Basic {}", base64(credentials))
}

/// The request for `url` (RFC 6455, section 4.1), with the two headers that
/// the WebSockets Standard adds against caches. `headers` are the app's, and
/// replace this function's own.
pub(super) fn request(
    url: &Url,
    key: &str,
    protocols: &[String],
    headers: &[(String, String)],
) -> Vec<u8> {
    let mut request = format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nConnection: Upgrade\r\n",
        url.target(),
        url.host_and_port()
    );
    for (name, value) in [
        ("Pragma", "no-cache"),
        ("Cache-Control", "no-cache"),
        ("User-Agent", concat!("div/", env!("CARGO_PKG_VERSION"))),
    ] {
        if !has_header(headers, name) {
            request.push_str(&format!("{name}: {value}\r\n"));
        }
    }
    request.push_str(&format!(
        "Upgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\n\
         Sec-WebSocket-Extensions: {}\r\n",
        deflate::OFFER
    ));
    if !protocols.is_empty() {
        request.push_str(&format!(
            "Sec-WebSocket-Protocol: {}\r\n",
            protocols.join(", ")
        ));
    }
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str("\r\n");
    request.into_bytes()
}

pub(super) fn has_header(headers: &[(String, String)], name: &str) -> bool {
    headers
        .iter()
        .any(|(header, _)| header.eq_ignore_ascii_case(name))
}

/// A response's status and headers.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Head {
    pub(super) status: u16,
    headers: Vec<(String, String)>,
}

impl Head {
    /// Read the head at the start of `input`. `Ok(None)` means more has to
    /// arrive; otherwise the head and its length in bytes.
    ///
    /// As lenient as Chrome: a line may end without its carriage return, a
    /// line that is no header is skipped, and one that starts with a space
    /// continues the line before it.
    pub(super) fn parse(input: &[u8]) -> Result<Option<(Self, usize)>, String> {
        let mut length = None;
        let mut line_start = 0;
        for (index, _) in input.iter().enumerate().filter(|(_, byte)| **byte == b'\n') {
            if line_start > 0 && matches!(&input[line_start..index], b"" | b"\r") {
                length = Some(index + 1);
                break;
            }
            line_start = index + 1;
        }
        let Some(length) = length else {
            if input.len() >= MAX_HEAD {
                return Err("the server's response head is too large".into());
            }
            return Ok(None);
        };
        let text = String::from_utf8_lossy(&input[..length]);
        let mut lines = text.lines();
        let status = lines
            .next()
            .and_then(|line| line.strip_prefix("HTTP/1."))
            .and_then(|line| line.split(' ').nth(1))
            .filter(|status| status.len() == 3 && status.bytes().all(|byte| byte.is_ascii_digit()))
            .and_then(|status| status.parse().ok())
            .ok_or("the server's response is not HTTP/1.1")?;
        let mut headers: Vec<(String, String)> = Vec::new();
        for line in lines {
            let continued = line.starts_with([' ', '\t']);
            if let (true, Some((_, value))) = (continued, headers.last_mut()) {
                value.push(' ');
                value.push_str(line.trim_matches([' ', '\t']));
            } else if let Some((name, value)) = line.split_once(':') {
                if is_token(name) {
                    let value = value.trim_matches([' ', '\t']);
                    headers.push((name.to_ascii_lowercase(), value.to_owned()));
                }
            }
        }
        Ok(Some((Self { status, headers }, length)))
    }

    /// Whether the server wants a name and password (RFC 7617).
    pub(super) fn asks_for_credentials(&self) -> bool {
        self.status == 401
            && self
                .values("www-authenticate")
                .flat_map(|value| value.split(','))
                .filter_map(|challenge| challenge.split_whitespace().next())
                .any(|scheme| scheme.eq_ignore_ascii_case("basic"))
    }

    /// Every value of header `name`, which is lowercase.
    fn values<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        self.headers
            .iter()
            .filter(move |(header, _)| header == name)
            .map(|(_, value)| value.as_str())
    }

    /// The value of a header that may appear once.
    fn single(&self, name: &str) -> Result<Option<&str>, String> {
        let mut values = self.headers.iter().filter(|(header, _)| header == name);
        let first = values.next().map(|(_, value)| value.as_str());
        match values.next() {
            Some(_) => Err(format!("the server sent more than one {name} header")),
            None => Ok(first),
        }
    }

    /// The checks of RFC 6455, section 4.1, on a response to a request with
    /// `key` and `protocols`. The WebSockets Standard adds one: a request
    /// that names subprotocols needs a response that picks one.
    pub(super) fn accept(&self, key: &str, protocols: &[String]) -> Result<Accepted, String> {
        if self.status != 101 {
            return Err(format!(
                "the server answered {} instead of switching to WebSocket",
                self.status
            ));
        }
        if !self
            .single("upgrade")?
            .is_some_and(|value| value.eq_ignore_ascii_case("websocket"))
        {
            return Err("the server's Upgrade header is not \"websocket\"".into());
        }
        if !self
            .values("connection")
            .flat_map(|value| value.split(','))
            .any(|token| token.trim().eq_ignore_ascii_case("upgrade"))
        {
            return Err("the server's Connection header has no \"Upgrade\"".into());
        }
        if self.single("sec-websocket-accept")? != Some(accept_value(key).as_str()) {
            return Err("the server's Sec-WebSocket-Accept header is wrong".into());
        }
        let extensions: Vec<_> = self.values("sec-websocket-extensions").collect();
        let extensions = extensions.join(", ");
        let deflate = Parameters::parse(&extensions);
        if deflate.is_none() && self.values("sec-websocket-extensions").next().is_some() {
            return Err(format!(
                "the server chose the extension {extensions:?}, which was not offered"
            ));
        }
        let protocol = self.single("sec-websocket-protocol")?;
        match protocol {
            None if !protocols.is_empty() => {
                return Err("the server chose none of the subprotocols".into());
            }
            Some(protocol) if !protocols.iter().any(|offered| offered == protocol) => {
                return Err(format!(
                    "the server chose the subprotocol {protocol:?}, which was not offered"
                ));
            }
            _ => {}
        }
        Ok(Accepted {
            protocol: protocol.unwrap_or("").to_owned(),
            extensions,
            deflate,
        })
    }
}

/// The `Sec-WebSocket-Accept` that answers `key` (RFC 6455, section 4.2.2).
fn accept_value(key: &str) -> String {
    base64(&sha1::digest(
        format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    // The key and its answer are RFC 6455's, sections 1.2 and 1.3.
    const KEY: &str = "dGhlIHNhbXBsZSBub25jZQ==";
    const ACCEPT: &str = "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=";

    fn accept(head: &str, protocols: &[&str]) -> Result<Accepted, String> {
        let head = head.replace('\n', "\r\n") + "\r\n\r\n";
        let (parsed, length) = Head::parse(head.as_bytes())?.expect("a whole head");
        assert_eq!(length, head.len());
        let protocols: Vec<_> = protocols.iter().map(ToString::to_string).collect();
        parsed.accept(KEY, &protocols)
    }

    #[test]
    fn the_request_names_the_url_and_what_the_app_asked_for() {
        assert_eq!(key(*b"the sample nonce"), KEY);
        let url = Url::parse("ws://user:pass@server.example.com:8080/chat?a=1").unwrap();
        let request = request(
            &url,
            KEY,
            &["chat".into(), "superchat".into()],
            &[
                ("Origin".into(), "http://example.com".into()),
                ("user-agent".into(), "chat".into()),
            ],
        );
        assert_eq!(
            String::from_utf8(request).unwrap(),
            "GET /chat?a=1 HTTP/1.1\r\nHost: server.example.com:8080\r\n\
             Connection: Upgrade\r\nPragma: no-cache\r\nCache-Control: no-cache\r\n\
             Upgrade: websocket\r\nSec-WebSocket-Version: 13\r\n\
             Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
             Sec-WebSocket-Extensions: permessage-deflate; client_max_window_bits\r\n\
             Sec-WebSocket-Protocol: chat, superchat\r\n\
             Origin: http://example.com\r\nuser-agent: chat\r\n\r\n"
        );
    }

    #[test]
    fn a_right_answer_is_accepted() {
        let head = format!(
            "HTTP/1.1 101 Switching Protocols\nupgrade: WebSocket\n\
             Connection: keep-alive, Upgrade\nSec-WebSocket-Accept: {ACCEPT}"
        );
        assert_eq!(accept(&head, &[]), Ok(Accepted::default()));
        let head = format!("{head}\nSec-WebSocket-Protocol: chat");
        assert_eq!(
            accept(&head, &["superchat", "chat"]).unwrap().protocol,
            "chat"
        );
    }

    #[test]
    fn each_wrong_answer_is_refused() {
        let good = format!(
            "HTTP/1.1 101 Switching Protocols\nUpgrade: websocket\nConnection: Upgrade\n\
             Sec-WebSocket-Accept: {ACCEPT}"
        );
        assert!(accept(&good, &[]).is_ok());
        for (from, to, why) in [
            ("101 Switching Protocols", "200 OK", "answered 200"),
            ("HTTP/1.1", "HTTP/2", "not HTTP/1.1"),
            ("Upgrade: websocket", "Upgrade: h2c", "Upgrade header"),
            (
                "Connection: Upgrade",
                "Connection: close",
                "Connection header",
            ),
            ("s3pPL", "S3pPL", "Accept header is wrong"),
            ("Sec-WebSocket-Accept", "X-Accept", "Accept header is wrong"),
        ] {
            let error = accept(&good.replacen(from, to, 1), &[]).unwrap_err();
            assert!(error.contains(why), "{to}: {error}");
        }
        let cases: [(&str, &[&str], &str); 5] = [
            ("Sec-WebSocket-Protocol: chat", &[], "not offered"),
            ("Sec-WebSocket-Protocol: Chat", &["chat"], "not offered"),
            ("X: y", &["chat"], "none of the subprotocols"),
            (
                "Sec-WebSocket-Protocol: chat\nSec-WebSocket-Protocol: chat",
                &["chat"],
                "more than one",
            ),
            (
                "Sec-WebSocket-Extensions: permessage-bzip2",
                &[],
                "not offered",
            ),
        ];
        for (line, protocols, why) in cases {
            let error = accept(&format!("{good}\n{line}"), protocols).unwrap_err();
            assert!(error.contains(why), "{line}: {error}");
        }
    }

    #[test]
    fn a_partial_head_waits_and_an_endless_one_fails() {
        assert_eq!(Head::parse(b"HTTP/1.1 101 Switching\r\nA: b\r\n"), Ok(None));
        assert!(Head::parse(&vec![b'a'; MAX_HEAD]).is_err());
        assert!(Head::parse(b"SSH-2.0-OpenSSH\r\n\r\n").is_err());
    }

    #[test]
    fn a_challenge_for_a_password_is_recognised() {
        let asks = |head: &str| {
            let (head, _) = Head::parse(head.as_bytes()).unwrap().unwrap();
            head.asks_for_credentials()
        };
        assert!(asks(
            "HTTP/1.1 401 No\nWWW-Authenticate: Basic realm=\"a\"\n\n"
        ));
        assert!(asks(
            "HTTP/1.1 401 No\nWWW-Authenticate: Digest a=b, basic\n\n"
        ));
        assert!(!asks("HTTP/1.1 401 No\nWWW-Authenticate: Bearer\n\n"));
        assert!(!asks("HTTP/1.1 403 No\nWWW-Authenticate: Basic\n\n"));
    }

    #[test]
    fn tokens_and_headers_are_checked() {
        assert!(is_token("chat.v1"));
        for text in ["", "a b", "a,b", "a/b", "\u{e9}", "a\t"] {
            assert!(!is_token(text), "{text:?}");
        }
        assert!(may_set_header("Authorization") && may_set_header("Origin"));
        assert!(!may_set_header("Sec-WebSocket-Key") && !may_set_header("HOST"));
        assert!(is_header_value("Bearer a b") && !is_header_value("a\r\nb"));
    }
}
