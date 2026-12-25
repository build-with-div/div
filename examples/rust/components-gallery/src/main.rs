//! Components gallery: every shadcn/ui component of `div-components`, in the
//! light and the dark theme side by side, to click through.
//!
//! Hover the buttons and the tab triggers, press Tab to move the focus ring
//! through the controls, toggle the checkboxes and switches, type in the
//! inputs and switch tabs. The disabled examples ignore the pointer, and the
//! invalid ones keep their destructive border and ring while focused.
//!
//! With the `linux` or `windows` feature it opens a window; without one it
//! renders `components-gallery.png` headlessly.

mod alert;
mod alert_dialog;
mod avatar;
mod dialog;
mod dropdown_menu;
mod progress;
mod radio_group;
mod select;
mod sheet;
mod skeleton;
mod table;
mod textarea;
mod toast;
mod tooltip;

use div::prelude::*;
use div_components::primitives::{
    CheckboxOptions, CheckboxState, CheckedState, SwitchOptions, SwitchState, TabsOptions,
    TabsState,
};
use div_components::{
    register_fonts, with_theme, Badge, BadgeProps, BadgeVariant, Button, ButtonProps, ButtonSize,
    ButtonVariant, Card, CardAction, CardActionProps, CardContent, CardContentProps,
    CardDescription, CardDescriptionProps, CardFooter, CardFooterProps, CardHeader,
    CardHeaderProps, CardProps, CardTitle, CardTitleProps, Checkbox, CheckboxProps, Input,
    InputProps, Label, LabelProps, Orientation, Separator, SeparatorProps, Switch, SwitchProps,
    SwitchSize, Tabs, TabsContent, TabsContentProps, TabsList, TabsListProps, TabsProps,
    TabsTrigger, TabsTriggerProps, Theme,
};

/// The gallery's width and height in CSS pixels.
const SIZE: (f64, f64) = (1280.0, 900.0);

/// `w-full max-w-sm` on the example card.
const CARD: &[(&str, &str)] = &[("width", "100%"), ("max-width", "384px")];

fn application_view() -> ViewNode {
    register_fonts(&current_document()).expect("register the bundled fonts");
    // Menus are appended to the body, so the page's font is the body's, as
    // on a shadcn page (`font-sans` on the body).
    let body = current_document().body();
    for (name, value) in [("font-family", "Geist"), ("line-height", "1.5")] {
        let property = div::typed_style::StyleProperty::from_css_name(name).expect("a property");
        let value = div::typed_style::parse_literal(property, value).expect("a value");
        body.set_property(property, value).expect("style the body");
    }
    view! {
        <div
            style:display="flex"
            style:min-height="100vh"
            style:font-family="Geist"
            style:line-height="1.5"
        >
            {panel(Theme::LIGHT, "Light")}
            {panel(Theme::DARK, "Dark")}
        </div>
    }
}

/// One theme's half of the gallery: shadcn's `bg-background
/// text-foreground` page holding every component.
fn panel(theme: Theme, name: &'static str) -> ViewNode {
    with_theme(theme, || {
        view! {
            <div
                style:flex-grow="1"
                style:flex-basis="0px"
                style:display="flex"
                style:flex-direction="column"
                style:gap="24px"
                style:padding="24px"
                style:background-color={theme.background.color()}
                style:color={theme.foreground.color()}
            >
                <h1 style:font-size="20px" style:font-weight="600">{name}</h1>
                {section("Button", buttons())}
                {section("Badge", badges())}
                {section("Input and Label", inputs())}
                {section("Checkbox", checkboxes())}
                {section("Switch", switches())}
                {section("Tabs", tabs())}
                {section("Card and Separator", card())}
                {section("Textarea", textarea::section())}
                {section("Avatar", avatar::section())}
                {section("Table", table::section())}
                {section("Alert", alert::section())}
                {section("Dropdown Menu", dropdown_menu::section())}
                {section("Select", select::section())}
                {section("Skeleton", skeleton::section())}
                {section("Tooltip", tooltip::section())}
                {section("Toast", toast::section())}
                {section("Progress", progress::section())}
                {section("Radio Group", radio_group::section())}
                {section("Dialog", dialog::section())}
                {section("Alert Dialog", alert_dialog::section())}
                {section("Sheet", sheet::section())}
            </div>
        }
    })
}

/// A titled group of examples.
fn section(title: &'static str, content: ViewNode) -> ViewNode {
    view! {
        <div style:display="flex" style:flex-direction="column" style:gap="8px">
            <h2 style:font-size="14px" style:font-weight="600">{title}</h2>
            {content}
        </div>
    }
}

/// A row of examples that wraps.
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

fn buttons() -> ViewNode {
    let clicks = create_signal(0_u32);
    let variants = [
        (ButtonVariant::Default, "Default"),
        (ButtonVariant::Destructive, "Destructive"),
        (ButtonVariant::Outline, "Outline"),
        (ButtonVariant::Secondary, "Secondary"),
        (ButtonVariant::Ghost, "Ghost"),
        (ButtonVariant::Link, "Link"),
    ];
    let sizes = [
        (ButtonSize::Xs, "Extra small"),
        (ButtonSize::Sm, "Small"),
        (ButtonSize::Default, "Default"),
        (ButtonSize::Lg, "Large"),
    ];
    let variant_row = variants
        .into_iter()
        .map(|(variant, text)| {
            view! {
                <span on:click={move |_| clicks.set(clicks.get() + 1)}>
                    <Button variant={variant} size={ButtonSize::Default} disabled={false}>
                        {text}
                    </Button>
                </span>
            }
        })
        .collect();
    let size_row = sizes
        .into_iter()
        .map(|(size, text)| {
            view! {
                <Button variant={ButtonVariant::Outline} size={size} disabled={false}>{text}</Button>
            }
        })
        .chain(std::iter::once(view! {
            <Button variant={ButtonVariant::Default} size={ButtonSize::Default} disabled={true}>
                "Disabled"
            </Button>
        }))
        .collect();
    view! {
        <div style:display="flex" style:flex-direction="column" style:gap="8px">
            {row(variant_row)}
            {row(size_row)}
            <p style:font-size="12px">"Clicks: " {clicks.get()}</p>
        </div>
    }
}

fn badges() -> ViewNode {
    let badges = [
        (BadgeVariant::Default, "Badge"),
        (BadgeVariant::Secondary, "Secondary"),
        (BadgeVariant::Destructive, "Destructive"),
        (BadgeVariant::Outline, "Outline"),
        (BadgeVariant::Ghost, "Ghost"),
        (BadgeVariant::Link, "Link"),
    ]
    .into_iter()
    .map(|(variant, text)| view! { <Badge variant={variant}>{text}</Badge> })
    .collect();
    row(badges)
}

/// A label above a field, as shadcn's examples lay them out.
pub(crate) fn field(label: &'static str, input: ViewNode) -> ViewNode {
    view! {
        <div style:display="flex" style:flex-direction="column" style:gap="6px" style:width="256px">
            <Label>{label}</Label>
            {input}
        </div>
    }
}

fn inputs() -> ViewNode {
    row(vec![
        field(
            "Email",
            view! {
                <Input input_type={"email"} placeholder={Some("Email")} default_value={None}
                    disabled={false} invalid={false} />
            },
        ),
        field(
            "Name",
            view! {
                <Input input_type={"text"} placeholder={None} default_value={Some("Ada Lovelace")}
                    disabled={false} invalid={false} />
            },
        ),
        field(
            "Disabled",
            view! {
                <Input input_type={"text"} placeholder={Some("Disabled")} default_value={None}
                    disabled={true} invalid={false} />
            },
        ),
        field(
            "Invalid",
            view! {
                <Input input_type={"email"} placeholder={None} default_value={Some("not an email")}
                    disabled={false} invalid={true} />
            },
        ),
    ])
}

/// A control followed by its label text.
pub(crate) fn labelled(control: ViewNode, text: &'static str) -> ViewNode {
    view! {
        <div style:display="flex" style:align-items="center" style:gap="8px">
            {control}
            <Label>{text}</Label>
        </div>
    }
}

fn checkboxes() -> ViewNode {
    let examples = [
        (false, false, false, "Unchecked"),
        (true, false, false, "Checked"),
        (false, true, false, "Disabled"),
        (true, true, false, "Disabled checked"),
        (false, false, true, "Invalid"),
    ]
    .into_iter()
    .map(|(checked, disabled, invalid, text)| {
        let state = CheckboxState::new(CheckboxOptions {
            default_checked: CheckedState::from(checked),
            disabled,
            ..CheckboxOptions::default()
        });
        labelled(view! { <Checkbox state={state} invalid={invalid} /> }, text)
    })
    .collect();
    row(examples)
}

fn switches() -> ViewNode {
    let examples = [
        (SwitchSize::Default, false, false, "Off"),
        (SwitchSize::Default, true, false, "On"),
        (SwitchSize::Default, false, true, "Disabled"),
        (SwitchSize::Default, true, true, "Disabled on"),
        (SwitchSize::Sm, false, false, "Small"),
        (SwitchSize::Sm, true, false, "Small on"),
    ]
    .into_iter()
    .map(|(size, checked, disabled, text)| {
        let state = SwitchState::new(SwitchOptions {
            default_checked: checked,
            disabled,
            ..SwitchOptions::default()
        });
        labelled(view! { <Switch state={state} size={size} /> }, text)
    })
    .collect();
    row(examples)
}

fn tabs() -> ViewNode {
    let state = TabsState::new(TabsOptions {
        default_value: Some("account".into()),
        ..TabsOptions::default()
    });
    view! {
        <Tabs state={state}>
            <TabsList>
                <TabsTrigger value={"account"} disabled={false}>"Account"</TabsTrigger>
                <TabsTrigger value={"password"} disabled={false}>"Password"</TabsTrigger>
                <TabsTrigger value={"billing"} disabled={true}>"Billing"</TabsTrigger>
            </TabsList>
            <TabsContent value={"account"}>
                <p style:font-size="14px">"Make changes to your account here."</p>
            </TabsContent>
            <TabsContent value={"password"}>
                <p style:font-size="14px">"Change your password here."</p>
            </TabsContent>
            <TabsContent value={"billing"}>
                <p style:font-size="14px">"Billing is disabled."</p>
            </TabsContent>
        </Tabs>
    }
}

fn card() -> ViewNode {
    view! {
        <div style:display="flex" style:align-items="stretch" style:gap="16px">
            <Card css={CARD}>
                <CardHeader>
                    <CardTitle>"Card Title"</CardTitle>
                    <CardDescription>"Card Description"</CardDescription>
                    <CardAction>
                        <Button variant={ButtonVariant::Link} size={ButtonSize::Sm} disabled={false}>
                            "Action"
                        </Button>
                    </CardAction>
                </CardHeader>
                <CardContent>
                    <p style:font-size="14px">"Card Content"</p>
                    <Separator orientation={Orientation::Horizontal} />
                    <p style:font-size="14px">"Below a horizontal separator"</p>
                </CardContent>
                <CardFooter>
                    <Button variant={ButtonVariant::Default} size={ButtonSize::Default} disabled={false}>
                        "Save"
                    </Button>
                </CardFooter>
            </Card>
            <Separator orientation={Orientation::Vertical} />
            <p style:font-size="14px">"Beside a vertical separator"</p>
        </div>
    }
}

#[cfg(any(feature = "linux", feature = "windows"))]
fn main() -> Result<(), Error> {
    App::builder()
        .title("Div components gallery")
        .size(LogicalSize::new(SIZE.0, SIZE.1))
        .build()?
        .run(application_view)
}

#[cfg(not(any(feature = "linux", feature = "windows")))]
fn main() -> Result<(), Error> {
    let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0)?)?;
    app.mount(application_view)?;
    app.render_png_to(0.0, "components-gallery.png")?;
    println!("Rendered components-gallery.png");
    Ok(())
}

#[cfg(test)]
mod tests {
    use div::{KeyEventType, Modifiers, MouseButton, MouseEventType};

    use super::*;

    /// The gallery builds both panels with every section.
    #[test]
    fn the_gallery_builds_both_themes() {
        let mut app =
            HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0).unwrap())
                .unwrap();
        app.mount(application_view).unwrap();
        app.document().update_all().unwrap();
        let text = app.document().body().text_content().unwrap();
        for expected in [
            "Light",
            "Dark",
            "Clicks: 0",
            "Make changes to your account here.",
        ] {
            assert!(text.contains(expected), "{expected:?} in {text:?}");
        }
        for slot in [
            "Light",
            "Dark",
            "button",
            "badge",
            "input",
            "checkbox",
            "switch",
            "tabs",
            "card",
            "separator",
            "label",
            "textarea",
            "avatar",
            "avatar-image",
            "avatar-group-count",
            "table",
            "alert",
            "alert-title",
            "alert-description",
            "skeleton",
            "progress",
            "radio-group",
            "radio-group-item",
        ] {
            assert!(
                text_slots(&app.document().body()).contains(&slot.to_owned()),
                "no {slot}"
            );
        }
    }

    /// Clicking a button updates the count below the buttons. With
    /// `DIV_GALLERY_PNG` set, the test also writes the gallery there.
    #[test]
    fn clicking_a_button_counts() {
        let mut app =
            HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0).unwrap())
                .unwrap();
        app.mount(application_view).unwrap();
        let document = app.document().clone();
        document.update_all().unwrap();
        let button = first_slot(&document.body(), "button").expect("a button");
        let rect = button.bounding_rect().unwrap().expect("a box");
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
        document.update_all().unwrap();
        let text = document.body().text_content().unwrap();
        assert!(text.contains("Clicks: 1"), "{text:?}");
        if let Ok(path) = std::env::var("DIV_GALLERY_PNG") {
            app.render_png_to(0.0, &path).unwrap();
        }
    }

    fn first_slot(element: &Element, slot: &str) -> Option<Element> {
        if element.get_attribute("data-slot").unwrap().as_deref() == Some(slot) {
            return Some(element.clone());
        }
        let mut child = element.first_child().unwrap();
        while let Some(node) = child {
            if let Some(found) = first_slot(&node, slot) {
                return Some(found);
            }
            child = node.next_sibling().unwrap();
        }
        None
    }

    fn text_slots(element: &Element) -> Vec<String> {
        let mut slots = Vec::new();
        if let Some(slot) = element.get_attribute("data-slot").unwrap() {
            slots.push(slot);
        }
        let mut child = element.first_child().unwrap();
        while let Some(node) = child {
            slots.extend(text_slots(&node));
            child = node.next_sibling().unwrap();
        }
        slots
    }

    /// The dropdown menu's trigger opens the menu over the page from the
    /// keyboard, and choosing an item closes it and runs the item's action.
    /// (The keyboard, because Div places fixed boxes wrongly on a scrolled
    /// page, and the menus are below the first screen.)
    #[test]
    fn the_dropdown_menu_opens_and_chooses() {
        let mut app =
            HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0).unwrap())
                .unwrap();
        app.mount(application_view).unwrap();
        let document = app.document().clone();
        document.update_all().unwrap();
        let enter = || {
            for kind in [KeyEventType::Down, KeyEventType::Up] {
                document
                    .dispatch_key(kind, div::Key::Enter, Modifiers::NONE, false)
                    .unwrap();
            }
            document.update_all().unwrap();
        };
        assert!(first_slot(&document.body(), "dropdown-menu-content").is_none());
        let trigger =
            first_slot(&document.body(), "dropdown-menu-trigger").expect("a menu trigger");
        trigger.focus().unwrap();
        enter();
        let item = first_slot(&document.body(), "dropdown-menu-item").expect("an open menu");
        assert_eq!(item.text_content().unwrap(), "Profile⇧⌘P");
        assert!(item.has_focus().unwrap(), "Enter focuses the first item");
        enter();
        assert!(first_slot(&document.body(), "dropdown-menu-content").is_none());
        let text = document.body().text_content().unwrap();
        assert!(text.contains("Chosen: Profile"), "{text:?}");
    }

    /// The first select opens from the keyboard on its first option, and
    /// Enter chooses it and shows it in the trigger.
    #[test]
    fn the_select_opens_and_chooses() {
        let mut app =
            HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0).unwrap())
                .unwrap();
        app.mount(application_view).unwrap();
        let document = app.document().clone();
        document.update_all().unwrap();
        let enter = || {
            for kind in [KeyEventType::Down, KeyEventType::Up] {
                document
                    .dispatch_key(kind, div::Key::Enter, Modifiers::NONE, false)
                    .unwrap();
            }
            document.update_all().unwrap();
        };
        let trigger = first_slot(&document.body(), "select-trigger").expect("a select");
        assert_eq!(trigger.text_content().unwrap(), "Theme");
        trigger.focus().unwrap();
        enter();
        let item = first_slot(&document.body(), "select-item").expect("an open list");
        assert!(item.has_focus().unwrap(), "the first option takes focus");
        enter();
        assert!(first_slot(&document.body(), "select-content").is_none());
        assert_eq!(trigger.text_content().unwrap(), "Light");
    }

    /// Hovering the tooltip demo's trigger shows "Add to library".
    #[test]
    fn hovering_shows_the_tooltip() {
        let mut app =
            HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0).unwrap())
                .unwrap();
        app.mount(application_view).unwrap();
        let document = app.document().clone();
        document.update_all().unwrap();
        let trigger = slot_with_text(&document.body(), "button", "Hover").expect("the trigger");
        // The section is below the fold.
        trigger
            .scroll_into_view(div::ScrollIntoViewOptions {
                block: div::ScrollAlignment::Center,
                ..div::ScrollIntoViewOptions::default()
            })
            .unwrap();
        document.update_all().unwrap();
        let rect = trigger.bounding_rect().unwrap().expect("a box");
        document
            .dispatch_mouse_event(
                MouseEventType::Move,
                rect.x + rect.width / 2.0,
                rect.y + rect.height / 2.0,
                MouseButton::Main,
                Modifiers::NONE,
            )
            .unwrap();
        document.update_all().unwrap();
        let content = slot_with_text(&document.body(), "tooltip-content", "Add to library")
            .expect("the tooltip is open");
        assert_eq!(
            content.get_attribute("role").unwrap().as_deref(),
            Some("tooltip")
        );
        if let Ok(path) = std::env::var("DIV_GALLERY_TOOLTIP_PNG") {
            app.render_png_to(0.0, &path).unwrap();
        }
    }

    fn slot_with_text(element: &Element, slot: &str, text: &str) -> Option<Element> {
        if element.get_attribute("data-slot").unwrap().as_deref() == Some(slot)
            && element.text_content().unwrap().trim() == text
        {
            return Some(element.clone());
        }
        let mut child = element.first_child().unwrap();
        while let Some(node) = child {
            if let Some(found) = slot_with_text(&node, slot, text) {
                return Some(found);
            }
            child = node.next_sibling().unwrap();
        }
        None
    }

    /// Pressing "Default" in the toast section raises a toast.
    #[test]
    fn pressing_default_raises_a_toast() {
        let mut app =
            HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0).unwrap())
                .unwrap();
        app.mount(application_view).unwrap();
        let document = app.document().clone();
        document.update_all().unwrap();
        let mut buttons = Vec::new();
        all_with_text(&document.body(), "button", "Default", &mut buttons);
        // The button section has a "Default" variant and a "Default" size;
        // the toast section's "Default" is the light panel's third.
        let button = buttons.get(2).expect("the toast section's button").clone();
        button
            .scroll_into_view(div::ScrollIntoViewOptions {
                block: div::ScrollAlignment::Center,
                ..div::ScrollIntoViewOptions::default()
            })
            .unwrap();
        document.update_all().unwrap();
        let rect = button.bounding_rect().unwrap().expect("a box");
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
        document.update_all().unwrap();
        let toast = slot_with_text(&document.body(), "toast-title", "Event has been created.")
            .expect("a toast");
        assert!(toast.is_connected().unwrap());
    }

    fn all_with_text(element: &Element, slot: &str, text: &str, found: &mut Vec<Element>) {
        if element.get_attribute("data-slot").unwrap().as_deref() == Some(slot)
            && element.text_content().unwrap().trim() == text
        {
            found.push(element.clone());
        }
        let mut child = element.first_child().unwrap();
        while let Some(node) = child {
            all_with_text(&node, slot, text, found);
            child = node.next_sibling().unwrap();
        }
    }

    /// The profile dialog opens from its trigger over a backdrop, and its
    /// cancel button closes it.
    #[test]
    fn the_profile_dialog_opens_and_cancels() {
        let mut app =
            HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0).unwrap())
                .unwrap();
        app.mount(application_view).unwrap();
        let document = app.document().clone();
        document.update_all().unwrap();
        let trigger = first_slot(&document.body(), "dialog-trigger").expect("a trigger");
        let content = first_slot(&document.body(), "dialog-content").expect("a dialog");
        let press = |element: &Element| {
            element
                .scroll_into_view(div::ScrollIntoViewOptions::default())
                .unwrap();
            document.update_all().unwrap();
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
            document.update_all().unwrap();
        };
        press(&trigger);
        assert!(content.backdrop_style().unwrap().is_some(), "open");
        let cancel = first_slot(&content, "dialog-close").expect("a cancel button");
        assert_eq!(cancel.text_content().unwrap(), "Cancel");
        press(&cancel);
        assert!(content.backdrop_style().unwrap().is_none(), "closed");
        if let Ok(path) = std::env::var("DIV_GALLERY_DIALOG_PNG") {
            press(&trigger);
            assert!(content.backdrop_style().unwrap().is_some(), "open again");
            app.render_png_to(0.0, &path).unwrap();
            assert!(
                content.backdrop_style().unwrap().is_some(),
                "open after the render"
            );
        }
    }

    /// The first sheet and the first alert dialog open from their triggers;
    /// Escape closes them. With `DIV_GALLERY_SHEET_PNG` set, the test also
    /// writes the gallery with the sheet open there.
    #[test]
    fn the_sheet_and_the_alert_dialog_open_and_close() {
        let mut app =
            HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0).unwrap())
                .unwrap();
        app.mount(application_view).unwrap();
        let document = app.document().clone();
        document.update_all().unwrap();
        // Pressed from the keyboard: Div reports and hit-tests a fixed box
        // in a scrolled page off by the scroll distance (an engine gap), and
        // these buttons sit below the fold.
        let press = |element: &Element| {
            element.focus().unwrap();
            let enter = Some("\r");
            document
                .dispatch_key_input(KeyEventType::Down, 13, enter, enter, Modifiers::NONE)
                .unwrap();
            document
                .dispatch_key_input(KeyEventType::Up, 13, enter, None, Modifiers::NONE)
                .unwrap();
            document.update_all().unwrap();
        };
        let escape = || {
            for kind in [KeyEventType::Down, KeyEventType::Up] {
                document
                    .dispatch_key_input(kind, 27, None, None, Modifiers::NONE)
                    .unwrap();
            }
            document.update_all().unwrap();
        };
        for (trigger, content) in [
            ("alert-dialog-trigger", "alert-dialog-content"),
            ("sheet-trigger", "sheet-content"),
        ] {
            let trigger = first_slot(&document.body(), trigger).expect("a trigger");
            let content = first_slot(&document.body(), content).expect("a content");
            press(&trigger);
            assert!(content.backdrop_style().unwrap().is_some(), "open");
            escape();
            assert!(content.backdrop_style().unwrap().is_none(), "closed");
            if let Ok(path) = std::env::var("DIV_GALLERY_SHEET_PNG") {
                press(&trigger);
                app.render_png_to(0.0, &path).unwrap();
                escape();
            }
        }
    }
}
