//! A tab's focus ring under the mouse and the keyboard. shadcn's tab focuses
//! itself from its mousedown handler, so pinned Chromium 147 treats a press
//! as a script's focus: it shows the ring when nothing, or something with a
//! ring, had the focus, and shows none after an element focused by the mouse
//! (`tests/fidelity/components/states.json`, the `tabs-default` pictures).

use div::prelude::*;
use div::{KeyEventType, Modifiers, MouseButton, MouseEventType};
use div_components::primitives::{Key, TabsOptions, TabsState};
use div_components::{
    Tabs, TabsList, TabsListProps, TabsProps, TabsTrigger, TabsTriggerProps, PRESET,
};

/// The recorded class list draws the ring with `focus-visible:outline-1`; a
/// tab without one keeps the initial `outline-style: none`.
fn has_ring(tab: &Element) -> bool {
    *tab.computed_style().unwrap().outline_style() != BorderStyle::None
}

#[test]
fn a_first_click_selects_and_focuses_a_tab_with_a_ring() {
    let document = Document::new(400, 300).unwrap();
    document.set_style_preset(PRESET).unwrap();
    let state = with_document(&document, || {
        let state = TabsState::new(TabsOptions {
            default_value: Some("one".to_owned()),
            ..TabsOptions::default()
        });
        mount_view(
            &document.body(),
            view! {
                <Tabs state={state.clone()}>
                    <TabsList>
                        <TabsTrigger value={"one"}>"One"</TabsTrigger>
                        <TabsTrigger value={"two"}>"Two"</TabsTrigger>
                    </TabsList>
                </Tabs>
            },
        );
        state
    });
    document.update_all().unwrap();
    let tabs: Vec<Element> = document
        .elements_of_kind(ElementTag::Button)
        .unwrap()
        .into_iter()
        .collect();
    let second = tabs[1].bounding_rect().unwrap().unwrap();
    let (x, y) = (second.x + 5.0, second.y + 5.0);
    for kind in [
        MouseEventType::Move,
        MouseEventType::Down,
        MouseEventType::Up,
    ] {
        document
            .dispatch_mouse_event(kind, x, y, MouseButton::Main, Modifiers::NONE)
            .unwrap();
    }
    document.update_all().unwrap();
    assert_eq!(state.value(), "two");
    assert_eq!(
        document
            .focused_element()
            .unwrap()
            .map(|tab| tab.text_content().unwrap()),
        Some("Two".to_owned())
    );
    assert!(has_ring(&tabs[1]));

    let left = Key::ArrowLeft;
    document
        .dispatch_key_input(
            KeyEventType::Down,
            left.code(),
            left.text(),
            None,
            Modifiers::NONE,
        )
        .unwrap();
    document.update_all().unwrap();
    assert_eq!(state.value(), "one");
    assert!(has_ring(&tabs[0]));
}

#[test]
fn a_click_after_a_mouse_focused_button_shows_no_ring() {
    let document = Document::new(400, 300).unwrap();
    document.set_style_preset(PRESET).unwrap();
    with_document(&document, || {
        let state = TabsState::new(TabsOptions {
            default_value: Some("one".to_owned()),
            ..TabsOptions::default()
        });
        mount_view(
            &document.body(),
            view! {
                <div>
                    <button>"Other"</button>
                    <Tabs state={state.clone()}>
                        <TabsList>
                            <TabsTrigger value={"one"}>"One"</TabsTrigger>
                            <TabsTrigger value={"two"}>"Two"</TabsTrigger>
                        </TabsList>
                    </Tabs>
                </div>
            },
        );
    });
    document.update_all().unwrap();
    let buttons: Vec<Element> = document
        .elements_of_kind(ElementTag::Button)
        .unwrap()
        .into_iter()
        .collect();
    // Other, then Two, then One: no script focus follows a visible ring.
    for index in [0, 2, 1] {
        let rect = buttons[index].bounding_rect().unwrap().unwrap();
        for kind in [
            MouseEventType::Move,
            MouseEventType::Down,
            MouseEventType::Up,
        ] {
            document
                .dispatch_mouse_event(
                    kind,
                    rect.x + rect.width / 2.0,
                    rect.y + rect.height / 2.0,
                    MouseButton::Main,
                    Modifiers::NONE,
                )
                .unwrap();
        }
        document.update_all().unwrap();
        let focused = document.focused_element().unwrap().unwrap();
        assert!(focused.is_same_node(&buttons[index]).unwrap(), "{index}");
        assert!(!has_ring(&buttons[index]), "{index}");
    }
}
