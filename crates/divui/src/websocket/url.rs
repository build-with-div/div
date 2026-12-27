//! The URL of a socket, read as the URL Standard's parser reads a `ws:` or
//! `wss:` URL and with the changes the WebSockets Standard makes to it.
//!
//! There is no base URL, because an app has no page address, so a relative
//! URL is an error. A host name outside ASCII is an error too: write its
//! `xn--` form.

use std::net::Ipv6Addr;

/// A parsed absolute `ws:` or `wss:` URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Url {
    /// `wss:`.
    pub(super) secure: bool,
    /// Percent-encoded, as is the password.
    username: String,
    password: String,
    /// Serialized: an IPv6 address has its brackets.
    host: String,
    /// `None` for the scheme's default port.
    port: Option<u16>,
    path: String,
    query: Option<String>,
}

impl Url {
    /// Parse `input`. `http:` and `https:` become `ws:` and `wss:`. `None` is
    /// the constructor's `SyntaxError`: not a URL, another scheme, or a
    /// fragment.
    pub(super) fn parse(input: &str) -> Option<Self> {
        let input: String = input
            .trim_matches(|c: char| c <= ' ')
            .chars()
            .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
            .collect();
        let (scheme, rest) = input.split_once(':')?;
        let secure = match scheme.to_ascii_lowercase().as_str() {
            "ws" | "http" => false,
            "wss" | "https" => true,
            _ => return None,
        };
        if rest.contains('#') {
            return None;
        }
        let rest = rest.trim_start_matches(['/', '\\']);
        let end = rest.find(['/', '\\', '?']).unwrap_or(rest.len());
        let (authority, rest) = rest.split_at(end);
        let (credentials, host_and_port) = match authority.rsplit_once('@') {
            Some((credentials, host)) => (credentials, host),
            None => ("", authority),
        };
        let (username, password) = credentials.split_once(':').unwrap_or((credentials, ""));
        let (host, port) = split_port(host_and_port)?;
        let default_port = if secure { 443 } else { 80 };
        let (path, query) = match rest.split_once('?') {
            Some((path, query)) => (path, Some(query)),
            None => (rest, None),
        };
        Some(Self {
            secure,
            username: encode(username, in_userinfo_set),
            password: encode(password, in_userinfo_set),
            host: parse_host(host)?,
            port: port.filter(|port| *port != default_port),
            path: normalize_path(path),
            query: query.map(|query| encode(query, in_query_set)),
        })
    }

    /// The URL serialized, as `WebSocket.url` reads.
    pub(super) fn href(&self) -> String {
        let mut href = String::from(self.scheme());
        if !self.username.is_empty() || !self.password.is_empty() {
            href.push_str(&self.username);
            if !self.password.is_empty() {
                href.push(':');
                href.push_str(&self.password);
            }
            href.push('@');
        }
        href.push_str(&self.host_and_port());
        href.push_str(&self.target());
        href
    }

    /// The origin serialized, as `MessageEvent.origin` reads.
    pub(super) fn origin(&self) -> String {
        format!("{}{}", self.scheme(), self.host_and_port())
    }

    /// The `Host` header: the port only when it isn't the default.
    pub(super) fn host_and_port(&self) -> String {
        match self.port {
            Some(port) => format!("{}:{port}", self.host),
            None => self.host.clone(),
        }
    }

    /// The path and query a request line names.
    pub(super) fn target(&self) -> String {
        match &self.query {
            Some(query) => format!("{}?{query}", self.path),
            None => self.path.clone(),
        }
    }

    /// The host to resolve and to check a certificate against.
    pub(super) fn connect_host(&self) -> &str {
        without_brackets(&self.host)
    }

    pub(super) fn connect_port(&self) -> u16 {
        self.port.unwrap_or(if self.secure { 443 } else { 80 })
    }

    /// `user:password` as bytes, when the URL has either.
    pub(super) fn credentials(&self) -> Option<Vec<u8>> {
        if self.username.is_empty() && self.password.is_empty() {
            return None;
        }
        let mut credentials = decode(&self.username);
        credentials.push(b':');
        credentials.extend(decode(&self.password));
        Some(credentials)
    }

    fn scheme(&self) -> &'static str {
        if self.secure {
            "wss://"
        } else {
            "ws://"
        }
    }
}

/// `host` as the resolver and TLS take it: an IPv6 address without brackets.
pub(super) fn without_brackets(host: &str) -> &str {
    host.strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'))
        .unwrap_or(host)
}

fn split_port(text: &str) -> Option<(&str, Option<u16>)> {
    let after_address = text.rfind(']').map_or(0, |end| end + 1);
    let Some(colon) = text[after_address..].find(':') else {
        return Some((text, None));
    };
    let (host, port) = text.split_at(after_address + colon);
    let port = &port[1..];
    if port.is_empty() {
        return Some((host, None));
    }
    if !port.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    // Leading zeros are allowed, so the text may be longer than a port.
    let digits = port.trim_start_matches('0');
    if digits.is_empty() {
        return Some((host, Some(0)));
    }
    Some((host, Some(digits.parse().ok()?)))
}

/// The URL Standard's host parser for a special scheme, with ASCII domains.
fn parse_host(input: &str) -> Option<String> {
    if let Some(address) = input.strip_prefix('[') {
        let address: Ipv6Addr = address.strip_suffix(']')?.parse().ok()?;
        return Some(format!("[{}]", serialize_ipv6(address)));
    }
    let domain = String::from_utf8(decode(input)).ok()?;
    let forbidden = |c: char| !c.is_ascii() || c.is_ascii_control() || "#/:<>?@[\\]^|%".contains(c);
    if domain.is_empty() || domain.contains(forbidden) {
        return None;
    }
    // The standard refuses a space. Chrome keeps it, encoded, as it does "*";
    // no name server knows either name.
    let domain = domain
        .to_ascii_lowercase()
        .replace(' ', "%20")
        .replace('*', "%2A");
    if ends_in_a_number(&domain) {
        let address = parse_ipv4(&domain)?;
        return Some(std::net::Ipv4Addr::from(address).to_string());
    }
    Some(domain)
}

fn ends_in_a_number(domain: &str) -> bool {
    let domain = domain.strip_suffix('.').unwrap_or(domain);
    let last = domain.rsplit('.').next().unwrap_or(domain);
    (!last.is_empty() && last.bytes().all(|byte| byte.is_ascii_digit()))
        || parse_ipv4_number(last).is_some()
}

/// Decimal, octal with a leading `0`, or hexadecimal with a leading `0x`.
fn parse_ipv4_number(text: &str) -> Option<u64> {
    let (digits, radix) = if let Some(digits) = text.strip_prefix("0x") {
        (digits, 16)
    } else if text.len() > 1 && text.starts_with('0') {
        (&text[1..], 8)
    } else {
        (text, 10)
    };
    if digits.is_empty() {
        // "0x" is zero, "" is not a number.
        return (radix == 16).then_some(0);
    }
    if !digits.chars().all(|digit| digit.is_digit(radix)) {
        return None;
    }
    // Too large for u64 is too large for an address as well.
    Some(u64::from_str_radix(digits, radix).unwrap_or(u64::MAX))
}

fn parse_ipv4(domain: &str) -> Option<u32> {
    let domain = domain.strip_suffix('.').unwrap_or(domain);
    let numbers = domain
        .split('.')
        .map(parse_ipv4_number)
        .collect::<Option<Vec<_>>>()?;
    let (last, first) = numbers.split_last()?;
    if first.len() > 3 || first.iter().any(|number| *number > 255) {
        return None;
    }
    let free_bits = 8 * (4 - first.len() as u32);
    if *last >= 1_u64 << free_bits {
        return None;
    }
    let mut address = *last;
    for (index, number) in first.iter().enumerate() {
        address += number << (8 * (3 - index));
    }
    u32::try_from(address).ok()
}

/// Eight pieces in hexadecimal, with the first longest run of two or more
/// zeros as `::`. The standard library writes some addresses with a dotted
/// tail, which the URL Standard does not.
fn serialize_ipv6(address: Ipv6Addr) -> String {
    let pieces = address.segments();
    let (mut start, mut length) = (0, 1);
    let mut index = 0;
    while index < pieces.len() {
        let zeros = pieces[index..]
            .iter()
            .take_while(|piece| **piece == 0)
            .count();
        if zeros > length {
            (start, length) = (index, zeros);
        }
        index += zeros.max(1);
    }
    let join = |pieces: &[u16]| {
        pieces
            .iter()
            .map(|piece| format!("{piece:x}"))
            .collect::<Vec<_>>()
            .join(":")
    };
    if length < 2 {
        return join(&pieces);
    }
    format!(
        "{}::{}",
        join(&pieces[..start]),
        join(&pieces[start + length..])
    )
}

/// The path with its dot segments resolved, from `/`.
fn normalize_path(input: &str) -> String {
    let mut segments: Vec<String> = Vec::new();
    let input = input.strip_prefix(['/', '\\']).unwrap_or(input);
    let mut rest = Some(input);
    while let Some(text) = rest {
        let (segment, after) = match text.find(['/', '\\']) {
            Some(end) => (&text[..end], Some(&text[end + 1..])),
            None => (text, None),
        };
        rest = after;
        let dots = segment.to_ascii_lowercase().replace("%2e", ".");
        match dots.as_str() {
            ".." => {
                segments.pop();
            }
            "." => {}
            _ => {
                segments.push(encode(segment, in_path_set));
                continue;
            }
        }
        if rest.is_none() {
            segments.push(String::new());
        }
    }
    format!("/{}", segments.join("/"))
}

fn encode(text: &str, in_set: fn(u8) -> bool) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if !(0x20..=0x7e).contains(&byte) || in_set(byte) {
            encoded.push_str(&format!("%{byte:02X}"));
        } else {
            encoded.push(byte as char);
        }
    }
    encoded
}

fn in_query_set(byte: u8) -> bool {
    b" \"#<>'".contains(&byte)
}

/// The standard leaves "|" alone; Chrome encodes it.
fn in_path_set(byte: u8) -> bool {
    b" \"#<>?^`{|}".contains(&byte)
}

fn in_userinfo_set(byte: u8) -> bool {
    in_path_set(byte) || b"/:;=@[\\]".contains(&byte)
}

fn decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = |offset: usize| {
            bytes
                .get(index + offset)
                .and_then(|byte| (*byte as char).to_digit(16))
        };
        match (bytes[index], hex(1), hex(2)) {
            (b'%', Some(high), Some(low)) => {
                decoded.push((high * 16 + low) as u8);
                index += 3;
            }
            (byte, _, _) => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    decoded
}

#[cfg(test)]
mod tests {
    use super::*;

    fn href(input: &str) -> Option<String> {
        Url::parse(input).map(|url| url.href())
    }

    // URL Standard, "host parsing", "host serializing" and "URL parsing";
    // WebSockets Standard, the constructor's steps.
    #[test]
    fn urls_are_normalized() {
        for (input, expected) in [
            ("ws://example.com", "ws://example.com/"),
            ("  WSS://Example.COM:443/a b?q=é#", ""),
            (
                "WSS://Example.COM:443/a b?q=é",
                "wss://example.com/a%20b?q=%C3%A9",
            ),
            ("http://example.com:80/x", "ws://example.com/x"),
            ("https://example.com:8443/x", "wss://example.com:8443/x"),
            ("ws:\\\\example.com\\a\\b", "ws://example.com/a/b"),
            ("ws:example.com", "ws://example.com/"),
            (
                "ws://example.com/a/./b/../c/%2E%2e/d",
                "ws://example.com/a/d",
            ),
            ("ws://example.com/a/..", "ws://example.com/"),
            ("ws://example.com/a/.", "ws://example.com/a/"),
            ("ws://u%40:p w@example.com/", "ws://u%40:p%20w@example.com/"),
            ("ws://0x7f.1:9001", "ws://127.0.0.1:9001/"),
            ("ws://[::FFFF:1.2.3.4]:80/", "ws://[::ffff:102:304]/"),
            ("ws://[1:0:0:2:0:0:0:3]", "ws://[1:0:0:2::3]/"),
            ("ws://exam%70le.com", "ws://example.com/"),
            ("ws://example.com:", "ws://example.com/"),
            ("ws://example.com:0080", "ws://example.com/"),
            ("ws://a.example/?q='x'", "ws://a.example/?q=%27x%27"),
        ] {
            let expected = (!expected.is_empty()).then(|| expected.to_owned());
            assert_eq!(href(input), expected, "{input}");
        }
    }

    #[test]
    fn what_is_not_a_socket_url_is_refused() {
        for input in [
            "",
            "/chat",
            "example.com",
            "ftp://example.com/",
            "ws://",
            "ws:///",
            "ws://user@/",
            "ws://example.com/#",
            "ws://example.com/#top",
            "ws://example.com:65536/",
            "ws://example.com:8o/",
            "ws://1.2.3.256/",
            "ws://1.2.3.4.5/",
            "ws://[::1/",
            "ws://[1::2::3]/",
        ] {
            assert_eq!(href(input), None, "{input}");
        }
    }

    #[test]
    fn urls_read_as_in_chromium() {
        // A host name outside ASCII, which this parser refuses.
        const NOT_ASCII: [&str; 5] = [
            "ws://ex\u{e4}mple.example/",
            "ws://ex%C3%A4mple.example/",
            "ws://\u{65e5}\u{672c}.example/",
            "ws://a\u{ad}b.example/",
            "ws://\u{ff45}xample.com/",
        ];
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../tests/fidelity/fixtures/websocket-v1/urls-linux.json"
        ))
        .unwrap();
        // The standard refuses the leading zero as well.
        const LEADING_ZERO: &str = "ws://[::01.2.3.4]/";
        let mut wrong = Vec::new();
        let mut refused = 0;
        for case in fixture["urls"].as_array().unwrap() {
            let input = case["input"].as_str().unwrap();
            let found = href(input);
            if NOT_ASCII.contains(&input) || input == LEADING_ZERO {
                refused += 1;
                assert_eq!(found, None, "{input}");
            } else if found.as_deref() != case["url"].as_str() {
                wrong.push((input, found, &case["url"]));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
        assert_eq!(refused, NOT_ASCII.len() + 1);
    }

    #[test]
    fn a_request_gets_its_parts() {
        let url = Url::parse("wss://user:p%20w@[::1]:9001/live?room=1").unwrap();
        assert_eq!(url.host_and_port(), "[::1]:9001");
        assert_eq!(url.connect_host(), "::1");
        assert_eq!(url.connect_port(), 9001);
        assert_eq!(url.target(), "/live?room=1");
        assert_eq!(url.origin(), "wss://[::1]:9001");
        assert_eq!(url.credentials(), Some(b"user:p w".to_vec()));
        let url = Url::parse("wss://example.com").unwrap();
        assert_eq!((url.connect_port(), url.credentials()), (443, None));
        assert_eq!(url.origin(), "wss://example.com");
    }
}
