//! Import the styled dialog with the state types and the unstyled one on its own.

#![deny(ambiguous_glob_imports)]

use div::prelude::*;

fn styled_dialog() -> ViewNode {
    use div_components::primitives::*;
    use div_components::*;

    let state = DialogState::new(DialogOptions::default());
    view! {
        <Dialog state={state}>
            <DialogTrigger variant={ButtonVariant::Outline}>"Open"</DialogTrigger>
            <DialogContent>
                <DialogTitle>"Profile"</DialogTitle>
                <DialogDescription>"Choose a name."</DialogDescription>
                <DialogClose>"Close"</DialogClose>
            </DialogContent>
        </Dialog>
    }
}

fn unstyled_dialog() -> ViewNode {
    use div_components::primitives::dialog::*;

    view! {
        <Dialog>
            <DialogTrigger>"Open"</DialogTrigger>
            <DialogContent>
                <DialogTitle>"Profile"</DialogTitle>
                <DialogDescription>"Choose a name."</DialogDescription>
                <DialogClose>"Close"</DialogClose>
            </DialogContent>
        </Dialog>
    }
}

#[test]
fn the_two_preludes_supply_dialog_state_and_the_framework_key() {
    use div::prelude::*;
    use div::testing::TestApp;
    use div_components::prelude::*;

    let mut app = TestApp::new(LogicalSize::new(640.0, 480.0))
        .style_preset(PRESET)
        .mount(|| {
            let state = DialogState::new(DialogOptions::default());
            view! {
                <Dialog state={state}>
                    <DialogTrigger>"Open"</DialogTrigger>
                    <DialogContent><DialogTitle>"Profile"</DialogTitle></DialogContent>
                </Dialog>
            }
        });
    let trigger = app.by_text("Open");
    let dialog = trigger.next_sibling().unwrap().unwrap();
    app.click(&trigger);
    app.advance_frames(20, 16.0);
    assert!(dialog.get_attribute("open").unwrap().is_some());
    app.press(Key::Escape);
    app.advance_frames(20, 16.0);
    assert!(dialog.get_attribute("open").unwrap().is_none());
}

#[test]
fn dialog_tags_and_props_resolve_together() {
    for (build, slot) in [
        (styled_dialog as fn() -> ViewNode, Some("dialog-content")),
        (unstyled_dialog, None),
    ] {
        let document = Document::new(640, 480).unwrap();
        document.set_style_preset(div_components::PRESET).unwrap();
        with_document(&document, || mount_view(&document.body(), build()));
        let trigger = document.body().first_child().unwrap().unwrap();
        let content = trigger.next_sibling().unwrap().unwrap();
        assert_eq!(content.local_name().unwrap().as_deref(), Some("dialog"));
        assert_eq!(content.get_attribute("data-slot").unwrap().as_deref(), slot);
    }
}
