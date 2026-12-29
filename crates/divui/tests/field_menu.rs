//! Headless tests of the text editing context menu, including its AccessKit tree.
#![cfg(feature = "testing")]

use div::clipboard::ClipboardContent;
use div::testing::TestApp;
use div::{
    AccessibilityRole as Role, Element, FieldMenu, FieldMenuCommand, Key, LogicalSize, Modifiers,
    MouseButton, Point, StylePreset,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn page(tag: &str) -> (TestApp, Element) {
    let app = TestApp::new(LogicalSize::new(480., 340.)).style_preset(StylePreset::BROWSER);
    let doc = app.document();
    let field = Element::create(doc, tag).unwrap();
    field.set_attribute("style", "position:absolute;left:10px;top:10px;width:180px;height:24px;font:16px/24px monospace;margin:0;padding:0;border:none").unwrap();
    if tag == "div" {
        field.set_attribute("contenteditable", "true").unwrap();
    }
    if tag == "input" {
        field.set_attribute("value", "hello world").unwrap();
    } else {
        field.set_text("hello world").unwrap();
    }
    doc.body().append_child(&field).unwrap();
    doc.update_all().unwrap();
    (app, field)
}

fn entries(app: &TestApp) -> Vec<(String, bool)> {
    let tree = app.document().accessibility_update().unwrap();
    let panel = tree
        .nodes
        .iter()
        .find(|(_, node)| node.role() == Role::Menu)
        .unwrap();
    assert!(tree
        .nodes
        .iter()
        .any(|(_, node)| node.children().contains(&panel.0)));
    assert!(tree.focus == panel.0 || panel.1.children().contains(&tree.focus));
    tree.nodes
        .iter()
        .filter(|(_, node)| node.role() == Role::MenuItem)
        .map(|(id, node)| {
            assert!(panel.1.children().contains(id));
            (node.label().unwrap().to_string(), !node.is_disabled())
        })
        .collect()
}

fn pick(app: &mut TestApp, label: &str) {
    app.press(Key::ContextMenu);
    let tree = app.document().accessibility_update().unwrap();
    let (_, row) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.role() == Role::MenuItem && node.label() == Some(label))
        .unwrap();
    assert!(!row.is_disabled(), "{label}");
    let rect = row.bounds().unwrap();
    let point = Point::new(rect.x0 + 6., (rect.y0 + rect.y1) / 2.);
    app.pointer_down(point, MouseButton::Main, Modifiers::NONE);
    app.pointer_up(point, MouseButton::Main, Modifiers::NONE);
    assert!(!app.document().has_open_popup(), "{label}");
}

#[test]
fn mouse_preserves_the_range_and_keyboard_cycles_shared_initials() {
    let (mut app, field) = page("input");
    field.focus().unwrap();
    field.set_selection(5, 0).unwrap();
    let pos = Point::new(29., 22.);
    app.pointer_down(pos, MouseButton::Secondary, Modifiers::NONE);
    app.pointer_up(pos, MouseButton::Secondary, Modifiers::NONE);
    assert_eq!(field.selection().unwrap(), Some((0, 5)));
    assert_eq!(
        entries(&app),
        [
            ("Undo".into(), false),
            ("Redo".into(), false),
            ("Cut".into(), true),
            ("Copy".into(), true),
            ("Paste".into(), false),
            ("Delete".into(), true),
            ("Select all".into(), true)
        ]
    );
    app.press(Key::Char('c'));
    app.press(Key::Char('C'));
    app.press(Key::Enter);
    assert_eq!(app.document().clipboard_text().unwrap(), "hello");
    assert_eq!(field.selection().unwrap(), Some((0, 5)));
    let closed = app.document().accessibility_update().unwrap();
    assert!(closed
        .nodes
        .iter()
        .all(|(_, node)| node.role() != Role::Menu));
    assert!(field
        .is_same_node(&app.document().focused_element().unwrap().unwrap())
        .unwrap());
    app.right_click(&field);
    let (start, end) = field.selection().unwrap().unwrap();
    assert!(start >= 6 && end <= 11);
    if cfg!(target_os = "macos") {
        assert_eq!((start, end), (6, 11));
    } else {
        assert_eq!(start, end);
    }
}

#[test]
fn textarea_commands_share_keyboard_input_events() {
    let (mut app, field) = page("textarea");
    let log = Rc::new(RefCell::new(Vec::new()));
    for event in ["beforeinput", "input"] {
        let log = log.clone();
        field
            .on(event, move |e| {
                log.borrow_mut().push((
                    event,
                    e.input_info().unwrap().input_type().as_str().to_string(),
                ))
            })
            .unwrap();
    }
    field.focus().unwrap();
    field.set_selection(0, 5).unwrap();
    pick(&mut app, "Cut");
    assert_eq!(app.document().clipboard_text().unwrap(), "hello");
    assert_eq!(field.control_value().unwrap().unwrap(), " world");
    pick(&mut app, "Undo");
    assert_eq!(field.control_value().unwrap().unwrap(), "hello world");
    pick(&mut app, "Redo");
    assert_eq!(field.control_value().unwrap().unwrap(), " world");
    pick(&mut app, "Paste");
    assert_eq!(field.control_value().unwrap().unwrap(), "hello world");
    pick(&mut app, "Select all");
    assert_eq!(field.selection().unwrap(), Some((0, 11)));
    pick(&mut app, "Delete");
    assert_eq!(field.control_value().unwrap().unwrap(), "");
    let expected: Vec<_> = [
        "deleteByCut",
        "historyUndo",
        "historyRedo",
        "insertFromPaste",
        "deleteContentForward",
    ]
    .into_iter()
    .flat_map(|ty| [("beforeinput", ty.to_string()), ("input", ty.to_string())])
    .collect();
    assert_eq!(*log.borrow(), expected);
    field
        .on("beforeinput", |event| event.prevent_default())
        .unwrap();
    pick(&mut app, "Paste");
    assert_eq!(field.control_value().unwrap().unwrap(), "");
    assert_eq!(log.borrow().last().unwrap().0, "beforeinput");
}

#[test]
fn editing_host_offers_both_paste_formats() {
    let (mut app, field) = page("div");
    app.right_click(&field);
    assert!(entries(&app).contains(&("Paste as plain text".into(), false)));
    app.press(Key::Escape);
    let clipboard = ClipboardContent {
        text: Some("plain".into()),
        html: Some("<b>rich</b>".into()),
        custom: vec![],
    };
    app.document()
        .set_clipboard_content(clipboard.clone())
        .unwrap();
    pick(&mut app, "Select all");
    pick(&mut app, "Paste as plain text");
    assert_eq!(field.text_content().unwrap(), "plain");
    assert_eq!(app.document().clipboard_content().unwrap(), clipboard);
    pick(&mut app, "Select all");
    pick(&mut app, "Paste");
    assert_eq!(field.text_content().unwrap(), "rich");
    pick(&mut app, "Undo");
    assert_eq!(field.text_content().unwrap(), "plain");
    pick(&mut app, "Redo");
    pick(&mut app, "Select all");
    pick(&mut app, "Delete");
    assert_eq!(field.text_content().unwrap(), "");
}

#[test]
fn readonly_password_and_empty_clipboard_restrict_actions() {
    let (mut app, field) = page("input");
    field.set_attribute("type", "password").unwrap();
    field.focus().unwrap();
    field.set_selection(0, 5).unwrap();
    app.document().set_clipboard_text("").unwrap();
    app.press_with(Modifiers::SHIFT, Key::Function(10));
    let items = entries(&app);
    for key in ["Cut", "Copy", "Paste"] {
        assert!(items.contains(&(key.into(), false)));
    }
    assert!(items.contains(&("Delete".into(), true)));
    app.press(Key::Char('c'));
    assert!(app.document().has_open_popup());
    app.press(Key::Escape);
    field.set_attribute("type", "text").unwrap();
    field.set_attribute("readonly", "").unwrap();
    field.set_selection(0, 5).unwrap();
    app.document().set_clipboard_text("keep").unwrap();
    app.press(Key::ContextMenu);
    let enabled: Vec<_> = entries(&app)
        .into_iter()
        .filter(|(_, on)| *on)
        .map(|(name, _)| name)
        .collect();
    assert_eq!(enabled, ["Copy", "Select all"]);
    app.press(Key::Char('c'));
    assert_eq!(app.document().clipboard_text().unwrap(), "hello");
}

#[test]
fn cancellation_and_non_fields_leave_the_page_in_charge() {
    let (mut app, field) = page("input");
    field
        .on("contextmenu", |event| event.prevent_default())
        .unwrap();
    app.right_click(&field);
    assert!(!app.document().has_open_popup());
    field.focus().unwrap();
    app.press(Key::ContextMenu);
    assert!(!app.document().has_open_popup());
    let other = Element::create(app.document(), "p").unwrap();
    other.set_text("ordinary text").unwrap();
    other
        .set_attribute("style", "position:absolute;top:150px")
        .unwrap();
    app.document().body().append_child(&other).unwrap();
    app.right_click(&other);
    assert!(!app.document().has_open_popup());
}

#[test]
fn dismiss_and_customize() {
    let (mut app, field) = page("textarea");
    field.focus().unwrap();
    field.set_selection(0, 5).unwrap();
    let outside = Point::new(460., 320.);
    app.press(Key::ContextMenu);
    app.wheel(Point::new(120., 80.), Point::new(0., 30.));
    assert!(!app.document().has_open_popup());
    for key in [Key::Escape, Key::Tab] {
        app.press(Key::ContextMenu);
        assert!(app.document().has_open_popup());
        app.press(key);
        assert!(!app.document().has_open_popup());
        assert_eq!(field.selection().unwrap(), Some((0, 5)));
    }
    app.press(Key::ContextMenu);
    app.wheel(outside, Point::new(0., 30.));
    assert!(!app.document().has_open_popup());
    app.press(Key::ContextMenu);
    app.document().set_window_focus(false).unwrap();
    assert!(!app.document().has_open_popup());
    app.document().set_window_focus(true).unwrap();
    let called = Rc::new(Cell::new(false));
    let seen = called.clone();
    app.document().set_field_menu(
        FieldMenu::new()
            .label(FieldMenuCommand::Copy, "Kopieren")
            .item("Inspect", move |element| {
                seen.set(element.selection().unwrap() == Some((0, 5)));
            }),
    );
    app.press(Key::ContextMenu);
    assert!(entries(&app).contains(&("Kopieren".into(), true)));
    app.press(Key::ArrowUp);
    app.press(Key::Enter);
    assert!(called.get());
    app.press(Key::ContextMenu);
    app.pointer_down(outside, MouseButton::Main, Modifiers::NONE);
    app.pointer_up(outside, MouseButton::Main, Modifiers::NONE);
    assert!(!app.document().has_open_popup());
    assert!(field
        .is_same_node(&app.document().focused_element().unwrap().unwrap())
        .unwrap());
    assert_eq!(field.selection().unwrap(), Some((0, 5)));
}

#[test]
fn disabled_clicks_do_nothing_and_write_permission_is_rechecked() {
    let (mut app, field) = page("input");
    field.focus().unwrap();
    field.set_selection(0, 0).unwrap();
    app.press(Key::ContextMenu);
    let update = app.document().accessibility_update().unwrap();
    for label in ["Cut", "Copy", "Delete", "Paste"] {
        let (_, row) = update
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some(label))
            .unwrap();
        assert!(row.is_disabled());
        let rect = row.bounds().unwrap();
        let point = Point::new(rect.x0 + 8., rect.y0 + 10.);
        app.pointer_down(point, MouseButton::Main, Modifiers::NONE);
        app.pointer_up(point, MouseButton::Main, Modifiers::NONE);
        assert!(app.document().has_open_popup());
    }
    app.press(Key::Escape);
    field.set_selection(0, 5).unwrap();
    app.press(Key::ContextMenu);
    field.set_attribute("readonly", "").unwrap();
    app.press(Key::Char('d'));
    assert_eq!(
        field.control_value().unwrap().as_deref(),
        Some("hello world")
    );
}

#[test]
fn a_page_scroll_dismisses_the_menu_without_a_wheel_event() {
    let (mut app, field) = page("input");
    app.document()
        .body()
        .set_attribute("style", "height:1200px")
        .unwrap();
    field.focus().unwrap();
    app.press(Key::ContextMenu);
    assert!(app.document().has_open_popup());
    let root = app.document().document_element();
    root.scroll_to(0., 80.).unwrap();
    app.advance_frame(16.);
    assert_eq!(root.scroll_top().unwrap(), 80.);
    assert!(!app.document().has_open_popup());
}

#[test]
fn screen_reader_follows_the_menu_then_the_field() {
    use accesskit_consumer::{NodeRef, Tree, TreeChangeHandler};
    #[derive(Default)]
    struct Reader(Vec<Role>);
    impl TreeChangeHandler for Reader {
        fn node_added(&mut self, _: &NodeRef) {}
        fn node_updated(&mut self, _: &NodeRef, _: &NodeRef) {}
        fn node_removed(&mut self, _: &NodeRef) {}
        fn focus_moved(&mut self, _: Option<&NodeRef>, new: Option<&NodeRef>) {
            self.0.push(new.unwrap().role());
        }
    }

    let (mut app, field) = page("input");
    field.focus().unwrap();
    let mut tree = Tree::new(app.document().accessibility_update().unwrap(), true);
    let mut reader = Reader::default();
    app.right_click(&field);
    tree.update_and_process_changes(app.document().accessibility_update().unwrap(), &mut reader);
    app.press(Key::ArrowDown);
    tree.update_and_process_changes(app.document().accessibility_update().unwrap(), &mut reader);
    app.press(Key::Escape);
    tree.update_and_process_changes(app.document().accessibility_update().unwrap(), &mut reader);
    assert_eq!(reader.0, [Role::Menu, Role::MenuItem, Role::TextInput]);
    assert!(!tree
        .state()
        .root()
        .children()
        .any(|child| child.role() == Role::Menu));
}

#[cfg(feature = "menu")]
#[test]
fn app_menu_replaces_the_builtin_menu() {
    use div::menu::{Menu, MenuItem};
    let (mut app, field) = page("input");
    let called = Rc::new(Cell::new(false));
    let flag = called.clone();
    field
        .set_context_menu(move || {
            let flag = flag.clone();
            Menu::new().item(MenuItem::new("&Inspect").on_select(move || flag.set(true)))
        })
        .unwrap();
    app.right_click(&field);
    app.press(Key::Char('i'));
    assert!(called.get());
    assert!(!app.document().has_open_popup());
}

#[test]
fn dark_popup_paints_inside_the_viewport() {
    let (mut app, field) = page("input");
    app.document()
        .document_element()
        .set_attribute("style", "color-scheme:dark")
        .unwrap();
    field
        .set_attribute(
            "style",
            "position:absolute;bottom:2px;right:2px;width:40px;height:22px",
        )
        .unwrap();
    app.right_click(&field);
    app.advance_frame(16.);
    let tree = app.document().accessibility_update().unwrap();
    let rect = tree
        .nodes
        .iter()
        .find(|(_, node)| node.role() == Role::Menu)
        .unwrap()
        .1
        .bounds()
        .unwrap();
    assert!(rect.x0 >= 0. && rect.y0 >= 0. && rect.x1 <= 480. && rect.y1 <= 340.);
    let bitmap = app.document().render_to_bitmap().unwrap();
    let offset = (rect.y0 as usize + 12) * bitmap.stride() + (rect.x0 as usize + 6) * 4;
    assert_eq!(&bitmap.pixels()[offset..offset + 3], &[0x2b; 3]);
}
