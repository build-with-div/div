//! Text properties through public tags and native control operations.

use div::prelude::*;
use div::testing::TestApp;
use div_components::primitives::{CommandOptions, CommandState, SelectOptions, SelectState};
use div_components::*;

fn app(view: impl FnOnce() -> ViewNode + 'static) -> TestApp {
    TestApp::new(LogicalSize::new(640.0, 480.0))
        .style_preset(PRESET)
        .mount(view)
}

#[test]
fn defaults_follow_saved_data_without_overwriting_edits() {
    let saved = create_signal("Ada".to_owned());
    let hint = create_signal("First");
    let app = app(move || {
        view! {
            <form id="profile">
                <Input id="name" placeholder=hint default_value=saved />
                <Textarea id="bio" placeholder={move || hint.get()} default_value={move || saved.get()} />
            </form>
        }
    });
    let fields = [app.by_id("name"), app.by_id("bio")];
    for field in &fields {
        assert_eq!(field.control_value().unwrap().as_deref(), Some("Ada"));
        assert_eq!(
            field.get_attribute("placeholder").unwrap().as_deref(),
            Some("First")
        );
    }
    saved.set("Grace".into());
    for field in &fields {
        assert_eq!(field.control_value().unwrap().as_deref(), Some("Grace"));
        field.set_control_value("draft").unwrap();
    }
    hint.set("Next");
    saved.set("Chen".into());
    for field in &fields {
        assert_eq!(field.control_value().unwrap().as_deref(), Some("draft"));
        assert_eq!(field.default_value().unwrap(), "Chen");
        assert_eq!(
            field.get_attribute("placeholder").unwrap().as_deref(),
            Some("Next")
        );
    }
    app.by_id("profile").reset().unwrap();
    for field in &fields {
        assert_eq!(field.control_value().unwrap().as_deref(), Some("Chen"));
    }
}

#[test]
fn a_writable_value_follows_typing_and_preserves_the_caret() {
    let text = create_signal(String::from("ac"));
    let mut app = app(move || {
        view! {
            <Input id="name" value=text default_value="initial" />
            <Textarea id="bio" value=text />
        }
    });
    let input = app.by_id("name");
    let area = app.by_id("bio");
    assert_eq!(input.default_value().unwrap(), "initial");
    assert_eq!(input.control_value().unwrap().as_deref(), Some("ac"));
    app.click(&input);
    input.set_selection(1, 1).unwrap();
    app.type_text("b");
    assert_eq!(text.get(), "abc");
    assert_eq!(input.selection().unwrap(), Some((2, 2)));
    assert_eq!(area.control_value().unwrap().as_deref(), Some("abc"));
    app.click(&area);
    area.set_selection(0, 3).unwrap();
    app.type_text("new");
    assert_eq!(text.get(), "new");
    assert_eq!(input.control_value().unwrap().as_deref(), Some("new"));
    text.set("updated".into());
    assert_eq!(area.control_value().unwrap().as_deref(), Some("updated"));
    assert_eq!(input.default_value().unwrap(), "initial");
}

#[test]
fn resetting_a_bound_field_publishes_the_latest_default() {
    let saved = create_signal("start");
    let live = create_signal(String::from("start"));
    let app = app(move || {
        view! {
            <form id="form">
                <Input id="name" default_value=saved value=live />
            </form>
        }
    });
    saved.set("next");
    let field = app.by_id("name");
    assert_eq!(field.control_value().unwrap().as_deref(), Some("start"));
    app.by_id("form").reset().unwrap();
    assert_eq!(live.get(), "next");
    assert_eq!(field.control_value().unwrap().as_deref(), Some("next"));
    saved.set("later");
    assert_eq!(field.default_value().unwrap(), "later");
    assert_eq!(field.control_value().unwrap().as_deref(), Some("next"));
    assert_eq!(live.get(), "next");
}

#[test]
fn a_closure_is_a_one_way_value() {
    let source = create_signal(String::from("initial"));
    let mut app = app(move || {
        view! {
            <Textarea id="bio" value={move || source.get()} />
        }
    });
    let field = app.by_id("bio");
    app.click(&field);
    field.set_selection(0, 7).unwrap();
    app.type_text("draft");
    assert_eq!(source.get(), "initial");
    assert_eq!(field.control_value().unwrap().as_deref(), Some("draft"));
    source.set("revised".into());
    assert_eq!(field.control_value().unwrap().as_deref(), Some("revised"));
}

#[test]
fn menu_defaults_seed_the_choice_once() {
    let initial = create_signal("top");
    let item = create_node_ref();
    let _app = app(move || {
        view! {
            <DropdownMenu>
                <DropdownMenuTrigger><Button>"Open"</Button></DropdownMenuTrigger>
                <DropdownMenuContent>
                    <DropdownMenuRadioGroup default_value={move || initial.get()}>
                        <DropdownMenuRadioItem value="top" ref={item}>"Top"</DropdownMenuRadioItem>
                        <DropdownMenuRadioItem value="bottom">"Bottom"</DropdownMenuRadioItem>
                    </DropdownMenuRadioGroup>
                </DropdownMenuContent>
            </DropdownMenu>
        }
    });
    let top = item.get().unwrap();
    initial.set("bottom");
    assert_eq!(
        top.get_attribute("aria-checked").unwrap().as_deref(),
        Some("true")
    );
}

#[test]
fn owned_borrowed_optional_and_computed_text() {
    let count = create_signal(1);
    let app = app(move || {
        let hint = String::from("Name");
        let label = create_memo(move || format!("Line {}", count.get()));
        view! {
            <Input id="one" placeholder={&hint} default_value={String::from("Ada")} />
            <Input id="two" placeholder={None} default_value={Some("Grace")} />
            <Input id="three" value={move || format!("Page {}", count.get())} placeholder=label />
            <Textarea id="four" value=label placeholder="Lines" />
        }
    });
    assert_eq!(
        app.by_id("one")
            .get_attribute("placeholder")
            .unwrap()
            .as_deref(),
        Some("Name")
    );
    assert_eq!(app.by_id("one").default_value().unwrap(), "Ada");
    assert_eq!(app.by_id("two").get_attribute("placeholder").unwrap(), None);
    assert_eq!(app.by_id("two").default_value().unwrap(), "Grace");
    count.set(2);
    assert_eq!(
        app.by_id("three").control_value().unwrap().as_deref(),
        Some("Page 2")
    );
    assert_eq!(
        app.by_id("three")
            .get_attribute("placeholder")
            .unwrap()
            .as_deref(),
        Some("Line 2")
    );
    assert_eq!(
        app.by_id("four").control_value().unwrap().as_deref(),
        Some("Line 2")
    );
}

#[test]
fn choice_placeholders_follow_text_only_while_empty() {
    let hint = create_signal("Choose");
    let selection = create_signal(None);
    let mut app = app(move || {
        let select = SelectState::new(SelectOptions {
            value: Some(selection),
            on_value_change: Some(std::rc::Rc::new(move |next| selection.set(next))),
            ..Default::default()
        });
        view! {
            <Select state={select}>
                <SelectTrigger><SelectValue placeholder=hint /></SelectTrigger>
                <SelectContent><SelectItem value="b">"Blue"</SelectItem></SelectContent>
            </Select>
            <Combobox><ComboboxTrigger placeholder={move || format!("{} city", hint.get())} /></Combobox>
        }
    });
    app.find_by_text("Choose");
    selection.set(Some("b".into()));
    hint.set("Pick");
    app.find_by_text("Pick city");
    assert!(app.find_text("Pick").is_none());
    selection.set(None);
    app.find_by_text("Pick");
}

#[test]
fn a_select_placeholder_can_capture_its_state_without_keeping_it_alive() {
    use std::rc::Rc;

    let marker = Rc::new(());
    let held = marker.clone();
    let app = app(move || {
        let state = SelectState::new(SelectOptions::default());
        let source = state.clone();
        view! {
            <Select state={state}>
                <SelectTrigger>
                    <SelectValue placeholder={move || {
                        let _ = &held;
                        if source.is_open() { "Choose" } else { "Open" }
                    }} />
                </SelectTrigger>
            </Select>
        }
    });
    assert!(app.find_text("Open").is_some());
    drop(app);
    assert_eq!(Rc::strong_count(&marker), 1);
}

#[test]
fn command_search_and_hint_follow_their_sources() {
    let hint = create_signal(String::from("Search"));
    let search = create_signal(String::from("a"));
    let mut app = app(move || {
        let command = CommandState::new(CommandOptions::default());
        let shown = command.clone();
        view! {
            <Command state={command}>
                <CommandInput placeholder=hint value=search />
                <CommandList><CommandItem value="abc">"abc"</CommandItem></CommandList>
            </Command>
            <span id="query">{shown.search()}</span>
        }
    });
    let field = app.document().elements_of_kind(ElementTag::Input).unwrap()[0].clone();
    assert_eq!(field.control_value().unwrap().as_deref(), Some("a"));
    hint.set("Filter".into());
    search.set("ab".into());
    assert_eq!(
        field.get_attribute("placeholder").unwrap().as_deref(),
        Some("Filter")
    );
    assert_eq!(app.by_id("query").text_content().unwrap(), "ab");
    app.click(&field);
    app.press(Key::End);
    app.type_text("c");
    assert_eq!(search.get(), "abc");
}
