use div::prelude::*;
use div::testing::TestApp;
use div::{Modifiers, Point};
use div_components::primitives::{
    DialogOptions, DialogState, MenuOptions, MenuState, PopoverOptions, PopoverState,
    SelectOptions, SelectState,
};

fn long_list(select: bool) -> TestApp {
    TestApp::new(LogicalSize::new(320.0, 180.0)).mount(|| {
        let (trigger, content, items): (_, _, Vec<_>) = if select {
            let state = SelectState::new(SelectOptions::default());
            let trigger = state.trigger();
            let content = state.content();
            let items = (0..20)
                .map(|i| state.option(&i.to_string(), false))
                .collect();
            (trigger, content, items)
        } else {
            let state = MenuState::new(MenuOptions::default());
            let trigger = state.trigger();
            let content = state.content();
            let items = (0..20).map(|_| state.item(false, None)).collect();
            (trigger, content, items)
        };
        trigger.set_text("Open").unwrap();
        trigger
            .apply_style(&style! { display: block; width: 120px; height: 30px })
            .unwrap();
        content
            .apply_style(&style! { width: 140px; height: 100px; overflow: auto })
            .unwrap();
        for (index, item) in items.into_iter().enumerate() {
            item.set_text(&format!("Item {index}")).unwrap();
            item.apply_style(&style! { height: 20px }).unwrap();
            content.append_child(&item).unwrap();
        }
        view! {
            <div>
                <div style:height="500px" />
                {ViewNode::Element(trigger)}
                <div style:height="600px" />
            </div>
        }
    })
}

#[test]
fn pointer_keeps_a_half_visible_item_still_and_arrow_up_reveals_it() {
    for select in [false, true] {
        let mut app = long_list(select);
        let root = app.document().document_element();
        root.scroll_to(0.0, 500.0).unwrap();
        let trigger = app.by_text("Open");
        app.click(&trigger);
        app.advance_frames(2, 16.0);
        assert_eq!(root.scroll_top().unwrap(), 500.0);
        let first = app.by_text("Item 0");
        let second = app.by_text("Item 1");
        let list = first.parent().unwrap().unwrap();
        list.scroll_to(0.0, 10.0).unwrap();
        let top = list.bounding_rect().unwrap().unwrap().y;
        let rect = first.bounding_rect().unwrap().unwrap();
        assert_eq!(rect.y + rect.height / 2.0, top);
        let point = |y| Point::new(f64::from(rect.x + 10.0), f64::from(y));
        app.pointer_move(point(top + 20.0), Modifiers::NONE);
        assert!(second.has_focus().unwrap());
        app.pointer_move(point(top + 5.0), Modifiers::NONE);
        assert!(first.has_focus().unwrap());
        assert_eq!(list.scroll_top().unwrap(), 10.0);

        app.pointer_move(point(top + 20.0), Modifiers::NONE);
        assert!(second.has_focus().unwrap());
        app.press(Key::ArrowUp);
        assert!(first.has_focus().unwrap());
        assert_eq!(list.scroll_top().unwrap(), 0.0);
        assert_eq!(root.scroll_top().unwrap(), 500.0);

        // The trigger is now above the viewport. Restoring focus must
        // preserve the position the user chose while the list was open.
        root.scroll_to(0.0, 580.0).unwrap();
        app.press(Key::Escape);
        app.advance_frames(2, 16.0);
        assert!(trigger.has_focus().unwrap());
        assert_eq!(root.scroll_top().unwrap(), 580.0);
    }
}

#[test]
fn modal_popover_entry_and_tab_wrap_keep_the_list_still() {
    let mut app = TestApp::new(LogicalSize::new(320.0, 180.0)).mount(|| {
        let state = PopoverState::new(PopoverOptions {
            modal: true,
            ..Default::default()
        });
        let trigger = state.trigger();
        trigger.set_text("Open").unwrap();
        let content = state.content();
        content
            .apply_style(&style! { width: 160px; height: 100px })
            .unwrap();
        mount_view(
            &content,
            view! {
                <div id="list" style:height="80px" style:overflow="auto">
                    <div style:height="150px" />
                    <button>"First"</button>
                    <div style:height="150px" />
                    <button>"Last"</button>
                </div>
            },
        );
        view! { <div>{ViewNode::Element(trigger)}{ViewNode::Element(content)}</div> }
    });
    let trigger = app.by_text("Open");
    app.click(&trigger);
    let list = app.by_id("list");
    assert!(app.by_text("First").has_focus().unwrap());
    assert_eq!(list.scroll_top().unwrap(), 0.0);
    app.press_with(Modifiers::SHIFT, Key::Tab);
    assert!(app.by_text("Last").has_focus().unwrap());
    assert_eq!(list.scroll_top().unwrap(), 0.0);
    app.press(Key::Tab);
    assert!(app.by_text("First").has_focus().unwrap());
    assert_eq!(list.scroll_top().unwrap(), 0.0);
}

#[test]
fn dialog_open_and_focus_return_preserve_the_page_scroll() {
    let mut app = TestApp::new(LogicalSize::new(320.0, 180.0)).mount(|| {
        let state = DialogState::new(DialogOptions::default());
        let trigger = state.trigger();
        trigger.set_text("Open").unwrap();
        let content = state.content();
        let close = state.close_button();
        close.set_text("Done").unwrap();
        content.append_child(&close).unwrap();
        view! {
            <div>
                <div style:height="500px" />
                {ViewNode::Element(trigger)}
                {ViewNode::Element(content)}
                <div style:height="600px" />
            </div>
        }
    });
    let root = app.document().document_element();
    root.scroll_to(0.0, 500.0).unwrap();
    let trigger = app.by_text("Open");
    app.click(&trigger);
    assert!(app.by_text("Done").has_focus().unwrap());
    assert_eq!(root.scroll_top().unwrap(), 500.0);
    root.scroll_to(0.0, 580.0).unwrap();
    app.press(Key::Escape);
    app.advance_frames(2, 16.0);
    assert!(trigger.has_focus().unwrap());
    assert_eq!(root.scroll_top().unwrap(), 580.0);
}
