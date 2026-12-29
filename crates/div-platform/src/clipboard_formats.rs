//! Formatted text on the system clipboards, as bytes: the Windows
//! "HTML Format", the targets of an X11 or Wayland selection, and the types
//! of a macOS pasteboard.
//!
//! These functions touch no clipboard. The runtimes use them to fill and to
//! read the real one.

/// Text and HTML that go on the clipboard together, or came from it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClipboardContent {
    /// The plain text (`text/plain`).
    pub text: Option<String>,
    /// The formatted text (`text/html`).
    pub html: Option<String>,
    /// Data in an app's own formats: a name and a value each. Only apps made
    /// with Div read them.
    pub custom: Vec<(String, String)>,
}

impl ClipboardContent {
    /// Plain text alone.
    pub fn from_text(text: impl Into<String>) -> Self {
        Self {
            text: Some(text.into()),
            ..Self::default()
        }
    }

    /// Whether there is nothing in it.
    pub fn is_empty(&self) -> bool {
        self.text.is_none() && self.html.is_none() && self.custom.is_empty()
    }
}

/// The name of the Windows format that holds [`ClipboardContent::custom`].
pub const WINDOWS_CUSTOM_FORMAT: &str = "Div Custom Data";

/// The target of a Linux selection that holds [`ClipboardContent::custom`].
pub const LINUX_CUSTOM_TARGET: &str = "application/x-div-custom-data";

/// The type of a macOS pasteboard that holds [`ClipboardContent::custom`].
pub const MACOS_CUSTOM_TYPE: &str = "build.div.custom-data";

/// An app's own formats as bytes: the number of them, then each name and
/// value, a string being its length in bytes and its UTF-8. Numbers are 32 bits,
/// the lowest byte first. `None` when there are none.
pub fn encode_custom(custom: &[(String, String)]) -> Option<Vec<u8>> {
    if custom.is_empty() {
        return None;
    }
    let mut data = u32::try_from(custom.len()).ok()?.to_le_bytes().to_vec();
    for text in custom.iter().flat_map(|(name, value)| [name, value]) {
        data.extend(u32::try_from(text.len()).ok()?.to_le_bytes());
        data.extend_from_slice(text.as_bytes());
    }
    Some(data)
}

/// Read what [`encode_custom`] wrote. Another program can put anything there:
/// data that breaks off or is no UTF-8 gives the formats before that.
pub fn decode_custom(data: &[u8]) -> Vec<(String, String)> {
    fn number(data: &mut &[u8]) -> Option<usize> {
        let (number, rest) = data.split_first_chunk::<4>()?;
        *data = rest;
        usize::try_from(u32::from_le_bytes(*number)).ok()
    }
    fn text(data: &mut &[u8]) -> Option<String> {
        let length = number(data)?;
        let text = data.get(..length)?;
        *data = &data[length..];
        String::from_utf8(text.to_vec()).ok()
    }
    let mut data = data;
    let count = number(&mut data).unwrap_or(0);
    let mut custom = Vec::new();
    while custom.len() < count {
        let Some(format) = text(&mut data).zip(text(&mut data)) else {
            break;
        };
        custom.push(format);
    }
    custom
}

/// The name Windows programs register the HTML clipboard format under.
pub const WINDOWS_HTML_FORMAT: &str = "HTML Format";

const START_FRAGMENT: &str = "<!--StartFragment-->";
const END_FRAGMENT: &str = "<!--EndFragment-->";

/// HTML as the Windows "HTML Format": a header of byte offsets, then the
/// HTML in UTF-8 inside a small document, with comments around the fragment.
/// `source` is the address the HTML came from, if it has one.
pub fn encode_windows_html(html: &str, source: Option<&str>) -> Vec<u8> {
    // Marks the caller's HTML already has would end the fragment early.
    let mut html = html.to_owned();
    while html.contains(START_FRAGMENT) || html.contains(END_FRAGMENT) {
        html = html.replace(START_FRAGMENT, "").replace(END_FRAGMENT, "");
    }
    // A line break in the address would start a header line of its own.
    let source = source.filter(|source| !source.contains(['\r', '\n', '\0']));
    let header = |offsets: [usize; 4]| {
        let [start_html, end_html, start_fragment, end_fragment] = offsets;
        let mut header = format!(
            "Version:0.9\r\nStartHTML:{start_html:010}\r\nEndHTML:{end_html:010}\r\n\
             StartFragment:{start_fragment:010}\r\nEndFragment:{end_fragment:010}\r\n"
        );
        if let Some(source) = source {
            header.push_str("SourceURL:");
            header.push_str(source);
            header.push_str("\r\n");
        }
        header
    };
    let before = format!("<html>\r\n<body>\r\n{START_FRAGMENT}");
    let after = format!("{END_FRAGMENT}\r\n</body>\r\n</html>");
    // Ten digits each, so the header's length doesn't depend on the offsets.
    let start_html = header([0; 4]).len();
    let start_fragment = start_html + before.len();
    let end_fragment = start_fragment + html.len();
    let end_html = end_fragment + after.len();
    let mut data = header([start_html, end_html, start_fragment, end_fragment]);
    data.push_str(&before);
    data.push_str(&html);
    data.push_str(&after);
    data.into_bytes()
}

/// The HTML in data of the Windows "HTML Format".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsHtml {
    /// The whole markup the source program gave, with comments around the
    /// fragment. This is what `text/html` reads as in a web page.
    pub markup: String,
    /// The part between the comments: what was copied.
    pub fragment: String,
    /// The address the HTML came from.
    pub source: Option<String>,
}

/// Read data of the Windows "HTML Format". `None` when it holds no HTML.
/// Offsets that point outside the data are not trusted: the comments in the
/// markup say where the fragment is then.
pub fn decode_windows_html(data: &[u8]) -> Option<WindowsHtml> {
    let data = match data.iter().position(|byte| *byte == 0) {
        Some(end) => &data[..end],
        None => data,
    };
    let mut offsets = [None; 4];
    let names = ["starthtml", "endhtml", "startfragment", "endfragment"];
    let mut source = None;
    let mut at = 0;
    while at < data.len() && data[at] != b'<' {
        let end = data[at..]
            .iter()
            .position(|byte| matches!(byte, b'\r' | b'\n'))
            .map_or(data.len(), |length| at + length);
        let line = String::from_utf8_lossy(&data[at..end]);
        let Some((name, value)) = line.split_once(':') else {
            break;
        };
        let name = name.trim().to_ascii_lowercase();
        if let Some(index) = names.iter().position(|known| *known == name) {
            // -1 says that there is no context.
            offsets[index] = value.trim().parse::<usize>().ok();
        } else if name == "sourceurl" {
            source = Some(value.trim().to_owned()).filter(|value| !value.is_empty());
        }
        at = end;
        while at < data.len() && matches!(data[at], b'\r' | b'\n') {
            at += 1;
        }
    }
    let header_end = at;
    let part = |start: Option<usize>, end: Option<usize>| {
        let (start, end) = (start?, end?);
        (header_end <= start && start <= end && end <= data.len())
            .then(|| String::from_utf8_lossy(&data[start..end]).into_owned())
    };
    let [start_html, end_html, start_fragment, end_fragment] = offsets;
    let fragment = part(start_fragment, end_fragment);
    let markup = part(start_html, end_html)
        .or_else(|| fragment.clone())
        .unwrap_or_else(|| String::from_utf8_lossy(&data[header_end..]).into_owned());
    let fragment = fragment.unwrap_or_else(|| marked_fragment(&markup).to_owned());
    if markup.is_empty() && fragment.is_empty() {
        return None;
    }
    Some(WindowsHtml {
        markup,
        fragment,
        source,
    })
}

/// The part of the markup between the fragment comments, or all of it.
fn marked_fragment(markup: &str) -> &str {
    let start = markup
        .find(START_FRAGMENT)
        .map_or(0, |at| at + START_FRAGMENT.len());
    let end = markup[start..]
        .find(END_FRAGMENT)
        .map_or(markup.len(), |at| start + at);
    &markup[start..end]
}

/// The targets of a Linux selection that give HTML, the preferred first.
pub const LINUX_HTML_TARGETS: [&str; 2] = ["text/html", "text/html;charset=utf-8"];

/// The targets of a Linux selection that give text, the preferred first.
/// `STRING` is Latin-1 (ICCCM, section 2.6.2); the others are UTF-8.
pub const LINUX_TEXT_TARGETS: [&str; 5] = [
    "UTF8_STRING",
    "text/plain;charset=utf-8",
    "text/plain",
    "TEXT",
    "STRING",
];

/// The targets a selection with this content offers, in the order it lists
/// them.
pub fn linux_targets(content: &ClipboardContent) -> Vec<&'static str> {
    let mut targets = Vec::new();
    if content.html.is_some() {
        targets.push(LINUX_HTML_TARGETS[0]);
    }
    if content.text.is_some() {
        targets.extend(LINUX_TEXT_TARGETS);
    }
    if !content.custom.is_empty() {
        targets.push(LINUX_CUSTOM_TARGET);
    }
    targets
}

/// Says that HTML is in UTF-8, for programs that take the bytes of a format
/// and not what the system says about their encoding.
const HTML_ENCODING: &str =
    "<meta http-equiv=\"content-type\" content=\"text/html; charset=utf-8\">";

/// HTML in UTF-8 that names its encoding: `text/html` on Linux and
/// `public.html` on macOS.
pub fn html_with_encoding(html: &str) -> String {
    format!("{HTML_ENCODING}{html}")
}

/// The bytes a selection answers a request for `target` with.
pub fn encode_linux_target(content: &ClipboardContent, target: &str) -> Option<Vec<u8>> {
    if target == LINUX_CUSTOM_TARGET {
        return encode_custom(&content.custom);
    }
    if LINUX_HTML_TARGETS.contains(&target) {
        let html = content.html.as_ref()?;
        return Some(html_with_encoding(html).into_bytes());
    }
    let text = content.text.as_ref()?;
    match target {
        "STRING" => Some(
            text.chars()
                .map(|character| u8::try_from(u32::from(character)).unwrap_or(b'?'))
                .collect(),
        ),
        _ if LINUX_TEXT_TARGETS.contains(&target) => Some(text.as_bytes().to_vec()),
        _ => None,
    }
}

/// The text a selection's answer for `target` holds.
pub fn decode_linux_target(target: &str, data: &[u8]) -> String {
    if target == "STRING" {
        return data.iter().map(|byte| char::from(*byte)).collect();
    }
    let text = decode_marked(data);
    text.trim_end_matches('\0').to_owned()
}

/// UTF-8, or UTF-16 when the data says so: some programs give `text/html` in
/// UTF-16, with a byte order mark or without one.
fn decode_marked(data: &[u8]) -> String {
    let utf16 = |data: &[u8], read: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = data
            .chunks_exact(2)
            .map(|pair| read([pair[0], pair[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    };
    match data {
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes),
        // Markup and most text starts with an ASCII character, which has a
        // zero byte in UTF-16 and none in UTF-8.
        [first, 0, _, ..] if *first != 0 && data.len() % 2 == 0 => utf16(data, u16::from_le_bytes),
        [0, first, _, ..] if *first != 0 && data.len() % 2 == 0 => utf16(data, u16::from_be_bytes),
        _ => String::from_utf8_lossy(data).into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(data: &str, name: &str) -> usize {
        let line = data.lines().find(|line| line.starts_with(name)).unwrap();
        line[name.len() + 1..].parse().unwrap()
    }

    #[test]
    fn windows_offsets_count_bytes() {
        let html = "<b>ü 日本 \u{1f600}</b>";
        let data = encode_windows_html(html, Some("https://example.com/ü"));
        let text = std::str::from_utf8(&data).unwrap();
        assert!(text.starts_with("Version:0.9\r\nStartHTML:"));
        let part = |start, end| {
            std::str::from_utf8(&data[number(text, start)..number(text, end)]).unwrap()
        };
        assert_eq!(part("StartFragment", "EndFragment"), html);
        assert_eq!(
            part("StartHTML", "EndHTML"),
            format!(
                "<html>\r\n<body>\r\n<!--StartFragment-->{html}<!--EndFragment-->\r\n\
                 </body>\r\n</html>"
            )
        );
        assert_eq!(number(text, "EndHTML"), data.len());
        let read = decode_windows_html(&data).unwrap();
        assert_eq!(read.fragment, html);
        assert_eq!(read.source.as_deref(), Some("https://example.com/ü"));
    }

    #[test]
    fn a_source_or_a_mark_in_the_html_cannot_change_the_format() {
        let html = "a<!--EndFragment-->b<!--Start<!--StartFragment-->Fragment-->c";
        let data = encode_windows_html(html, Some("https://a/\r\nStartHTML:0"));
        let read = decode_windows_html(&data).unwrap();
        assert_eq!(read.fragment, "abc");
        assert_eq!(read.source, None);
        assert!(!String::from_utf8(data).unwrap().contains("SourceURL"));
    }

    /// The example of Microsoft's description of the format, with the
    /// selection's offsets and a comment inside the fragment.
    #[test]
    fn windows_data_from_other_programs_reads() {
        let body = "<html><body>\r\n<p>x<!--StartFragment--><b>one</b><!--EndFragment--></p>";
        let header = |start: &str, end: usize, from: usize, to: usize| {
            format!(
                "Version:1.0\r\nStartHTML:{start}\r\nEndHTML:{end:06}\r\nStartFragment:{from:06}\
                 \r\nEndFragment:{to:06}\r\nStartSelection:{from:06}\r\nEndSelection:{to:06}\r\n\
                 SourceURL:file:///C:/a%20b.htm\r\n"
            )
        };
        let length = header("000000", 0, 0, 0).len();
        let from = length + body.find("<b>").unwrap();
        let to = from + "<b>one</b>".len();
        let start = format!("{length:06}");
        let mut data = header(&start, length + body.len(), from, to).into_bytes();
        data.extend_from_slice(body.as_bytes());
        data.extend_from_slice(b"\0garbage");
        let read = decode_windows_html(&data).unwrap();
        assert_eq!(read.markup, body);
        assert_eq!(read.fragment, "<b>one</b>");
        assert_eq!(read.source.as_deref(), Some("file:///C:/a%20b.htm"));

        // Without context the start is -1.
        let mut data = header("-00001", 0, from, to).into_bytes();
        data.extend_from_slice(body.as_bytes());
        assert_eq!(decode_windows_html(&data).unwrap().markup, "<b>one</b>");
    }

    #[test]
    fn wrong_windows_offsets_are_not_followed() {
        let body = "<p>a<!--StartFragment-->b<!--EndFragment-->";
        for offsets in ["9999999999", "0", "-7", "x", "18446744073709551616"] {
            let data = format!(
                "Version:0.9\nStartHTML:{offsets}\nEndHTML:{offsets}\nStartFragment:{offsets}\n\
                 EndFragment:9999999999\n{body}"
            );
            let read = decode_windows_html(data.as_bytes()).unwrap();
            assert_eq!(read.fragment, "b", "{offsets}");
            assert_eq!(read.markup, body, "{offsets}");
        }
        assert_eq!(decode_windows_html(b""), None);
        assert_eq!(decode_windows_html(b"Version:0.9\r\n"), None);
        assert_eq!(
            decode_windows_html(b"<i>a</i>").unwrap().fragment,
            "<i>a</i>"
        );
        // An offset inside a character still gives text.
        let data = "StartFragment:36\nEndFragment:9999\n\u{e9}";
        assert!(decode_windows_html(data.as_bytes()).is_some());
    }

    #[test]
    fn linux_targets_follow_the_content() {
        let both = ClipboardContent {
            text: Some("ü 日".into()),
            html: Some("<b>ü</b>".into()),
            ..ClipboardContent::default()
        };
        assert_eq!(linux_targets(&both)[..2], ["text/html", "UTF8_STRING"]);
        assert!(!linux_targets(&ClipboardContent::from_text("a")).contains(&"text/html"));
        assert!(linux_targets(&ClipboardContent::default()).is_empty());
        for target in linux_targets(&both) {
            let data = encode_linux_target(&both, target).unwrap();
            let text = decode_linux_target(target, &data);
            match target {
                "text/html" => assert!(text.ends_with("charset=utf-8\"><b>ü</b>"), "{text}"),
                "STRING" => assert_eq!(text, "ü ?"),
                _ => assert_eq!(text, "ü 日"),
            }
        }
        assert_eq!(encode_linux_target(&both, "image/png"), None);
    }

    #[test]
    fn custom_formats_round_trip_and_broken_data_ends_early() {
        let custom = vec![
            ("app/x".to_owned(), "\u{fc}\0{}".to_owned()),
            ("app/y".to_owned(), String::new()),
        ];
        let data = encode_custom(&custom).unwrap();
        assert_eq!(decode_custom(&data), custom);
        // Windows gives memory back that is longer than what went in.
        assert_eq!(decode_custom(&[&data[..], &[0; 9]].concat()), custom);
        for end in 0..data.len() {
            let read = decode_custom(&data[..end]);
            assert!(read.len() < 2 && custom.starts_with(&read), "{end}");
        }
        assert_eq!(decode_custom(&[0xff; 64]), []);
        assert_eq!(encode_custom(&[]), None);
        let content = ClipboardContent {
            custom,
            ..ClipboardContent::default()
        };
        assert_eq!(linux_targets(&content), [LINUX_CUSTOM_TARGET]);
        assert_eq!(
            encode_linux_target(&content, LINUX_CUSTOM_TARGET),
            Some(data)
        );
    }

    #[test]
    fn linux_html_in_utf_16_reads() {
        let html = "<b>é</b>";
        let little: Vec<u8> = html.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let big: Vec<u8> = html.encode_utf16().flat_map(u16::to_be_bytes).collect();
        let marked = |mark: &[u8], data: &[u8]| [mark, data].concat();
        for data in [
            little.clone(),
            big.clone(),
            marked(&[0xff, 0xfe], &little),
            marked(&[0xfe, 0xff], &big),
            marked(&[0xef, 0xbb, 0xbf], html.as_bytes()),
            marked(html.as_bytes(), &[0]),
        ] {
            assert_eq!(decode_linux_target("text/html", &data), html, "{data:?}");
        }
    }
}
