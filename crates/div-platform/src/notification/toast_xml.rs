//! The XML that describes a toast notification to Windows.

use super::NotificationRequest;

/// The `ToastGeneric` toast for `request`. `icon` is a `file:` URI. A quiet
/// toast makes no sound.
pub(super) fn toast_xml(request: &NotificationRequest, icon: Option<&str>, quiet: bool) -> String {
    let mut xml = String::from("<toast launch=\"click\"");
    if request.require_interaction {
        xml.push_str(" scenario=\"reminder\"");
    }
    xml.push_str("><visual><binding template=\"ToastGeneric\"><text>");
    push_escaped(&mut xml, &request.title);
    xml.push_str("</text>");
    if !request.body.is_empty() {
        xml.push_str("<text>");
        push_escaped(&mut xml, &request.body);
        xml.push_str("</text>");
    }
    if let Some(icon) = icon {
        xml.push_str("<image placement=\"appLogoOverride\" src=\"");
        push_escaped(&mut xml, icon);
        xml.push_str("\"/>");
    }
    xml.push_str("</binding></visual>");
    if request.require_interaction {
        // Windows keeps a reminder on the screen only if it has a button.
        // With no content, the system's own dismiss button has the system's
        // own word on it.
        xml.push_str(
            "<actions><action activationType=\"system\" arguments=\"dismiss\" content=\"\"/>\
             </actions>",
        );
    }
    if quiet {
        xml.push_str("<audio silent=\"true\"/>");
    }
    xml.push_str("</toast>");
    xml
}

/// Append `text` as XML character data, also right inside double quotes.
/// Characters that XML 1.0 has no way to write (its `Char` production) are
/// left out: one of them makes the whole document unreadable.
fn push_escaped(xml: &mut String, text: &str) {
    for character in text.chars() {
        match character {
            '&' => xml.push_str("&amp;"),
            '<' => xml.push_str("&lt;"),
            '>' => xml.push_str("&gt;"),
            '"' => xml.push_str("&quot;"),
            // A parser makes one line feed of a carriage return, with or
            // without a line feed after it (XML 1.0, section 2.11).
            '\t' | '\n' | '\r' => xml.push(character),
            '\0'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {}
            _ => xml.push(character),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> NotificationRequest {
        NotificationRequest {
            title: "Tom & \"Ann\"".into(),
            body: "1 < 2\nnext\u{1b}[0m".into(),
            ..NotificationRequest::default()
        }
    }

    #[test]
    fn text_is_escaped_and_unwritable_characters_go() {
        assert_eq!(
            toast_xml(&request(), None, false),
            "<toast launch=\"click\"><visual><binding template=\"ToastGeneric\">\
             <text>Tom &amp; &quot;Ann&quot;</text><text>1 &lt; 2\nnext[0m</text>\
             </binding></visual></toast>"
        );
    }

    #[test]
    fn options_become_elements() {
        let request = NotificationRequest {
            title: "T".into(),
            require_interaction: true,
            ..NotificationRequest::default()
        };
        assert_eq!(
            toast_xml(&request, Some("file:///C:/a%20b.png"), true),
            "<toast launch=\"click\" scenario=\"reminder\"><visual>\
             <binding template=\"ToastGeneric\"><text>T</text>\
             <image placement=\"appLogoOverride\" src=\"file:///C:/a%20b.png\"/>\
             </binding></visual>\
             <actions><action activationType=\"system\" arguments=\"dismiss\" content=\"\"/>\
             </actions><audio silent=\"true\"/></toast>"
        );
    }
}
