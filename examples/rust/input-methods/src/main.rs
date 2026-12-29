//! Input methods: a text field in a form, a text area and an editable element,
//! to try the system's Japanese, Chinese or Korean input method with.
//!
//! The line at the bottom says how often the form was sent: the Enter key that
//! chooses a candidate must not send it. With `--log`, every event of the three
//! is written to the standard output, one JSON object per line, for
//! `tools/assistive/input_methods.py`.

use div::StylePreset;
use div::prelude::*;

stylesheet!(styles, "src/input-methods.css");

const SIZE: (f64, f64) = (560.0, 520.0);

/// What is written about each event.
const EVENTS: [&str; 7] = [
    "focus",
    "keydown",
    "compositionstart",
    "compositionupdate",
    "compositionend",
    "beforeinput",
    "input",
];

/// The text as a JSON string.
fn quoted(text: &str) -> String {
    let mut json = String::from('"');
    for character in text.chars() {
        match character {
            '"' => json.push_str("\\\""),
            '\\' => json.push_str("\\\\"),
            control if control < ' ' => json.push_str(&format!("\\u{:04x}", control as u32)),
            other => json.push(other),
        }
    }
    json.push('"');
    json
}

/// The text of a field, or of an editable element.
fn text_of(element: &Element) -> String {
    match element.control_value() {
        Ok(Some(value)) => value,
        _ => element.text_content().unwrap_or_default(),
    }
}

/// One line about `event` at the control called `name`.
fn line(name: &str, control: &Element, event: &Event) -> String {
    let info = event.input_info();
    let data = info
        .and_then(|info| info.data())
        .unwrap_or(event.key_text.as_str());
    let composing = info.map_or(event.is_composing, |info| info.is_composing());
    let kind = info.map_or("", |info| info.input_type().as_str());
    let key = event.key().map_or(String::new(), |key| format!("{key:?}"));
    let place = control
        .bounding_rect()
        .ok()
        .flatten()
        .map_or(String::from("null"), |rect| {
            format!("[{}, {}, {}, {}]", rect.x, rect.y, rect.width, rect.height)
        });
    format!(
        "{{\"control\": {}, \"event\": {}, \"key\": {}, \"kind\": {}, \"data\": {}, \
         \"composing\": {composing}, \"value\": {}, \"place\": {place}}}",
        quoted(name),
        quoted(&event.event_type),
        quoted(&key),
        quoted(kind),
        quoted(data),
        quoted(&text_of(control)),
    )
}

/// For `ref=`: write every event of the control, if `log` is set.
fn follow(name: &'static str, log: bool) -> impl FnOnce(&Element) {
    move |control| {
        if !log {
            return;
        }
        for event in EVENTS {
            let written = control.downgrade();
            control
                .on(event, move |event| {
                    if let Some(control) = written.upgrade() {
                        println!("{}", line(name, &control, event));
                    }
                })
                .expect("a control takes a listener");
        }
    }
}

fn application_view(log: bool) -> ViewNode {
    current_document()
        .adopt_stylesheet(&styles::SHEET)
        .expect("the style sheet applies");
    let sent = create_signal(0_u32);
    let send = move |event: &Event| {
        event.prevent_default();
        sent.update(|sent| *sent += 1);
        if log {
            println!("{{\"control\": \"form\", \"event\": \"submit\"}}");
        }
    };
    view! {
        <main>
            <form on:submit={send}>
                <label for="name">"Name"</label>
                <input id="name" type="text" autofocus="" ref={follow("name", log)} />
                <button>"Send"</button>
            </form>
            <div class="field">
                <label for="notes">"Notes"</label>
                <textarea id="notes" ref={follow("notes", log)}></textarea>
            </div>
            <div class="field">
                <span id="message-label">"Message"</span>
                <div id="message" class="message" contenteditable="" role="textbox"
                    aria-multiline="true" aria-labelledby="message-label"
                    ref={follow("message", log)}></div>
            </div>
            <p role="status">{match sent.get() {
                0 => "Not sent".to_owned(),
                1 => "Sent once".to_owned(),
                times => format!("Sent {times} times"),
            }}</p>
        </main>
    }
}

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
fn main() -> Result<(), Error> {
    let log = std::env::args().any(|argument| argument == "--log");
    App::builder()
        .title("Input methods")
        .size(LogicalSize::new(SIZE.0, SIZE.1))
        .style_preset(StylePreset::BROWSER)
        .build()?
        .run(move || application_view(log))
}

#[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
fn main() -> Result<(), Error> {
    let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0)?)?;
    app.document().set_style_preset(StylePreset::BROWSER)?;
    app.mount(|| application_view(false))?;
    app.render_png_to(0.0, "input-methods.png")?;
    println!("Rendered input-methods.png");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn by_id(root: &Element, id: &str) -> Option<Element> {
        let mut next = root.first_child().unwrap();
        while let Some(element) = next {
            if element.get_attribute("id").unwrap().as_deref() == Some(id) {
                return Some(element);
            }
            if let Some(found) = by_id(&element, id) {
                return Some(found);
            }
            next = element.next_sibling().unwrap();
        }
        None
    }

    #[test]
    fn a_line_is_json_and_a_composition_reaches_every_control() {
        let mut app =
            HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0).unwrap())
                .unwrap();
        app.document()
            .set_style_preset(StylePreset::BROWSER)
            .unwrap();
        app.mount(|| application_view(false)).unwrap();
        let document = app.document().clone();
        document.update_all().unwrap();
        for id in ["name", "notes", "message"] {
            let control = by_id(&document.body(), id).expect(id);
            control.focus().unwrap();
            document.dispatch_composition_start().unwrap();
            document.dispatch_composition_update("にほん").unwrap();
            assert_eq!(text_of(&control), "にほん", "{id}");
            document.dispatch_composition_end("日本").unwrap();
            assert_eq!(text_of(&control), "日本", "{id}");
        }
        assert_eq!(quoted("a\"\\\n"), "\"a\\\"\\\\\\u000a\"");
    }
}
