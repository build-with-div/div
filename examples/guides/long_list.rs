//! A long list: `VirtualFor` gives elements only to the rows in sight.

use div::prelude::*;
#[cfg(test)]
use div::testing::TestApp;

#[derive(Clone)]
struct Message {
    id: u64,
    text: String,
}

fn message(id: u64) -> Message {
    // Some are long, so the rows have different heights.
    let more = " All quiet on this line.".repeat(1 + (id % 5) as usize * 4);
    Message {
        id,
        text: format!("{id}:{more}"),
    }
}

fn chat() -> ViewNode {
    let messages = create_signal((0..100_000).map(message).collect::<Vec<_>>());
    let list = create_virtual_list(VirtualListOptions {
        row_height: 40.0,
        stay_at_end: true,
        ..Default::default()
    });
    let send = move |_: &Event| {
        messages.update(|all| all.push(message(all.len() as u64)));
    };
    view! {
        <div style="display: flex; flex-direction: column; height: 100vh; font-size: 14px">
            <div style="display: flex; gap: 8px; padding: 8px">
                <button id="send" on:click={send}>"Send"</button>
                <button id="first" on:click={move |_| list.scroll_to_row(0, RowAlign::Start)}>
                    "First message"
                </button>
                {Show(
                    move || !list.is_at_end(),
                    || view! { <span></span> },
                    move || view! {
                        <button id="end" on:click={move |_| list.scroll_to_end()}>"To the end"</button>
                    },
                )}
            </div>
            <div ref={list.port} role="list" aria-label="Messages" tabindex="0"
                style="flex: 1; min-height: 0; overflow-y: auto">
                {VirtualFor(
                    list,
                    move || messages.with(Vec::len),
                    move |row| messages.with(|all| all[row].clone()),
                    |message| message.id,
                    |message, _row| view! {
                        <div role="listitem" style="padding: 8px">{message.text}</div>
                    },
                )}
            </div>
        </div>
    }
}

#[test]
fn a_new_message_shows_while_the_list_is_at_its_end() {
    let mut app = TestApp::new(LogicalSize::new(400.0, 300.0)).mount(chat);
    let shows = |app: &mut TestApp, id| {
        app.advance_frame(16.0);
        app.find_text(&message(id).text).is_some()
    };
    assert!(shows(&mut app, 99_999));
    app.click(&app.by_id("send"));
    assert!(shows(&mut app, 100_000));

    app.click(&app.by_id("first"));
    assert!(shows(&mut app, 0));
    app.click(&app.by_id("send"));
    assert!(!shows(&mut app, 100_001));

    app.click(&app.by_id("end"));
    assert!(shows(&mut app, 100_001));
}
