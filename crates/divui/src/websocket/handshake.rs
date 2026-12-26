//! The opening handshake (RFC 6455, section 4), as a client: the request,
//! and the checks of the response.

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

/// The request for `url` (RFC 6455, section 4.1).
pub(super) fn request(
    url: &Url,
    key: &str,
    protocols: &[String],
    headers: &[(String, String)],
) -> Vec<u8> {
    let mut request = format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\
         Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\n",
        url.target(),
        url.host_and_port()
    );
    if !protocols.is_empty() {
        request.push_str(&format!(
            "Sec-WebSocket-Protocol: {}\r\n",
            protocols.join(", ")
        ));
    }
    let own_authorization = headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("authorization"));
    if let (Some(credentials), false) = (url.credentials(), own_authorization) {
        request.push_str(&format!("Authorization: {}\r\n", basic(&credentials)));
    }
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str("\r\n");
    request.into_bytes()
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
    pub(super) fn parse(input: &[u8]) -> Result<Option<(Self, usize)>, String> {
        let Some(end) = input.windows(4).position(|bytes| bytes == b"\r\n\r\n") else {
            if input.len() >= MAX_HEAD {
                return Err("the server's response head is too large".into());
            }
            return Ok(None);
        };
        let invalid = || "the server's response is not HTTP/1.1".to_owned();
        let text = String::from_utf8_lossy(&input[..end]);
        let mut lines = text.split("\r\n");
        let status = lines
            .next()
            .and_then(|line| line.strip_prefix("HTTP/1.1 "))
            .and_then(|line| line.split(' ').next())
            .filter(|status| status.len() == 3 && status.bytes().all(|byte| byte.is_ascii_digit()))
            .and_then(|status| status.parse().ok())
            .ok_or_else(invalid)?;
        let headers = lines
            .map(|line| {
                let (name, value) = line.split_once(':').ok_or_else(invalid)?;
                if !is_token(name) {
                    return Err(invalid());
                }
                let value = value.trim_matches([' ', '\t']);
                Ok((name.to_ascii_lowercase(), value.to_owned()))
            })
            .collect::<Result<_, String>>()?;
        Ok(Some((Self { status, headers }, end + 4)))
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
    /// `key` and `protocols`. This client offers no extension, so any the
    /// server names is an error. The WebSockets Standard adds one check: a
    /// request that names subprotocols needs a response that picks one.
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
        if let Some(extension) = self
            .values("sec-websocket-extensions")
            .find(|value| !value.is_empty())
        {
            return Err(format!(
                "the server chose the extension {extension:?}, which was not offered"
            ));
        }
        let protocol = self.single("sec-websocket-protocol")?.unwrap_or("");
        if protocol.is_empty() && !protocols.is_empty() {
            return Err("the server chose none of the subprotocols".into());
        }
        if !protocol.is_empty() && !protocols.iter().any(|offered| offered == protocol) {
            return Err(format!(
                "the server chose the subprotocol {protocol:?}, which was not offered"
            ));
        }
        Ok(Accepted {
            protocol: protocol.to_owned(),
            extensions: String::new(),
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
            &[("Origin".into(), "http://example.com".into())],
        );
        assert_eq!(
            String::from_utf8(request).unwrap(),
            "GET /chat?a=1 HTTP/1.1\r\nHost: server.example.com:8080\r\n\
             Connection: Upgrade\r\nUpgrade: websocket\r\n\
             Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
             Sec-WebSocket-Protocol: chat, superchat\r\n\
             Authorization: Basic dXNlcjpwYXNz\r\nOrigin: http://example.com\r\n\r\n"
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
            ("HTTP/1.1", "HTTP/1.0", "not HTTP/1.1"),
            ("Upgrade: websocket", "Upgrade: h2c", "Upgrade header"),
            ("Connection: Upgrade", "Connection: close", "Connection header"),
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
                "Sec-WebSocket-Extensions: permessage-deflate",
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
        assert_eq!(Head::parse(b"HTTP/1.1 101 Switching\r\n"), Ok(None));
        assert!(Head::parse(&vec![b'a'; MAX_HEAD]).is_err());
        assert!(Head::parse(b"SSH-2.0-OpenSSH\r\n\r\n").is_err());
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
