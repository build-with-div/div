//! Public components exercised through the headless document's keyboard input.

use div::prelude::*;
use div::{KeyEventType, Modifiers};
use div_components::primitives::*;
use div_components::*;

fn page(build: impl FnOnce() -> ViewNode) -> Document {
    let doc = Document::new(320, 240).unwrap();
    doc.set_style_preset(PRESET).unwrap();
    with_document(&doc, || mount_view(&doc.body(), build()));
    doc.update_all().unwrap();
    doc
}

fn child(parent: &Element, index: usize) -> Element {
    let mut result = parent.first_child().unwrap().unwrap();
    for _ in 0..index {
        result = result.next_sibling().unwrap().unwrap();
    }
    result
}

fn key(doc: &Document, name: &str) {
    let key = div_components::primitives::Key::from_text(name).unwrap();
    let (code, text) = (key.code(), key.text());
    doc.dispatch_key_input(KeyEventType::Down, code, text, text, Modifiers::NONE)
        .unwrap();
    doc.dispatch_key_input(KeyEventType::Up, code, text, None, Modifiers::NONE)
        .unwrap();
    doc.update_all().unwrap();
}

fn attr(element: &Element, name: &str) -> Option<String> {
    element.get_attribute(name).unwrap()
}

#[test]
fn accordion_moves_focus_then_opens_panel() {
    // WAI-ARIA APG Accordion, Keyboard Interaction and Roles, States and Properties.
    let doc = page(|| {
        let state = AccordionState::new(AccordionOptions {
            animated: false,
            ..Default::default()
        });
        view! { <Accordion state={state}>
            <AccordionItem value="one"><AccordionTrigger>"One"</AccordionTrigger><AccordionContent>"One body"</AccordionContent></AccordionItem>
            <AccordionItem value="two"><AccordionTrigger>"Two"</AccordionTrigger><AccordionContent>"Two body"</AccordionContent></AccordionItem>
        </Accordion> }
    });
    let root = child(&doc.body(), 0);
    let first = child(&child(&child(&root, 0), 0), 0);
    let second_item = child(&root, 1);
    let second = child(&child(&second_item, 0), 0);
    let panel = child(&second_item, 1);
    assert_eq!(attr(&second, "aria-controls"), attr(&panel, "id"));
    assert_eq!(attr(&second, "aria-expanded").as_deref(), Some("false"));
    assert!(attr(&panel, "hidden").is_some());
    first.focus().unwrap();
    key(&doc, "ArrowDown");
    assert_eq!(
        attr(&doc.focused_element().unwrap().unwrap(), "id"),
        attr(&second, "id")
    );
    key(&doc, "Enter");
    assert_eq!(attr(&second, "aria-expanded").as_deref(), Some("true"));
    assert!(attr(&panel, "hidden").is_none());
}

#[test]
fn collapsible_button_expands_and_collapses() {
    // WAI-ARIA APG Disclosure: Enter and Space toggle aria-expanded.
    let doc = page(|| {
        view! { <Collapsible state={CollapsibleState::new(Default::default())}>
            <CollapsibleTrigger>"Details"</CollapsibleTrigger><CollapsibleContent>"More"</CollapsibleContent>
        </Collapsible> }
    });
    let root = child(&doc.body(), 0);
    let button = child(&root, 0);
    let panel = child(&root, 1);
    assert_eq!(attr(&button, "aria-controls"), attr(&panel, "id"));
    assert!(attr(&panel, "hidden").is_some());
    button.focus().unwrap();
    key(&doc, "Enter");
    assert_eq!(attr(&button, "aria-expanded").as_deref(), Some("true"));
    assert!(attr(&panel, "hidden").is_none());
    key(&doc, " ");
    assert_eq!(attr(&button, "aria-expanded").as_deref(), Some("false"));
    assert!(attr(&panel, "hidden").is_some());
}

#[test]
fn slider_keyboard_sets_aria_value() {
    // WAI-ARIA APG Slider: an arrow moves one step; End selects maximum.
    let doc = page(|| {
        let state = SliderState::new(SliderOptions {
            min: 0.0,
            max: 10.0,
            step: 2.0,
            default_value: vec![4.0],
            ..Default::default()
        });
        view! { <Slider state={state} labels={vec!["Volume".into()]} /> }
    });
    let thumb = child(&child(&doc.body(), 0), 1);
    assert_eq!(attr(&thumb, "role").as_deref(), Some("slider"));
    assert_eq!(attr(&thumb, "aria-valuenow").as_deref(), Some("4"));
    thumb.focus().unwrap();
    key(&doc, "ArrowRight");
    assert_eq!(attr(&thumb, "aria-valuenow").as_deref(), Some("6"));
    key(&doc, "End");
    assert_eq!(attr(&thumb, "aria-valuenow").as_deref(), Some("10"));
    // WAI-ARIA 1.2 slider/aria-valuetext and Core-AAM 1.2 range mappings:
    // the numeric range is present even when the author supplies spoken text.
    let check_value = |text| {
        let tree = doc.accessibility_update().unwrap();
        let slider = tree
            .nodes
            .iter()
            .map(|(_, node)| node)
            .find(|node| node.role() == div::AccessibilityRole::Slider)
            .unwrap();
        assert_eq!(slider.label(), Some("Volume"));
        assert_eq!(slider.numeric_value(), Some(10.0));
        assert_eq!(slider.min_numeric_value(), Some(0.0));
        assert_eq!(slider.max_numeric_value(), Some(10.0));
        assert_eq!(slider.value(), text);
    };
    check_value(None);
    thumb
        .set_attribute("aria-valuetext", "Maximum volume")
        .unwrap();
    check_value(Some("Maximum volume"));
}

#[test]
fn toggle_reports_pressed_and_group_moves_focus() {
    // APG Button (toggle), and APG Keyboard Interface (roving tabindex).
    let doc = page(|| {
        view! { <div>
            <Toggle state={ToggleState::new(Default::default())}>"Mute"</Toggle>
            <ToggleGroup state={ToggleGroupState::new(Default::default())} label="Align">
                <ToggleGroupItem value="first">"First"</ToggleGroupItem>
                <ToggleGroupItem value="disabled" disabled={true}>"Disabled"</ToggleGroupItem>
                <ToggleGroupItem value="last" label="Align end">"Last"</ToggleGroupItem>
            </ToggleGroup>
        </div> }
    });
    let root = child(&doc.body(), 0);
    let mute = child(&root, 0);
    mute.focus().unwrap();
    assert_eq!(attr(&mute, "aria-pressed").as_deref(), Some("false"));
    key(&doc, "Enter");
    assert_eq!(attr(&mute, "aria-pressed").as_deref(), Some("true"));
    let group = child(&root, 1);
    assert_eq!(attr(&group, "aria-label").as_deref(), Some("Align"));
    assert_eq!(
        attr(&child(&group, 2), "aria-label").as_deref(),
        Some("Align end")
    );
    child(&group, 0).focus().unwrap();
    key(&doc, "ArrowRight");
    assert_eq!(
        doc.focused_element()
            .unwrap()
            .unwrap()
            .text_content()
            .unwrap(),
        "Last"
    );
    key(&doc, "Enter");
    assert_eq!(
        attr(&child(&group, 2), "aria-pressed").as_deref(),
        Some("true")
    );
    assert_eq!(
        attr(&child(&group, 1), "aria-pressed").as_deref(),
        Some("false")
    );
}

#[path = "../../../examples/rust/components-gallery/src/accordion.rs"]
mod accordion_gallery;
#[path = "../../../examples/rust/components-gallery/src/collapsible.rs"]
mod collapsible_gallery;
#[path = "../../../examples/rust/components-gallery/src/slider.rs"]
mod slider_gallery;
#[path = "../../../examples/rust/components-gallery/src/toggle.rs"]
mod toggle_gallery;
#[path = "../../../examples/rust/components-gallery/src/toggle_group.rs"]
mod toggle_group_gallery;

/// The gallery's layout helper, which its Toggle section calls.
pub(crate) fn row(children: Vec<ViewNode>) -> ViewNode {
    view! {
        <div
            style:display="flex"
            style:flex-wrap="wrap"
            style:align-items="center"
            style:gap="8px"
        >
            {children}
        </div>
    }
}

#[test]
fn gallery_handoff_mounts() {
    page(|| {
        view! { <div>
            {accordion_gallery::section()} {collapsible_gallery::section()}
            {slider_gallery::section()} {toggle_gallery::section()} {toggle_group_gallery::section()}
        </div> }
    });
}
