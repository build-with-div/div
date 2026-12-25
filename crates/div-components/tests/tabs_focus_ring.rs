//! A tab shows its focus ring for the keyboard and not for the mouse
//! (Selectors 4, section 9.4: `:focus-visible`).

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
fn a_click_selects_and_focuses_a_tab_without_a_ring() {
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
    assert!(!has_ring(&tabs[1]));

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
