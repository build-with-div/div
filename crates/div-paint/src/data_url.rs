//! `data:` URLs.

/// `text` after `scheme`, whose case does not count.
pub fn strip_scheme<'a>(text: &'a str, scheme: &str) -> Option<&'a str> {
    let start = text.get(..scheme.len())?;
    start
        .eq_ignore_ascii_case(scheme)
        .then(|| &text[scheme.len()..])
}

/// The body of a `data:` URL, after its scheme (Fetch Standard, "data: URL
/// processor").
pub fn data_url_bytes(data: &str) -> Option<Vec<u8>> {
    let (mime_type, body) = data.split_once(',')?;
    let body = percent_decode(body.split('#').next()?);
    let mime_type = mime_type.trim_matches([' ', '\t', '\n', '\x0c', '\r']);
    let base64 = mime_type
        .rsplit_once(';')
        .is_some_and(|(_, last)| last.trim_start_matches(' ').eq_ignore_ascii_case("base64"));
    if base64 {
        forgiving_base64(&body)
    } else {
        Some(body)
    }
}

/// URL Standard, "percent-decode".
pub fn percent_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let digits = bytes.get(index + 1..index + 3).and_then(|digits| {
            let digits = std::str::from_utf8(digits).ok()?;
            // `from_str_radix` also takes a sign, which is no hex digit.
            digits
                .bytes()
                .all(|digit| digit.is_ascii_hexdigit())
                .then_some(digits)
        });
        match digits.and_then(|digits| u8::from_str_radix(digits, 16).ok()) {
            Some(byte) if bytes[index] == b'%' => {
                decoded.push(byte);
                index += 3;
            }
            _ => {
                decoded.push(bytes[index]);
                index += 1;
            }
        }
    }
    decoded
}

/// Infra Standard, "forgiving-base64 decode".
fn forgiving_base64(data: &[u8]) -> Option<Vec<u8>> {
    let mut data: Vec<u8> = data
        .iter()
        .copied()
        .filter(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\x0c' | b'\r'))
        .collect();
    if data.len() % 4 == 0 {
        let padding = data.iter().rev().take(2).take_while(|&&byte| byte == b'=');
        data.truncate(data.len() - padding.count());
    }
    if data.len() % 4 == 1 {
        return None;
    }
    let mut decoded = Vec::with_capacity(data.len() * 3 / 4);
    let (mut buffer, mut bits) = (0_u32, 0);
    for byte in data {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            decoded.push((buffer >> bits) as u8);
        }
    }
    Some(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 4648's test vectors, then white space, missing padding and wrong
    /// lengths, as the Infra Standard's algorithm treats them.
    #[test]
    fn data_urls_decode_as_the_fetch_standard_says() {
        for (input, output) in [
            ("", Some("")),
            ("Zg==", Some("f")),
            ("Zm8=", Some("fo")),
            ("Zm9v", Some("foo")),
            ("Zm9vYg==", Some("foob")),
            ("Zm9vYmE=", Some("fooba")),
            ("Zm9vYmFy", Some("foobar")),
            (" Zm\t9v\n", Some("foo")),
            ("Zg", Some("f")),
            ("Zg=", None),
            ("Zm9vY", None),
            ("Zm9_", None),
        ] {
            let output = output.map(|text| text.as_bytes().to_vec());
            assert_eq!(forgiving_base64(input.as_bytes()), output, "{input:?}");
        }
        for (input, output) in [
            ("test,X", Some(b"X".to_vec())),
            ("X", None),
            (",X#X", Some(b"X".to_vec())),
            (",%FF", Some(vec![255])),
            (",%%%", Some(b"%%%".to_vec())),
            ("; charset=x   ;  base64,WA", Some(b"X".to_vec())),
            (";base64;,WA", Some(b"WA".to_vec())),
        ] {
            assert_eq!(data_url_bytes(input), output, "{input:?}");
        }
    }
}
