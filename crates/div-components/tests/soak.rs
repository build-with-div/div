//! Components that open and close for weeks: every signal, effect, scope and
//! element of an opening goes when it closes.

use div::prelude::*;
use div::runtime::live_counts;
use div::{Modifiers, MouseButton, MouseEventType};
use div_components::primitives::{
    MenuOptions, MenuState, PopoverOptions, PopoverState, SelectOptions, SelectState,
    TooltipOptions, TooltipState,
};
use div_components::*;

fn page(build: impl FnOnce() -> ViewNode) -> Document {
    let document = Document::new(800, 600).unwrap();
    document.set_style_preset(PRESET).unwrap();
    with_document(&document, || {
        create_scope(|| {
            let view = build();
            mount_view(&document.body(), view);
        });
    });
    settle(&document);
    document
}

fn settle(document: &Document) {
    document.update_all().unwrap();
    // Longer than every transition and animation of shadcn's.
    for _ in 0..4 {
        document.advance_time_by(250.0).unwrap();
        document.update_all().unwrap();
    }
}

fn find(element: &Element, slot: &str) -> Option<Element> {
    if element.get_attribute("data-slot").unwrap().as_deref() == Some(slot) {
        return Some(element.clone());
    }
    let mut child = element.first_child().unwrap();
    while let Some(element) = child {
        if let Some(found) = find(&element, slot) {
            return Some(found);
        }
        child = element.next_sibling().unwrap();
    }
    None
}

fn elements(element: &Element) -> usize {
    let mut count = 1;
    let mut child = element.first_child().unwrap();
    while let Some(element) = child {
        count += elements(&element);
        child = element.next_sibling().unwrap();
    }
    count
}

fn click(document: &Document, slot: &str) {
    let element = find(&document.body(), slot).unwrap_or_else(|| panic!("no {slot}"));
    let rect = element.bounding_rect().unwrap().expect("a box");
    let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    for kind in [
        MouseEventType::Move,
        MouseEventType::Down,
        MouseEventType::Up,
    ] {
        document
            .dispatch_mouse_event(kind, x, y, MouseButton::Main, Modifiers::NONE)
            .unwrap();
    }
    settle(document);
}

#[test]
fn a_dialog_that_opens_and_closes_leaves_nothing() {
    let document = page(|| {
        view! {
            <Dialog>
                <DialogTrigger variant={ButtonVariant::Outline}>"Open"</DialogTrigger>
                <DialogContent>
                    <DialogTitle>"Edit profile"</DialogTitle>
                    <DialogDescription>"Make changes here."</DialogDescription>
                    <Input input_type={"text"} />
                </DialogContent>
            </Dialog>
        }
    });
    let sizes = |document: &Document| (live_counts(), elements(&document.body()));
    let mut closed = None;
    for round in 0..40 {
        click(&document, "dialog-trigger");
        assert!(find(&document.body(), "dialog-title").is_some());
        click(&document, "dialog-close");
        let now = sizes(&document);
        // The first opening makes what the dialog keeps.
        match closed {
            Some(first) if round > 1 => assert_eq!(now, first, "round {round}"),
            _ => closed = Some(now),
        }
    }
}

#[test]
fn toasts_leave_nothing() {
    let toasts = Toasts::new();
    let shown = toasts.clone();
    let document = page(move || view! { <Toaster toasts={shown} /> });
    let mut time = 10_000.0;
    let mut before = None;
    for round in 0..40 {
        with_document(&document, || {
            toasts.toast("Event has been created.");
        });
        // A toast shows for four seconds and then slides out.
        for _ in 0..30 {
            time += 250.0;
            document.begin_frame(time).unwrap();
        }
        let now = (live_counts(), elements(&document.body()));
        match before {
            Some(first) if round > 1 => assert_eq!(now, first, "round {round}"),
            _ => before = Some(now),
        }
    }
}

/// Open and close `build`'s component through its state, with a function that
/// sets whether it is open and says whether it is then. What the first
/// openings make and the component keeps is made once.
fn opens_and_closes(name: &str, build: impl FnOnce() -> (ViewNode, Box<dyn Fn(bool) -> bool>)) {
    let set_open = std::rc::Rc::new(std::cell::OnceCell::new());
    let give = set_open.clone();
    let document = page(move || {
        let (view, set) = build();
        let _ = give.set(set);
        view
    });
    let set_open = set_open.get().unwrap();
    let sizes = || (live_counts(), elements(&document.body()));
    let mut closed = None;
    for round in 0..40 {
        assert!(with_document(&document, || set_open(true)), "{name} opens");
        settle(&document);
        assert!(
            !with_document(&document, || set_open(false)),
            "{name} closes"
        );
        settle(&document);
        match closed {
            Some(first) if round > 2 => assert_eq!(sizes(), first, "{name}, round {round}"),
            _ => closed = Some(sizes()),
        }
    }
}

#[test]
fn overlays_that_open_and_close_leave_nothing() {
    opens_and_closes("Popover", || {
        let state = PopoverState::new(PopoverOptions::default());
        let held = state.clone();
        let view = view! {
            <Popover state={held}>
                <PopoverTrigger>"Open"</PopoverTrigger>
                <PopoverContent><button on:click={|_| ()}>"Inside"</button></PopoverContent>
            </Popover>
        };
        (
            view,
            Box::new(move |open| {
                state.set_open(open);
                state.is_open()
            }),
        )
    });
    opens_and_closes("Tooltip", || {
        let state = TooltipState::new(TooltipOptions::default());
        let held = state.clone();
        let view = view! {
            <Tooltip state={held}>
                <TooltipTrigger><button>"Open"</button></TooltipTrigger>
                <TooltipContent>"Text"</TooltipContent>
            </Tooltip>
        };
        (
            view,
            Box::new(move |open| {
                state.set_open(open);
                state.is_open()
            }),
        )
    });
    opens_and_closes("DropdownMenu", || {
        let state = MenuState::new(MenuOptions::default());
        let held = state.clone();
        let view = view! {
            <DropdownMenu state={held}>
                <DropdownMenuTrigger>"Open"</DropdownMenuTrigger>
                <DropdownMenuContent>
                    <DropdownMenuItem>"Profile"</DropdownMenuItem>
                    <DropdownMenuItem>"Settings"</DropdownMenuItem>
                </DropdownMenuContent>
            </DropdownMenu>
        };
        (
            view,
            Box::new(move |open| {
                state.set_open(open);
                state.is_open()
            }),
        )
    });
    opens_and_closes("Select", || {
        let state = SelectState::new(SelectOptions::default());
        let held = state.clone();
        let view = view! {
            <Select state={held}>
                <SelectTrigger><SelectValue placeholder={"Theme"} /></SelectTrigger>
                <SelectContent>
                    <SelectItem value={"light"}>"Light"</SelectItem>
                    <SelectItem value={"dark"}>"Dark"</SelectItem>
                </SelectContent>
            </Select>
        };
        (
            view,
            Box::new(move |open| {
                state.set_open(open);
                state.is_open()
            }),
        )
    });
}
