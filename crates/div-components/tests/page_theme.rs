//! Components follow the page's theme: the class `dark` or a changed custom
//! property restyles what is mounted, and nothing is built again.

use std::cell::Cell;
use std::rc::Rc;

use div::prelude::*;
use div::typed_style::StyleColor;
use div::{stylesheet, Modifiers, MouseButton, MouseEventType};
use div_components::primitives::{
    CheckboxOptions, CheckboxState, CheckedState, SwitchOptions, SwitchState, TabsOptions,
    TabsState,
};
use div_components::*;

/// A document with `build`'s view, in a scope that lives as long as the test.
fn page(preset: bool, build: impl FnOnce() -> ViewNode) -> Document {
    let document = Document::new(800, 600).unwrap();
    if preset {
        document.set_style_preset(PRESET).unwrap();
    }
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

fn set_dark(document: &Document, dark: bool) {
    let root = document.document_element();
    if dark {
        root.add_class("dark").unwrap();
    } else {
        root.remove_class("dark").unwrap();
    }
    settle(document);
}

fn find(root: &Element, slot: &str) -> Option<Element> {
    if root.get_attribute("data-slot").unwrap().as_deref() == Some(slot) {
        return Some(root.clone());
    }
    let mut child = root.first_child().unwrap();
    while let Some(node) = child {
        if let Some(found) = find(&node, slot) {
            return Some(found);
        }
        child = node.next_sibling().unwrap();
    }
    None
}

fn by_slot(document: &Document, slot: &str) -> Element {
    find(&document.body(), slot).unwrap_or_else(|| panic!("no {slot}"))
}

fn click(document: &Document, element: &Element) {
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

/// The background, text and top border color.
fn colors(element: &Element) -> (Color, Color, StyleColor) {
    let style = element.computed_style().unwrap();
    (style.background_color, style.color, style.border_top_color)
}

fn expected([background, text, border]: [Token; 3]) -> (Color, Color, StyleColor) {
    (
        background.color(),
        text.color(),
        StyleColor::Resolved(border.color()),
    )
}

/// A card with controls that hold state no signal of the page's has: a typed
/// text, a checkbox and a switch.
fn settings(built: Rc<Cell<u32>>) -> ViewNode {
    built.set(built.get() + 1);
    let checkbox = CheckboxState::new(CheckboxOptions::default());
    let switch = SwitchState::new(SwitchOptions::default());
    view! {
        <Card css={&[]}>
            <CardContent>
                <Input input_type={"text"} />
                <Checkbox state={checkbox} />
                <Switch state={switch} />
                <Button>"Save"</Button>
            </CardContent>
        </Card>
    }
}

#[test]
fn the_class_dark_restyles_mounted_components_and_keeps_their_state() {
    for preset in [true, false] {
        let built = Rc::new(Cell::new(0));
        let document = page(preset, {
            let built = built.clone();
            move || settings(built)
        });
        let slots = [
            "card",
            "input",
            "checkbox",
            "switch",
            "switch-thumb",
            "button",
        ];
        let before = slots.map(|slot| by_slot(&document, slot));
        let [card, input, checkbox, switch, thumb, button] = &before;
        input.set_control_value("half typed").unwrap();
        click(&document, checkbox);
        click(&document, switch);
        // Off the button, and off the switch.
        document
            .dispatch_mouse_event(
                MouseEventType::Move,
                790.0,
                590.0,
                MouseButton::Main,
                Modifiers::NONE,
            )
            .unwrap();
        for (dark, theme) in [
            (false, Theme::LIGHT),
            (true, Theme::DARK),
            (false, Theme::LIGHT),
        ] {
            set_dark(&document, dark);
            assert_eq!(
                colors(card),
                expected([theme.card, theme.card_foreground, theme.border]),
            );
            let primary = theme.primary.color();
            let background = |element: &Element| colors(element).0;
            assert_eq!(background(button), primary);
            assert_eq!(colors(button).1, theme.primary_foreground.color());
            assert_eq!(background(checkbox), primary, "checked");
            assert_eq!(background(switch), primary, "on");
            let knob = if dark {
                theme.primary_foreground
            } else {
                theme.background
            };
            assert_eq!(background(thumb), knob.color());
            assert_eq!(colors(input).2, StyleColor::Resolved(theme.input.color()));
            assert_eq!(background(input).a > 0.0, dark, "dark:bg-input/30");
            // `rounded-xl`: calc(var(--radius) * 1.4), and `rounded-md`.
            let radius =
                |element: &Element| element.computed_style().unwrap().border_top_left_radius;
            assert_eq!(radius(card), (14.0, 14.0));
            assert_eq!(radius(button), (8.0, 8.0));
        }
        for (slot, element) in slots.iter().zip(&before) {
            assert!(
                by_slot(&document, slot).is_same_node(element).unwrap(),
                "{slot}"
            );
        }
        assert_eq!(built.get(), 1);
        assert_eq!(
            input.control_value().unwrap().as_deref(),
            Some("half typed")
        );
        for (element, state) in [(checkbox, "checked"), (switch, "checked")] {
            assert_eq!(
                element.get_attribute("data-state").unwrap().as_deref(),
                Some(state)
            );
        }
    }
}

#[test]
fn an_open_dialog_follows_the_class_and_stays_open() {
    let built = Rc::new(Cell::new(0));
    let document = page(true, {
        let built = built.clone();
        move || {
            built.set(built.get() + 1);
            view! {
                <Dialog>
                    <DialogTrigger variant={ButtonVariant::Outline}>"Open"</DialogTrigger>
                    <DialogContent>
                        <DialogHeader>
                            <DialogTitle>"Edit profile"</DialogTitle>
                            <DialogDescription>"Make changes here."</DialogDescription>
                        </DialogHeader>
                        <Input input_type={"text"} />
                    </DialogContent>
                </Dialog>
            }
        }
    });
    click(&document, &by_slot(&document, "dialog-trigger"));
    let content = by_slot(&document, "dialog-content");
    let input = by_slot(&document, "input");
    input.set_control_value("Ada").unwrap();
    let text = |slot| colors(&by_slot(&document, slot)).1;
    for (dark, theme) in [
        (false, Theme::LIGHT),
        (true, Theme::DARK),
        (false, Theme::LIGHT),
    ] {
        set_dark(&document, dark);
        assert_eq!(
            colors(&content),
            expected([theme.background, theme.foreground, theme.border]),
        );
        assert_eq!(text("dialog-title"), theme.foreground.color());
        assert_eq!(text("dialog-description"), theme.muted_foreground.color());
        assert_eq!(
            content.get_attribute("data-state").unwrap().as_deref(),
            Some("open")
        );
        assert!(content.bounding_rect().unwrap().unwrap().width > 300.0);
        assert!(by_slot(&document, "dialog-content")
            .is_same_node(&content)
            .unwrap());
    }
    assert_eq!(input.control_value().unwrap().as_deref(), Some("Ada"));
    assert_eq!(built.get(), 1);
}

#[test]
fn a_changed_token_restyles_mounted_components() {
    let document = page(true, || view! { <Button>"Save"</Button> });
    let button = by_slot(&document, "button");
    let root = document.document_element();
    root.set_custom_properties([("--primary", "rgb(37, 99, 235)"), ("--radius", "20px")])
        .unwrap();
    settle(&document);
    let style = button.computed_style().unwrap();
    assert_eq!(style.background_color, Color::from_rgba8(37, 99, 235, 255));
    assert_eq!(style.border_top_left_radius, (16.0, 16.0));

    // A whole theme at once.
    let theme = Theme {
        primary: Token("rgb(1, 2, 3)"),
        radius: 5.0,
        ..Theme::LIGHT
    };
    root.apply_style(&theme.custom_properties()).unwrap();
    settle(&document);
    let style = button.computed_style().unwrap();
    assert_eq!(style.background_color, Color::from_rgba8(1, 2, 3, 255));
    assert_eq!(style.border_top_left_radius, (4.0, 4.0));
}

stylesheet!(brand { :root { --primary: rgb(37, 99, 235) } });

/// A page without [`PRESET`] gets the tokens' defaults, and its own sheet
/// outranks them although it was adopted first.
#[test]
fn a_pages_own_sheet_outranks_the_default_tokens() {
    let document = Document::new(800, 600).unwrap();
    document.adopt_stylesheet(&brand::SHEET).unwrap();
    with_document(&document, || {
        mount_view(&document.body(), view! { <Button>"Save"</Button> });
    });
    settle(&document);
    let button = by_slot(&document, "button");
    assert_eq!(colors(&button).0, Color::from_rgba8(37, 99, 235, 255));
    assert_eq!(colors(&button).1, Theme::LIGHT.primary_foreground.color());
}

/// `:is(.dark *)`: the class on any ancestor, and not on the element itself.
#[test]
fn a_dark_part_of_a_light_page_is_dark() {
    let document = page(true, || {
        view! {
            <div>
                <div class="dark"><Button variant={ButtonVariant::Outline}>"Dark"</Button></div>
                <Badge variant={BadgeVariant::Destructive}>"Light"</Badge>
            </div>
        }
    });
    let button = by_slot(&document, "button");
    let theme = Theme::DARK;
    assert_eq!(colors(&button).1, theme.foreground.color());
    assert_eq!(colors(&button).2, StyleColor::Resolved(theme.input.color()));
    let badge = by_slot(&document, "badge");
    assert_eq!(colors(&badge).0, Theme::LIGHT.destructive.color());
}

/// What `with_theme` builds keeps its theme.
#[test]
fn with_theme_keeps_its_theme_when_the_page_switches() {
    let document = page(true, || {
        view! {
            <div>
                {with_theme(Theme::DARK, || view! { <Button variant={ButtonVariant::Outline}>"Dark"</Button> })}
                {with_theme(Theme::LIGHT, || view! { <Card css={&[]}>"Light"</Card> })}
            </div>
        }
    });
    let (button, card) = (by_slot(&document, "button"), by_slot(&document, "card"));
    let before = (colors(&button), colors(&card));
    assert_eq!(before.0 .1, Theme::DARK.foreground.color());
    assert_eq!(before.1 .0, Theme::LIGHT.card.color());
    set_dark(&document, true);
    assert_eq!((colors(&button), colors(&card)), before);
}

/// A toast raised after the switch, and one that is up during it.
#[test]
fn toasts_follow_the_page() {
    let toasts = Toasts::new();
    let document = page(true, {
        let toasts = toasts.clone();
        move || view! { <Toaster toasts={toasts} /> }
    });
    let raise = |title: &str| with_document(&document, || toasts.toast(title));
    let _first = raise("Saved");
    document.update_all().unwrap();
    let first = by_slot(&document, "toast");
    assert_eq!(colors(&first).0, Theme::LIGHT.popover.color());
    document.document_element().add_class("dark").unwrap();
    document.update_all().unwrap();
    assert_eq!(colors(&first).0, Theme::DARK.popover.color());
    let _second = raise("Sent");
    document.update_all().unwrap();
    let newest = by_slot(&document, "toast");
    assert!(!newest.is_same_node(&first).unwrap());
    assert_eq!(
        colors(&newest),
        expected([
            Theme::DARK.popover,
            Theme::DARK.popover_foreground,
            Theme::DARK.border
        ])
    );
}

/// The state a switch changes in the dark theme alone: a dark switch that is
/// off has a lighter thumb and a fainter track.
#[test]
fn a_dark_switch_that_is_off_has_its_own_colors() {
    let state = CheckboxState::new(CheckboxOptions {
        default_checked: CheckedState::Indeterminate,
        ..Default::default()
    });
    let document = page(true, move || {
        view! { <div><Switch state={SwitchState::new(SwitchOptions::default())} /><Checkbox state={state} /></div> }
    });
    set_dark(&document, true);
    let background = |slot| colors(&by_slot(&document, slot)).0;
    assert_eq!(background("switch-thumb"), Theme::DARK.foreground.color());
    // `--input` is white at 15%: `bg-input/80` and `bg-input/30`.
    assert!((background("switch").a - 0.12).abs() < 1e-3);
    assert!((background("checkbox").a - 0.045).abs() < 1e-3);
}

/// The pictures too: once the transitions have ended, a switched page is
/// drawn as one that was built in the other theme, text and all.
#[test]
fn a_switched_page_is_drawn_as_one_built_in_the_theme() {
    let sample = || {
        view! {
            <div style:font-family="Geist" style:color="var(--foreground)" style:background-color="var(--background)">
                <Button>"Save"</Button>
                <Button variant={ButtonVariant::Outline}>"Open"</Button>
                <Button variant={ButtonVariant::Ghost}>"More"</Button>
                <Badge variant={BadgeVariant::Secondary}>"New"</Badge>
                <Input input_type={"text"} placeholder={Some("Name")} />
                <Switch state={SwitchState::new(SwitchOptions::default())} />
                <Tabs state={TabsState::new(TabsOptions {
                    default_value: Some("one".to_owned()),
                    ..Default::default()
                })}>
                    <TabsList>
                        <TabsTrigger value={"one"}>"One"</TabsTrigger>
                        <TabsTrigger value={"two"}>"Two"</TabsTrigger>
                    </TabsList>
                </Tabs>
                <Alert><AlertTitle>"Heads up"</AlertTitle><AlertDescription>"It is dark."</AlertDescription></Alert>
            </div>
        }
    };
    let picture = |document: &Document| {
        let bitmap = document.render_to_bitmap().unwrap();
        bitmap.pixels().to_vec()
    };
    let built = |dark: bool| {
        let document = Document::new(800, 600).unwrap();
        document.set_style_preset(PRESET).unwrap();
        register_fonts(&document).unwrap();
        if dark {
            document.document_element().add_class("dark").unwrap();
        }
        with_document(&document, || {
            create_scope(|| mount_view(&document.body(), sample()));
        });
        settle(&document);
        document
    };
    let (light, dark) = (picture(&built(false)), picture(&built(true)));
    assert!(light != dark);
    let document = built(false);
    set_dark(&document, true);
    assert!(picture(&document) == dark, "switched to dark");
    set_dark(&document, false);
    assert!(picture(&document) == light, "and back to light");
}
