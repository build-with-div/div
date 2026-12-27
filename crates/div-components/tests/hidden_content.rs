//! Content that a component keeps while it does not show it goes on changing:
//! a `Show`, `For` or `DynChild` directly inside it follows its signals, and
//! everything is in its written order when it shows again.

use div::prelude::*;
use div::Node;
use div_components::primitives::{
    CollapsibleOptions, CollapsibleState, CommandOptions, CommandState, DialogOptions, DialogState,
    HoverCardOptions, HoverCardState, MenuOptions, MenuState, PopoverOptions, PopoverState,
    TabsOptions, TabsState, TooltipOptions, TooltipState,
};
use div_components::*;

/// Two tabs, `a` and `b`, with `content` in the second.
fn tabs(selected: &str, content: impl FnOnce() -> Vec<ViewNode>) -> (Document, TabsState) {
    let document = Document::new(400, 300).unwrap();
    document.set_style_preset(div_components::PRESET).unwrap();
    let state = with_document(&document, || {
        let state = TabsState::new(TabsOptions {
            default_value: Some(selected.to_owned()),
            ..TabsOptions::default()
        });
        let content = content();
        mount_view(
            &document.body(),
            view! {
                <Tabs state={state.clone()}>
                    <TabsContent value={"a"}>"First"</TabsContent>
                    <TabsContent value={"b"}>{content}</TabsContent>
                </Tabs>
            },
        );
        state
    });
    document.update_all().unwrap();
    (document, state)
}

/// The tab panel that shows.
fn panel(document: &Document) -> Element {
    let root = document.body().first_child().unwrap().unwrap();
    let mut next = root.first_child().unwrap();
    while let Some(panel) = next {
        if panel.get_attribute("hidden").unwrap().is_none() {
            return panel;
        }
        next = panel.next_sibling().unwrap();
    }
    panic!("no tab is selected");
}

fn text(document: &Document) -> String {
    panel(document).text_content().unwrap()
}

/// Each element of the panel with its place on the page: they show in order.
fn tops(document: &Document) -> Vec<f32> {
    document.update_all().unwrap();
    let mut tops = Vec::new();
    for node in panel(document).child_nodes().unwrap() {
        if let Node::Element(element) = node {
            tops.push(element.bounding_rect().unwrap().unwrap().y);
        }
    }
    tops
}

#[test]
fn a_show_that_flips_in_a_hidden_tab_shows_its_new_branch() {
    let loading = create_signal(true);
    let (document, state) = tabs("b", || {
        vec![
            Show(
                move || loading.get(),
                || view! { <p>"Loaded. "</p> },
                || view! { <p>"Loading. "</p> },
            ),
            view! { <p>"Footer"</p> },
        ]
    });
    assert_eq!(text(&document), "Loading. Footer");
    for (now, shown) in [(false, "Loaded. Footer"), (true, "Loading. Footer")] {
        state.select("a");
        assert_eq!(text(&document), "First");
        loading.set(now);
        state.select("b");
        assert_eq!(text(&document), shown);
        let tops = tops(&document);
        assert!(tops.len() == 2 && tops[0] < tops[1], "{tops:?}");
    }
}

#[test]
fn a_dyn_child_that_changes_in_a_tab_that_starts_hidden_shows_its_last_view() {
    let count = create_signal(0);
    let (document, state) = tabs("a", || {
        vec![
            "Count: ".into_view(),
            DynChild(move || view! { <b>{count.get()}</b> }),
            "!".into_view(),
        ]
    });
    count.set(1);
    count.set(2);
    state.select("b");
    assert_eq!(text(&document), "Count: 2!");
    count.set(3);
    assert_eq!(text(&document), "Count: 3!");
}

#[test]
fn rows_keep_their_order_when_their_tab_comes_back() {
    let rows = create_signal(vec![1, 2]);
    let (document, state) = tabs("b", || {
        vec![
            For(
                move || rows.get(),
                |row| *row,
                |row| view! { <p>{format!("{row} ")}</p> },
            ),
            view! { <p>"end"</p> },
        ]
    });
    state.select("a");
    state.select("b");
    rows.set(vec![1, 2, 3]);
    assert_eq!(text(&document), "1 2 3 end");
    state.select("a");
    rows.set(vec![0, 3, 1, 4]);
    state.select("b");
    assert_eq!(text(&document), "0 3 1 4 end");
    rows.set(vec![0, 3, 1, 4, 5]);
    assert_eq!(text(&document), "0 3 1 4 5 end");
    let tops = tops(&document);
    assert!(tops.len() == 6 && tops.is_sorted(), "{tops:?}");
}

#[test]
fn text_and_elements_of_a_tab_keep_their_order() {
    for selected in ["a", "b"] {
        let (document, state) = tabs(selected, || {
            vec![
                "Press ".into_view(),
                view! { <kbd>"Enter"</kbd> },
                " to save".into_view(),
            ]
        });
        for _ in 0..2 {
            state.select("b");
            assert_eq!(text(&document), "Press Enter to save");
            state.select("a");
        }
    }
}

/// A field that has the focus when its tab is left, and removes what is
/// beside it in its `blur` listener.
#[test]
fn a_tab_can_be_left_while_its_field_reacts() {
    let hint = create_signal(true);
    let draft = create_signal(String::new());
    let (document, state) = tabs("b", || {
        vec![
            view! { <input on:blur={move |_| {
                draft.set("saved".to_owned());
                hint.set(false);
            }} /> },
            Show(
                move || hint.get(),
                || ViewNode::Empty,
                || view! { <p>"Hint"</p> },
            ),
            view! { <p>"Footer"</p> },
        ]
    });
    let field = panel(&document).first_child().unwrap().unwrap();
    field.focus().unwrap();
    state.select("a");
    assert_eq!(draft.get(), "saved");
    assert!(document.focused_element().unwrap().is_none());
    state.select("b");
    assert_eq!(text(&document), "Footer");
}

/// Opens (`true`) or closes a component.
type SetOpen = Box<dyn Fn(bool)>;

/// Text, a branch, rows and an element, as an app writes them in a component.
fn changing(loading: Signal<bool>, rows: Signal<Vec<u32>>) -> Vec<ViewNode> {
    vec![
        "Rows: ".into_view(),
        Show(
            move || loading.get(),
            || view! { <p>"loaded "</p> },
            || view! { <p>"loading "</p> },
        ),
        For(
            move || rows.get(),
            |row| *row,
            |row| view! { <p>{format!("{row} ")}</p> },
        ),
        view! { <b id="end">"end"</b> },
    ]
}

/// Open the component, change its content while it is closed, and open it again.
fn follows_while_closed(name: &str, view: impl FnOnce(Vec<ViewNode>) -> (ViewNode, SetOpen)) {
    let document = Document::new(600, 400).unwrap();
    document.set_style_preset(div_components::PRESET).unwrap();
    let loading = create_signal(true);
    let rows = create_signal(vec![1, 2]);
    let set_open = with_document(&document, || {
        let (view, set_open) = view(changing(loading, rows));
        mount_view(&document.body(), view);
        set_open
    });
    let time = std::cell::Cell::new(0.0);
    let show = |open: bool| {
        with_document(&document, || set_open(open));
        for _ in 0..10 {
            time.set(time.get() + 50.0);
            document.begin_frame(time.get()).unwrap();
        }
    };
    let shown = || {
        let end = document.element_by_id("end").unwrap().expect(name);
        assert!(end.bounding_rect().unwrap().is_some(), "{name} is open");
        end.parent().unwrap().unwrap().text_content().unwrap()
    };
    let closed = || match document.element_by_id("end").unwrap() {
        Some(end) => end.bounding_rect().unwrap().is_none(),
        None => true,
    };
    show(true);
    assert!(
        shown().contains("Rows: loading 1 2 end"),
        "{name}: {}",
        shown()
    );
    show(false);
    assert!(closed(), "{name} is closed");
    loading.set(false);
    rows.set(vec![2, 3]);
    show(true);
    assert!(
        shown().contains("Rows: loaded 2 3 end"),
        "{name}: {}",
        shown()
    );
    rows.set(vec![2, 3, 4]);
    assert!(
        shown().contains("Rows: loaded 2 3 4 end"),
        "{name}: {}",
        shown()
    );
}

#[test]
fn closed_components_follow_their_signals() {
    follows_while_closed("Collapsible", |content| {
        let state = CollapsibleState::new(CollapsibleOptions::default());
        let held = state.clone();
        let view = view! {
            <Collapsible state={held}><CollapsibleContent>{content}</CollapsibleContent></Collapsible>
        };
        (view, Box::new(move |open| state.set_open(open)))
    });
    follows_while_closed("Dialog", |content| {
        let state = DialogState::new(DialogOptions::default());
        let held = state.clone();
        let view = view! {
            <Dialog state={held}><DialogContent>{content}</DialogContent></Dialog>
        };
        (view, Box::new(move |open| state.set_open(open)))
    });
    follows_while_closed("Sheet", |content| {
        let state = DialogState::new(DialogOptions::default());
        let held = state.clone();
        let view = view! {
            <Sheet state={held}><SheetContent>{content}</SheetContent></Sheet>
        };
        (view, Box::new(move |open| state.set_open(open)))
    });
    follows_while_closed("Popover", |content| {
        let state = PopoverState::new(PopoverOptions::default());
        let held = state.clone();
        let view = view! {
            <Popover state={held}>
                <PopoverTrigger>"Open"</PopoverTrigger>
                <PopoverContent>{content}</PopoverContent>
            </Popover>
        };
        (view, Box::new(move |open| state.set_open(open)))
    });
    follows_while_closed("HoverCard", |content| {
        let state = HoverCardState::new(HoverCardOptions::default());
        let held = state.clone();
        let view = view! {
            <HoverCard state={held}>
                <HoverCardTrigger><a href="#">"Open"</a></HoverCardTrigger>
                <HoverCardContent>{content}</HoverCardContent>
            </HoverCard>
        };
        (view, Box::new(move |open| state.set_open(open)))
    });
    follows_while_closed("Tooltip", |content| {
        let state = TooltipState::new(TooltipOptions::default());
        let held = state.clone();
        let view = view! {
            <Tooltip state={held}>
                <TooltipTrigger><button>"Open"</button></TooltipTrigger>
                <TooltipContent>{content}</TooltipContent>
            </Tooltip>
        };
        (view, Box::new(move |open| state.set_open(open)))
    });
    follows_while_closed("DropdownMenu", |content| {
        let state = MenuState::new(MenuOptions::default());
        let held = state.clone();
        let view = view! {
            <DropdownMenu state={held}>
                <DropdownMenuTrigger>"Open"</DropdownMenuTrigger>
                <DropdownMenuContent>{content}</DropdownMenuContent>
            </DropdownMenu>
        };
        (view, Box::new(move |open| state.set_open(open)))
    });
}

/// The values of a command's items, in their order on the page.
fn values(document: &Document) -> Vec<String> {
    fn collect(element: &Element, values: &mut Vec<String>) {
        values.extend(element.get_attribute("data-value").unwrap());
        let mut next = element.first_child().unwrap();
        while let Some(child) = next {
            collect(&child, values);
            next = child.next_sibling().unwrap();
        }
    }
    let mut values = Vec::new();
    collect(&document.body(), &mut values);
    values
}

/// A search sorts the items it leaves and hides the others. Items that come
/// from a `For` keep their place for the ones it adds later.
#[test]
fn items_of_a_command_stay_in_order_after_a_search() {
    let document = Document::new(400, 300).unwrap();
    let names = create_signal(vec!["Alpha", "Beta", "Bat"]);
    let state = with_document(&document, || {
        let state = CommandState::new(CommandOptions::default());
        let held = state.clone();
        mount_view(
            &document.body(),
            view! {
                <Command state={held}>
                    <CommandList>
                        <CommandGroup heading={"Names"}>
                            {For(
                                move || names.get(),
                                |name| *name,
                                |name| view! { <CommandItem value={name}>{name}</CommandItem> },
                            )}
                            <CommandItem value={"Last"}>"Last"</CommandItem>
                        </CommandGroup>
                    </CommandList>
                </Command>
            },
        );
        state
    });
    let frames = |from: f64| {
        document.begin_frame(from).unwrap();
        document.begin_frame(from + 16.0).unwrap();
    };
    frames(16.0);
    assert_eq!(values(&document), ["Alpha", "Beta", "Bat", "Last"]);
    with_document(&document, || state.set_search("bat"));
    frames(48.0);
    assert_eq!(values(&document)[0], "Bat");
    with_document(&document, || state.set_search(""));
    frames(80.0);
    assert_eq!(values(&document), ["Alpha", "Beta", "Bat", "Last"]);
    names.set(vec!["Alpha", "Beta", "Bat", "Gamma"]);
    frames(112.0);
    assert_eq!(values(&document), ["Alpha", "Beta", "Bat", "Gamma", "Last"]);
}
