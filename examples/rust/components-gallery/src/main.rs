//! Components gallery: a working overview and examples of each component
//! in the light and the dark theme side by side.
//!
//! The sidebar lists the components; choose one to see its examples, and
//! "Both", "Light" or "Dark" to choose the themes. Hover the buttons, press
//! Tab to move the focus ring through the controls, open the dialogs, menus
//! and selects, and raise toasts.
//!
//! With the `linux` or `windows` feature it opens a window. Without one it
//! renders every component in each theme headlessly, as
//! `<component>-light.png` and `<component>-dark.png` in the folder given as
//! its argument (the current folder by default).
//!
//! A new component comes as a module with a `section()` function: add its
//! `mod` line and its entry in [`COMPONENTS`], with the `data-slot` names its
//! section must show.

// A release build with a window opens no console on Windows.
#![cfg_attr(
    all(feature = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod accordion;
mod alert;
mod alert_dialog;
mod aspect_ratio;
mod avatar;
mod breadcrumb;
mod card;
mod collapsible;
mod combobox;
mod command;
mod context_menu;
mod dialog;
mod dropdown_menu;
mod field_label;
mod form;
mod hover_card;
mod kbd;
mod menubar;
mod navigation_menu;
mod overview;
mod pagination;
mod popover;
mod progress;
mod radio_group;
mod resizable;
mod scroll_area;
mod select;
mod sheet;
mod sidebar;
mod skeleton;
mod slider;
mod spinner;
mod table;
mod textarea;
mod toast;
mod toggle;
mod toggle_group;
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
    CardHeaderProps, CardProps, CardTitle, CardTitleProps, Checkbox, CheckboxProps, Icon, Input,
    InputProps, Label, LabelProps, LucideIcon, LucideIconProps, Orientation, Separator,
    SeparatorProps, Switch, SwitchProps, SwitchSize, Tabs, TabsContent, TabsContentProps, TabsList,
    TabsListProps, TabsProps, TabsTrigger, TabsTriggerProps, Theme,
};

/// The gallery's width and height in CSS pixels.
const SIZE: (f64, f64) = (1280.0, 900.0);

/// `w-full max-w-sm` on the example card.
const CARD: &[(&str, &str)] = &[("width", "100%"), ("max-width", "384px")];

/// One component in the sidebar.
struct Entry {
    /// The sidebar's name for it.
    name: &'static str,
    /// Its examples, built in the current theme.
    build: fn() -> ViewNode,
    /// `data-slot` names its examples show; the gallery's test checks them.
    #[cfg_attr(not(test), allow(dead_code))]
    slots: &'static [&'static str],
}

/// Every component, in the sidebar's (alphabetical) order.
const COMPONENTS: &[Entry] = &[
    Entry {
        name: "Accordion",
        build: accordion::section,
        slots: &["accordion"],
    },
    Entry {
        name: "Alert",
        build: alert::section,
        slots: &["alert", "alert-title", "alert-description"],
    },
    Entry {
        name: "Alert Dialog",
        build: alert_dialog::section,
        slots: &["alert-dialog-trigger", "alert-dialog-content"],
    },
    Entry {
        name: "Aspect Ratio",
        build: aspect_ratio::section,
        slots: &["aspect-ratio"],
    },
    Entry {
        name: "Avatar",
        build: avatar::section,
        slots: &["avatar", "avatar-image", "avatar-group-count"],
    },
    Entry {
        name: "Badge",
        build: badges,
        slots: &["badge"],
    },
    Entry {
        name: "Breadcrumb",
        build: breadcrumb::section,
        slots: &["breadcrumb"],
    },
    Entry {
        name: "Button",
        build: buttons,
        slots: &["button"],
    },
    Entry {
        name: "Card",
        build: card,
        slots: &["card", "card-title", "separator"],
    },
    Entry {
        name: "Checkbox",
        build: checkboxes,
        slots: &["checkbox", "label"],
    },
    Entry {
        name: "Collapsible",
        build: collapsible::section,
        slots: &["collapsible"],
    },
    Entry {
        name: "Combobox",
        build: combobox::section,
        slots: &["popover-trigger"],
    },
    Entry {
        name: "Command",
        build: command::section,
        slots: &["command", "command-input", "command-item"],
    },
    Entry {
        name: "Context Menu",
        build: context_menu::section,
        slots: &["context-menu-trigger"],
    },
    Entry {
        name: "Dialog",
        build: dialog::section,
        slots: &["dialog-trigger", "dialog-content"],
    },
    Entry {
        name: "Dropdown Menu",
        build: dropdown_menu::section,
        slots: &["dropdown-menu-trigger"],
    },
    Entry {
        name: "Form",
        build: form::section,
        slots: &["form"],
    },
    Entry {
        name: "Hover Card",
        build: hover_card::section,
        slots: &["hover-card-trigger"],
    },
    Entry {
        name: "Input",
        build: inputs,
        slots: &["input", "label"],
    },
    Entry {
        name: "Kbd",
        build: kbd::section,
        slots: &["kbd"],
    },
    Entry {
        name: "Menubar",
        build: menubar::section,
        slots: &["menubar", "menubar-trigger"],
    },
    Entry {
        name: "Navigation Menu",
        build: navigation_menu::section,
        slots: &["navigation-menu"],
    },
    Entry {
        name: "Pagination",
        build: pagination::section,
        slots: &["pagination"],
    },
    Entry {
        name: "Popover",
        build: popover::section,
        slots: &["popover-trigger"],
    },
    Entry {
        name: "Progress",
        build: progress::section,
        slots: &["progress"],
    },
    Entry {
        name: "Radio Group",
        build: radio_group::section,
        slots: &["radio-group", "radio-group-item"],
    },
    Entry {
        name: "Resizable",
        build: resizable::section,
        slots: &["resizable-panel-group"],
    },
    Entry {
        name: "Scroll Area",
        build: scroll_area::section,
        slots: &["scroll-area"],
    },
    Entry {
        name: "Select",
        build: || select::examples("Theme"),
        slots: &["select-trigger"],
    },
    Entry {
        name: "Sheet",
        build: sheet::section,
        slots: &["sheet-trigger", "sheet-content"],
    },
    Entry {
        name: "Sidebar",
        build: sidebar::section,
        slots: &["sidebar"],
    },
    Entry {
        name: "Skeleton",
        build: skeleton::section,
        slots: &["skeleton"],
    },
    Entry {
        name: "Slider",
        build: slider::section,
        slots: &["slider"],
    },
    Entry {
        name: "Spinner",
        build: spinner::section,
        slots: &["spinner"],
    },
    Entry {
        name: "Switch",
        build: switches,
        slots: &["switch"],
    },
    Entry {
        name: "Table",
        build: table::section,
        slots: &["table"],
    },
    Entry {
        name: "Tabs",
        build: tabs,
        slots: &["tabs"],
    },
    Entry {
        name: "Textarea",
        build: textarea::section,
        slots: &["textarea"],
    },
    Entry {
        name: "Toast",
        build: toast::section,
        slots: &["button"],
    },
    Entry {
        name: "Toggle",
        build: toggle::section,
        slots: &["toggle"],
    },
    Entry {
        name: "Toggle Group",
        build: toggle_group::section,
        slots: &["toggle-group"],
    },
    Entry {
        name: "Tooltip",
        build: tooltip::section,
        slots: &["button"],
    },
];

/// Which themes the page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Themes {
    Both,
    Light,
    Dark,
}

/// The fonts, and the body's font: menus, toasts and tooltips are appended
/// to the body, so the page's font is the body's, as on a shadcn page
/// (`font-sans` on the body). Inter has the signs that Geist lacks, such as
/// the Command key's in the menus.
fn prepare_document() {
    register_fonts(&current_document()).expect("register the bundled fonts");
    let body = current_document().body();
    for (name, value) in [
        ("font-family", "Geist, Inter"),
        ("line-height", "1.5"),
        ("margin-top", "0px"),
        ("margin-right", "0px"),
        ("margin-bottom", "0px"),
        ("margin-left", "0px"),
    ] {
        let property = div::typed_style::StyleProperty::from_css_name(name).expect("a property");
        let value = div::typed_style::parse_literal(property, value).expect("a value");
        body.set_property(property, value).expect("style the body");
    }
}

#[cfg(any(test, feature = "linux", feature = "macos", feature = "windows"))]
fn application_view() -> ViewNode {
    gallery(overview::INDEX, Themes::Both)
}

/// The sidebar and the chosen page.
fn gallery(first: usize, themes: Themes) -> ViewNode {
    prepare_document();
    let chosen = create_signal(first);
    let shown = create_signal(themes);
    provide_context(shown);
    // The page's scroll bars and the lists a component adds to the body are
    // dark on the dark page, as with next-themes' `color-scheme` on the root.
    let root = current_document().document_element();
    create_effect(move || {
        let scheme = color_scheme(sidebar_theme(shown));
        let property = div::typed_style::StyleProperty::ColorScheme;
        let value = div::typed_style::parse_literal(property, scheme).expect("a value");
        root.set_property(property, value).expect("style the root");
    });
    view! {
        <div
            style:display="flex"
            style:height="100vh"
            style:font-family="Geist, Inter"
            style:line-height="1.5"
        >
            {sidebar(chosen, shown)}
            <main style:display="flex" style:flex-grow="1" style:flex-basis="0px" style:min-width="0px">
                {panel(Theme::LIGHT, Themes::Light, chosen, shown)}
                {panel(Theme::DARK, Themes::Dark, chosen, shown)}
            </main>
        </div>
    }
}

/// `theme`'s `color-scheme`, which native scroll bars follow.
fn color_scheme(theme: Theme) -> &'static str {
    if theme.dark {
        "dark"
    } else {
        "light"
    }
}

/// Whether both themes' panels show, one beside the other.
pub(crate) fn both_themes() -> impl Fn() -> bool {
    let shown = use_context::<Signal<Themes>>();
    move || shown.is_some_and(|shown| shown.get() == Themes::Both)
}

/// The sidebar's theme: dark while only the dark panel shows, else light.
/// Inside a view it follows the switch.
fn sidebar_theme(shown: Signal<Themes>) -> Theme {
    if shown.get() == Themes::Dark {
        Theme::DARK
    } else {
        Theme::LIGHT
    }
}

/// The component list, and the theme switch above it, in the theme of
/// [`sidebar_theme`].
fn sidebar(chosen: Signal<usize>, shown: Signal<Themes>) -> ViewNode {
    let themes = [
        (Themes::Both, "Both"),
        (Themes::Light, "Light"),
        (Themes::Dark, "Dark"),
    ]
    .into_iter()
    .map(|(themes, name)| {
        nav_button(
            name,
            "gallery-theme",
            shown,
            move || shown.get() == themes,
            move || shown.set(themes),
        )
    })
    .collect::<Vec<_>>();
    let items = COMPONENTS
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            nav_button(
                entry.name,
                "gallery-nav-item",
                shown,
                move || chosen.get() == index,
                move || chosen.set(index),
            )
        })
        .collect::<Vec<_>>();
    view! {
        <nav
            style:width="200px"
            style:flex-shrink="0"
            style:display="flex"
            style:flex-direction="column"
            style:gap="2px"
            style:padding="16px 8px"
            style:overflow-y="auto"
            style:color-scheme={color_scheme(sidebar_theme(shown))}
            style:background-color={sidebar_theme(shown).muted.color()}
            style:color={sidebar_theme(shown).foreground.color()}
        >
            <div style:display="flex" style:gap="2px" style:padding-bottom="12px">{themes}</div>
            {overview::navigation(chosen, shown)}
            <div
                style:padding="0px 8px 4px"
                style:font-size="12px"
                style:font-weight="500"
                style:color={sidebar_theme(shown).muted_foreground.color()}
            >
                "Components"
            </div>
            {items}
        </nav>
    }
}

/// A sidebar button, highlighted while `active`.
fn nav_button(
    name: &'static str,
    slot: &'static str,
    shown: Signal<Themes>,
    active: impl Fn() -> bool + Copy + 'static,
    choose: impl Fn() + 'static,
) -> ViewNode {
    view! {
        <button
            data-slot={slot}
            aria-current={active()}
            on:click={move |_| choose()}
            style:display="flex"
            style:padding="6px 8px"
            style:border-top-style="none"
            style:border-right-style="none"
            style:border-bottom-style="none"
            style:border-left-style="none"
            style:border-radius="6px"
            style:font-family="Geist, Inter"
            style:font-size="14px"
            style:line-height="20px"
            style:color={sidebar_theme(shown).foreground.color()}
            style:background-color={if active() {
                sidebar_theme(shown).background.color()
            } else {
                Color::TRANSPARENT
            }}
            style:font-weight={if active() { "500" } else { "400" }}
        >
            {name}
        </button>
    }
}

/// One theme's half of the page: shadcn's `bg-background text-foreground`
/// page holding the chosen component's examples.
fn panel(theme: Theme, mine: Themes, chosen: Signal<usize>, shown: Signal<Themes>) -> ViewNode {
    let examples = overview::pages()
        .enumerate()
        .map(|(index, entry)| {
            let build = entry.build;
            Show(
                move || chosen.get() == index,
                || ViewNode::Empty,
                move || with_theme(theme, build),
            )
        })
        .collect::<Vec<_>>();
    let name = if theme.dark { "Dark" } else { "Light" };
    view! {
        <div
            data-panel={name}
            class={if theme.dark { "dark" } else { "" }}
            style:display={if matches!(shown.get(), Themes::Both) || shown.get() == mine {
                "flex"
            } else {
                "none"
            }}
            style:flex-grow="1"
            style:flex-basis="0px"
            style:min-width="0px"
            style:flex-direction="column"
            style:gap="16px"
            style:padding="24px"
            style:overflow-y="auto"
            style:color-scheme={color_scheme(theme)}
            style:background-color={theme.background.color()}
            style:color={theme.foreground.color()}
        >
            <div style:display="flex" style:align-items="baseline" style:gap="8px">
                <h1 style:font-size="20px" style:font-weight="600">
                    {overview::title(chosen.get())}
                </h1>
                <span style:font-size="12px" style:color={theme.muted_foreground.color()}>
                    {name}
                </span>
            </div>
            {examples}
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

/// Examples beside each other, further apart than the parts of one example.
/// `align` is the row's `align-items`.
fn examples_row(align: &'static str, children: Vec<ViewNode>) -> ViewNode {
    view! {
        <div
            style:display="flex"
            style:flex-wrap="wrap"
            style:align-items={align}
            style:gap="24px"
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
    let icon_row = [
        (ButtonSize::IconXs, "Search, extra small"),
        (ButtonSize::IconSm, "Search, small"),
        (ButtonSize::Icon, "Search"),
        (ButtonSize::IconLg, "Search, large"),
    ]
    .into_iter()
    .map(|(size, label)| {
        view! {
            <Button variant={ButtonVariant::Outline} size={size} label={label}>
                <LucideIcon icon={Icon::Search} />
            </Button>
        }
    })
    .chain([
        view! { <Button><LucideIcon icon={Icon::Check} />"With icon"</Button> },
        view! { <Button variant={ButtonVariant::Outline} invalid=true>"Invalid"</Button> },
    ])
    .collect();
    let saving = SwitchState::new(SwitchOptions::default());
    let disabled = {
        let saving = saving.clone();
        move || saving.is_checked()
    };
    let saving_row = vec![
        view! { <Button disabled={disabled}>"Save"</Button> },
        labelled("Saving", |id| view! { <Switch state={saving} id={id} /> }),
    ];
    view! {
        <div style:display="flex" style:flex-direction="column" style:gap="8px">
            {row(variant_row)}
            {row(size_row)}
            {row(icon_row)}
            {row(saving_row)}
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
    .chain([
        view! { <Badge><LucideIcon icon={Icon::Check} />"Verified"</Badge> },
        view! { <Badge variant={BadgeVariant::Outline} href="https://div.build">"A link"</Badge> },
    ])
    .collect();
    row(badges)
}

/// A label above a field, as shadcn's examples lay them out.
pub(crate) fn field(label: &'static str, input: ViewNode) -> ViewNode {
    let label = field_label::for_control(label, &input);
    view! {
        <div style:display="flex" style:flex-direction="column" style:gap="6px" style:width="256px">
            {label}
            {input}
        </div>
    }
}

/// A field that fills its container's width, as in shadcn's Dialog and
/// Sheet examples.
pub(crate) fn wide_field(label: &'static str, input: ViewNode) -> ViewNode {
    let label = field_label::for_control(label, &input);
    view! {
        <div style:display="flex" style:flex-direction="column" style:gap="6px">
            {label}
            {input}
        </div>
    }
}

fn inputs() -> ViewNode {
    examples_row(
        "flex-start",
        vec![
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
        ],
    )
}

/// The control that `control` makes with the id it is given, followed by its
/// label.
fn labelled(text: &'static str, control: impl FnOnce(String) -> ViewNode) -> ViewNode {
    // Each theme's panel builds its own controls, so no name is unique.
    thread_local!(static MADE: std::cell::Cell<u32> = const { std::cell::Cell::new(0) });
    let number = MADE.get();
    MADE.set(number + 1);
    let id = format!("labelled-{number}");
    let label = id.clone();
    view! {
        <div style:display="flex" style:align-items="center" style:gap="8px">
            {control(id)}
            <Label html_for={label}>{text}</Label>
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
        labelled(
            text,
            |id| view! { <Checkbox state={state} invalid={invalid} id={id} /> },
        )
    })
    .collect();
    examples_row("center", examples)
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
        labelled(
            text,
            |id| view! { <Switch state={state} size={size} id={id} /> },
        )
    })
    .collect();
    examples_row("center", examples)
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

/// The card example, then the card whose title is limited to two lines.
fn card() -> ViewNode {
    examples_row("flex-start", vec![card_example(), card::section()])
}

fn card_example() -> ViewNode {
    view! {
        <Card css={CARD}>
            <CardHeader>
                <CardTitle>"Invite your team"</CardTitle>
                <CardDescription>"They get an email with a link to this project."</CardDescription>
                <CardAction>
                    <Button variant={ButtonVariant::Link} size={ButtonSize::Sm} disabled={false}>
                        "Skip"
                    </Button>
                </CardAction>
            </CardHeader>
            <CardContent>
                <div style:display="flex" style:flex-direction="column" style:gap="16px">
                    {wide_field(
                        "Email",
                        view! {
                            <Input input_type={"email"} placeholder={Some("ada@example.com")}
                                default_value={None} disabled={false} invalid={false} />
                        },
                    )}
                    <Separator orientation={Orientation::Horizontal} />
                    <div
                        style:display="flex"
                        style:align-items="center"
                        style:gap="16px"
                        style:height="20px"
                        style:font-size="14px"
                    >
                        <span>"Roles"</span>
                        <Separator orientation={Orientation::Vertical} />
                        <span>"Limits"</span>
                        <Separator orientation={Orientation::Vertical} />
                        <span>"Help"</span>
                    </div>
                </div>
            </CardContent>
            <CardFooter>
                <div style:display="flex" style:gap="8px">
                    <Button variant={ButtonVariant::Default} size={ButtonSize::Default} disabled={false}>
                        "Send"
                    </Button>
                    <Button variant={ButtonVariant::Outline} size={ButtonSize::Default} disabled={false}>
                        "Cancel"
                    </Button>
                </div>
            </CardFooter>
        </Card>
    }
}

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
fn main() -> Result<(), Error> {
    App::builder()
        .title("Div components gallery")
        .size(LogicalSize::new(SIZE.0, SIZE.1))
        .build()?
        .run(application_view)
}

#[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
fn main() -> Result<(), Error> {
    if std::env::args().any(|argument| argument == "--frame-times") {
        let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0)?)?;
        app.mount(frame_times::everything)?;
        return frame_times::run(&app);
    }
    let folder = std::env::args().nth(1).unwrap_or_else(|| ".".to_owned());
    std::fs::create_dir_all(&folder).expect("create the output folder");
    for (index, entry) in overview::pages().enumerate() {
        for (themes, suffix) in [(Themes::Light, "light"), (Themes::Dark, "dark")] {
            let mut app =
                HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0)?)?;
            app.mount(move || gallery(index, themes))?;
            let name = entry.name.to_lowercase().replace(' ', "-");
            let path = std::path::Path::new(&folder).join(format!("{name}-{suffix}.png"));
            let path = path.to_str().expect("a UTF-8 path");
            app.render_png_to(0.0, path)?;
            println!("Rendered {path}");
            // The same page with its menu, list, dialog, tooltip or toast
            // open, opened as a user does.
            let mut app =
                HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0)?)?;
            app.mount(move || gallery(index, themes))?;
            let mut clock = pictures::Clock::new(app.document().clone());
            if pictures::open(entry.name, &mut clock)? {
                let path = std::path::Path::new(&folder).join(format!("{name}-open-{suffix}.png"));
                let path = path.to_str().expect("a UTF-8 path");
                app.render_png_to(clock.next(), path)?;
                println!("Rendered {path}");
            }
        }
    }
    Ok(())
}

/// The pages pictured open, and how a user opens each.
#[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
mod pictures {
    use super::*;
    use div::{Modifiers, MouseButton, MouseEventType};

    /// The frame clock of a headless page: frames run timers, transitions
    /// and animations.
    pub struct Clock {
        document: Document,
        time: f64,
    }

    impl Clock {
        pub fn new(document: Document) -> Self {
            Self {
                document,
                time: 0.0,
            }
        }

        /// Run frames 16ms apart for `ms` milliseconds.
        pub fn run(&mut self, ms: f64) -> Result<(), Error> {
            let end = self.time + ms;
            while self.time < end {
                self.time += 16.0;
                self.document.begin_frame(self.time)?;
            }
            Ok(())
        }

        /// The time of the next frame.
        pub fn next(&mut self) -> f64 {
            self.time += 16.0;
            self.time
        }
    }

    fn find(element: &Element, test: &dyn Fn(&Element) -> bool) -> Option<Element> {
        if test(element) {
            return Some(element.clone());
        }
        let mut child = element.first_child().ok().flatten();
        while let Some(node) = child {
            if let Some(found) = find(&node, test) {
                return Some(found);
            }
            child = node.next_sibling().ok().flatten();
        }
        None
    }

    fn slot(document: &Document, slot: &str, text: Option<&str>) -> Option<Element> {
        find(&document.body(), &|element| {
            element.get_attribute("data-slot").ok().flatten().as_deref() == Some(slot)
                // Shown: the other theme's panel is `display: none`.
                && element
                    .bounding_rect()
                    .ok()
                    .flatten()
                    .is_some_and(|rect| rect.width > 0.0)
                && text.is_none_or(|text| element.text_content().unwrap_or_default().trim() == text)
        })
    }

    fn pointer(
        document: &Document,
        element: &Element,
        kinds: &[MouseEventType],
    ) -> Result<(), Error> {
        let rect = element.bounding_rect()?.expect("a box");
        let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        for kind in kinds {
            document.dispatch_mouse_event(*kind, x, y, MouseButton::Main, Modifiers::NONE)?;
        }
        Ok(())
    }

    const CLICK: &[MouseEventType] = &[
        MouseEventType::Move,
        MouseEventType::Down,
        MouseEventType::Up,
    ];

    /// Open page `name`'s popup by pointer events and let what moves
    /// settle: false for a page with nothing to open. Panics, naming the
    /// part, when the page lacks it.
    pub fn open(name: &str, clock: &mut Clock) -> Result<bool, Error> {
        let document = clock.document.clone();
        let needed = |slot_name: &str, text: Option<&str>| {
            slot(&document, slot_name, text)
                .unwrap_or_else(|| panic!("{name}: no {slot_name} {text:?} to open"))
        };
        clock.run(32.0)?;
        match name {
            "Dropdown Menu" => {
                pointer(&document, &needed("dropdown-menu-trigger", None), CLICK)?;
                clock.run(32.0)?;
                let sub = needed("dropdown-menu-sub-trigger", None);
                pointer(&document, &sub, &[MouseEventType::Move])?;
            }
            "Select" => pointer(&document, &needed("select-trigger", None), CLICK)?,
            "Dialog" => pointer(&document, &needed("dialog-trigger", None), CLICK)?,
            "Alert Dialog" => pointer(&document, &needed("alert-dialog-trigger", None), CLICK)?,
            "Sheet" => pointer(&document, &needed("sheet-trigger", None), CLICK)?,
            "Tooltip" => pointer(
                &document,
                &needed("button", Some("Hover")),
                &[MouseEventType::Move],
            )?,
            "Toast" => pointer(&document, &needed("button", Some("Default")), CLICK)?,
            "Popover" | "Combobox" => pointer(&document, &needed("popover-trigger", None), CLICK)?,
            "Context Menu" => {
                let area = needed("context-menu-trigger", None);
                let rect = area.bounding_rect()?.expect("a box");
                // A secondary click a quarter of the way in.
                let (x, y) = (rect.x + rect.width / 4.0, rect.y + rect.height / 4.0);
                document.dispatch_mouse_event(
                    MouseEventType::Move,
                    x,
                    y,
                    MouseButton::Main,
                    Modifiers::NONE,
                )?;
                for kind in [MouseEventType::Down, MouseEventType::Up] {
                    document.dispatch_mouse_event(
                        kind,
                        x,
                        y,
                        MouseButton::Secondary,
                        Modifiers::NONE,
                    )?;
                }
            }
            "Collapsible" => pointer(&document, &needed("collapsible-trigger", None), CLICK)?,
            // Its scroll bar shows under the pointer.
            "Scroll Area" => pointer(
                &document,
                &needed("scroll-area", None),
                &[MouseEventType::Move],
            )?,
            "Menubar" => pointer(&document, &needed("menubar-trigger", Some("File")), CLICK)?,
            "Hover Card" => {
                pointer(
                    &document,
                    &needed("hover-card-trigger", None),
                    &[MouseEventType::Move],
                )?;
                // Its 700 ms open delay.
                clock.run(700.0)?;
            }
            _ => return Ok(false),
        }
        // Longer than every transition and animation the pages run.
        clock.run(800.0)?;
        Ok(true)
    }
}

/// `--frame-times`: what one frame costs after hovering, clicking a switch,
/// typing one letter, changing a title, resizing a field and scrolling, split
/// by phase. Each frame does what the window's frame does (begin the frame,
/// build the scene, raster it), then copies the whole frame once, as the
/// software present does.
#[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
mod frame_times {
    use super::*;
    use div::typed_style::Length;
    use div::PhaseTimes;
    use std::time::{Duration, Instant};

    const FRAMES: usize = 60;

    thread_local! {
        /// `--check`: compare every frame with a fresh drawing of it.
        static CHECK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// Every component in both themes on one long page. The sidebar shows one
    /// at a time, which would hide the cost of a full page.
    pub fn everything() -> ViewNode {
        prepare_document();
        let panels = [Theme::LIGHT, Theme::DARK]
            .into_iter()
            .map(|theme| {
                let examples = COMPONENTS
                    .iter()
                    .map(|entry| with_theme(theme, entry.build))
                    .collect::<Vec<_>>();
                view! {
                    <div
                        class={if theme.dark { "dark" } else { "" }}
                        style:display="flex"
                        style:flex-direction="column"
                        style:gap="16px"
                        style:padding="24px"
                        style:background-color={theme.background.color()}
                        style:color={theme.foreground.color()}
                    >
                        {examples}
                    </div>
                }
            })
            .collect::<Vec<_>>();
        view! {
            <div style:font-family="Geist" style:line-height="1.5">{extras()}{panels}</div>
        }
    }

    /// What the components don't show on their own: a box whose colour and
    /// one whose opacity changes with a transition, and a long list in a box
    /// of its own that scrolls.
    fn extras() -> ViewNode {
        let rows = (0..400)
            .map(|index| {
                view! {
                    <div
                        style:height="24px"
                        style:padding-left="8px"
                        style:border-bottom="1px solid #e4e4e7"
                    >
                        {format!("Row {index}")}
                    </div>
                }
            })
            .collect::<Vec<_>>();
        view! {
            <div style:display="flex" style:gap="16px" style:padding="24px">
                <div
                    data-slot="perf-colour"
                    style:width="120px"
                    style:height="40px"
                    style:border-radius="6px"
                    style:background-color="#2563eb"
                    style:transition-property="background-color"
                    style:transition-duration="240ms"
                    style:transition-timing-function="linear"
                ></div>
                <div
                    data-slot="perf-opacity"
                    style:width="120px"
                    style:height="40px"
                    style:border-radius="6px"
                    style:background-color="#db2777"
                    style:opacity="1"
                    style:transition-property="opacity"
                    style:transition-duration="240ms"
                    style:transition-timing-function="linear"
                ></div>
                <div
                    data-slot="perf-list"
                    style:width="320px"
                    style:height="300px"
                    style:overflow-y="auto"
                    style:border="1px solid #e4e4e7"
                >
                    {rows}
                </div>
            </div>
        }
    }

    #[derive(Default, Clone, Copy)]
    struct Frame {
        input: Duration,
        style: Duration,
        layout: Duration,
        paint_recording: Duration,
        scene: Duration,
        other: Duration,
        raster: Duration,
        present: Duration,
        rest: Duration,
    }

    impl Frame {
        fn total(&self) -> Duration {
            self.input
                + self.style
                + self.layout
                + self.paint_recording
                + self.scene
                + self.other
                + self.raster
                + self.present
                + self.rest
        }
    }

    fn find(element: &Element, slot: &str, skip: &mut usize) -> Option<Element> {
        // Closed dialogs, sheets and menus keep their elements without a box.
        if element.get_attribute("data-slot").unwrap().as_deref() == Some(slot)
            && element.get_attribute("disabled").unwrap().is_none()
            && element.bounding_rect().unwrap().is_some()
        {
            if *skip == 0 {
                return Some(element.clone());
            }
            *skip -= 1;
        }
        let mut child = element.first_child().unwrap();
        while let Some(node) = child {
            if let Some(found) = find(&node, slot, skip) {
                return Some(found);
            }
            child = node.next_sibling().unwrap();
        }
        None
    }

    fn center(document: &Document, slot: &str, index: usize) -> (f32, f32) {
        let element = find(&document.body(), slot, &mut { index }).expect("the element");
        let rect = element.bounding_rect().unwrap().expect("a box");
        (
            (rect.x + rect.width / 2.0) as f32,
            (rect.y + rect.height / 2.0) as f32,
        )
    }

    /// Scroll the element into the window, and return its middle there: a
    /// click below the window's edge would hit nothing.
    fn show(document: &Document, time: &mut f64, element: &Element) -> (f32, f32) {
        element
            .scroll_into_view(div::ScrollIntoViewOptions::default())
            .unwrap();
        frame(document, time, || {});
        let rect = element.bounding_rect().unwrap().expect("a box");
        (
            (rect.x + rect.width / 2.0) as f32,
            (rect.y + rect.height / 2.0) as f32,
        )
    }

    fn engine(phases: PhaseTimes) -> Duration {
        phases.style + phases.layout + phases.paint_recording + phases.scene + phases.other
    }

    /// One frame after `input`, as the window draws it.
    fn frame(document: &Document, time: &mut f64, input: impl FnOnce()) -> Frame {
        document.take_phase_times().unwrap();
        let start = Instant::now();
        input();
        let input_done = Instant::now();
        let in_input = document.take_phase_times().unwrap();
        *time += 16.0;
        document.begin_frame(*time).unwrap();
        let begin_done = Instant::now();
        let in_begin = document.take_phase_times().unwrap();
        let bitmap = document.render_to_bitmap().unwrap();
        let render_done = Instant::now();
        let in_render = document.take_phase_times().unwrap();
        // The software present converts every pixel into the window buffer.
        let mut buffer = vec![0u32; (bitmap.width() * bitmap.height()) as usize];
        for (row, line) in bitmap.pixels().chunks(bitmap.stride()).enumerate() {
            let out = &mut buffer[row * bitmap.width() as usize..][..bitmap.width() as usize];
            for (pixel, rgba) in out.iter_mut().zip(line.chunks_exact(4)) {
                *pixel = u32::from(rgba[0]) << 16 | u32::from(rgba[1]) << 8 | u32::from(rgba[2]);
            }
        }
        std::hint::black_box(&buffer);
        let present_done = Instant::now();
        if CHECK.with(std::cell::Cell::get) {
            let fresh = document.render_fresh_to_bitmap().unwrap();
            if fresh.pixels() != bitmap.pixels() {
                let (mut count, mut low, mut high) = (0, (u32::MAX, u32::MAX), (0, 0));
                for (index, (a, b)) in fresh
                    .pixels()
                    .chunks(4)
                    .zip(bitmap.pixels().chunks(4))
                    .enumerate()
                {
                    if a != b {
                        let at = (index * 4 % bitmap.stride()) as u32 / 4;
                        let row = (index * 4 / bitmap.stride()) as u32;
                        count += 1;
                        if count <= 8 {
                            let hit = document
                                .hit_test(at as f32 + 0.5, row as f32 + 0.5)
                                .unwrap();
                            let describe = |e: &Element| {
                                format!(
                                    "{:?} slot {:?} class {:?}",
                                    e.tag_name().ok().flatten(),
                                    e.get_attribute("data-slot").ok().flatten(),
                                    e.get_attribute("class").ok().flatten()
                                )
                            };
                            let parent = hit.as_ref().and_then(|e| e.parent().ok().flatten());
                            println!(
                                "pixel ({at}, {row}) fresh {a:?} retained {b:?} on {:?} in {:?}",
                                hit.as_ref().map(describe),
                                parent.as_ref().map(describe)
                            );
                        }
                        low = (low.0.min(at), low.1.min(row));
                        high = (high.0.max(at), high.1.max(row));
                    }
                }
                panic!(
                    "the retained frame at {time} ms differs from a fresh one in {count} pixels within {low:?}..={high:?}; damage {:?}",
                    document.last_render_damage()
                );
            }
            document.take_phase_times().unwrap();
        }
        let all = [in_input, in_begin, in_render];
        let sum = |field: fn(&PhaseTimes) -> Duration| all.iter().map(field).sum::<Duration>();
        Frame {
            input: (input_done - start).saturating_sub(engine(in_input)),
            style: sum(|p| p.style),
            layout: sum(|p| p.layout),
            paint_recording: sum(|p| p.paint_recording),
            scene: sum(|p| p.scene),
            other: sum(|p| p.other),
            raster: (render_done - begin_done).saturating_sub(engine(in_render)),
            present: present_done - render_done,
            rest: (begin_done - input_done).saturating_sub(engine(in_begin)),
        }
    }

    /// Sum the rows of `name` into one.
    fn merge<'a>(work: &mut Vec<(&'a str, u64, u64, u64)>, name: &'a str) {
        let mut sum = (0, 0, 0);
        work.retain(|row| {
            if row.0 == name {
                sum = (sum.0 + row.1, sum.1 + row.2, sum.2 + row.3);
            }
            row.0 != name
        });
        work.push((name, sum.0, sum.1, sum.2));
    }

    fn median(frames: &mut [Frame], field: fn(&Frame) -> Duration) -> f64 {
        let mut values: Vec<Duration> = frames.iter().map(field).collect();
        values.sort();
        values[values.len() / 2].as_secs_f64() * 1000.0
    }

    pub fn run(app: &HeadlessApp) -> Result<(), Error> {
        let document = app.document().clone();
        document.set_phase_timing(true)?;
        CHECK.with(|check| check.set(std::env::args().any(|argument| argument == "--check")));
        // `--reuse`: replay unchanged parts of the last frame's recording.
        if std::env::args().any(|argument| argument == "--reuse") {
            #[cfg(feature = "testing")]
            document.set_recording_reuse(true)?;
            #[cfg(not(feature = "testing"))]
            panic!("--reuse needs the `testing` feature");
        }
        let mut time = 0.0;
        // Settle the first frames: fonts, layout, the first raster.
        for _ in 0..3 {
            frame(&document, &mut time, || {});
        }
        let mouse = |kind, (x, y): (f32, f32)| {
            document
                .dispatch_mouse_event(kind, x, y, MouseButton::Main, Modifiers::NONE)
                .unwrap()
        };
        // Two buttons side by side, in the window: a point below its edge
        // hovers nothing.
        let first = find(&document.body(), "button", &mut 0).expect("a button");
        show(&document, &mut time, &first);
        let buttons = [
            center(&document, "button", 0),
            center(&document, "button", 1),
        ];
        assert!(
            buttons
                .iter()
                .all(|at| document.hit_test(at.0, at.1).unwrap().is_some()),
            "the buttons are in the window"
        );
        // Work per scenario, which unlike time doesn't depend on the
        // machine's load: (name, frames, tiles, pixels rastered again).
        let mut work: Vec<(&str, u64, u64, u64)> = Vec::new();
        let mut counted = document.raster_stats();
        macro_rules! count {
            ($name:expr) => {{
                let now = document.raster_stats();
                work.push((
                    $name,
                    now.0 - counted.0,
                    now.1 - counted.1,
                    now.2 - counted.2,
                ));
                counted = now;
            }};
        }
        let mut rows: Vec<(&str, Vec<Frame>)> = Vec::new();

        // The pointer rests on each button for 15 frames, as long as its
        // colour transition: a pointer that moves every frame reverses each
        // transition before it shows.
        let mut frames = Vec::new();
        for index in 0..FRAMES {
            frames.push(frame(&document, &mut time, || {
                if index % 15 == 0 {
                    mouse(MouseEventType::Move, buttons[(index / 15) % 2])
                }
            }));
        }
        rows.push(("hover", frames));
        count!("hover");
        #[cfg(feature = "testing")]
        if std::env::args().any(|argument| argument == "--reuse") {
            let report = document.take_recording_reuse_report().unwrap();
            println!("hover reuse: {}", &report[..report.len().min(3000)]);
        }
        frame(&document, &mut time, || {
            mouse(MouseEventType::Move, buttons[0])
        });
        let damage = document.last_render_damage().unwrap_or_default();
        println!(
            "one hover frame: {} damage rects: {:?}",
            damage.len(),
            &damage[..damage.len().min(40)]
        );

        let element = find(&document.body(), "switch", &mut 0).expect("a switch");
        let switch = show(&document, &mut time, &element);
        let state = || element.get_attribute("data-state").unwrap();
        let mut frames = Vec::new();
        for _ in 0..FRAMES {
            let before = state();
            frames.push(frame(&document, &mut time, || {
                mouse(MouseEventType::Down, switch);
                mouse(MouseEventType::Up, switch);
            }));
            assert_ne!(state(), before, "a click turns the switch");
        }
        rows.push(("click a switch", frames));
        count!("click a switch");

        let field = find(&document.body(), "input", &mut 0).expect("a text field");
        let input = show(&document, &mut time, &field);
        frame(&document, &mut time, || {
            mouse(MouseEventType::Down, input);
            mouse(MouseEventType::Up, input);
        });
        let letters = || field.control_value().unwrap().unwrap_or_default().len();
        let before = letters();
        count!("focus");
        let mut frames = Vec::new();
        for _ in 0..FRAMES {
            frames.push(frame(&document, &mut time, || {
                document
                    .dispatch_key_input(
                        KeyEventType::Down,
                        65,
                        Some("a"),
                        Some("a"),
                        Modifiers::NONE,
                    )
                    .unwrap();
                document
                    .dispatch_key_input(KeyEventType::Up, 65, Some("a"), None, Modifiers::NONE)
                    .unwrap();
            }));
        }
        assert_eq!(letters(), before + FRAMES, "each frame types a letter");
        rows.push(("type one letter", frames));
        count!("type one letter");

        // One change each that layout has to follow: a title of another width
        // in a box that keeps its size, and a taller field, which moves all
        // that is below it.
        let title = find(&document.body(), "card-title", &mut 0).expect("a card title");
        show(&document, &mut time, &title);
        let mut frames = Vec::new();
        for index in 0..FRAMES {
            frames.push(frame(&document, &mut time, || {
                title
                    .set_text(["A title", "Another title"][index % 2])
                    .unwrap()
            }));
        }
        rows.push(("change a title", frames));
        count!("change a title");

        show(&document, &mut time, &field);
        let mut frames = Vec::new();
        for index in 0..FRAMES {
            frames.push(frame(&document, &mut time, || {
                let height = Length::px([36.0, 44.0][index % 2]);
                field.set_height(height.into()).unwrap()
            }));
        }
        rows.push(("resize a field", frames));
        count!("resize a field");

        // A menu opens with its motion (150 ms) and closes with its own:
        // every frame of the opening counts.
        let trigger = find(&document.body(), "dropdown-menu-trigger", &mut 0).expect("a menu");
        let at = show(&document, &mut time, &trigger);
        counted = document.raster_stats();
        let key = |key: &str, code| {
            document
                .dispatch_key_input(KeyEventType::Down, code, Some(key), None, Modifiers::NONE)
                .unwrap();
            document
                .dispatch_key_input(KeyEventType::Up, code, Some(key), None, Modifiers::NONE)
                .unwrap();
        };
        let mut frames = Vec::new();
        while frames.len() < FRAMES {
            frames.push(frame(&document, &mut time, || {
                mouse(MouseEventType::Down, at);
                mouse(MouseEventType::Up, at);
            }));
            assert_eq!(
                trigger.get_attribute("data-state").unwrap().as_deref(),
                Some("open"),
                "a click opens the menu"
            );
            for _ in 0..9 {
                frames.push(frame(&document, &mut time, || {}));
            }
            count!("open a menu");
            frame(&document, &mut time, || key("Escape", 27));
            for _ in 0..12 {
                frame(&document, &mut time, || {});
            }
            counted = document.raster_stats();
        }
        frames.truncate(FRAMES);
        rows.push(("open a menu (motion)", frames));
        merge(&mut work, "open a menu");

        // A colour and an opacity transition of 240 ms: 15 frames each, one
        // change every 15 frames.
        for (name, slot, property, values) in [
            (
                "colour transition",
                "perf-colour",
                "background-color",
                ["#16a34a", "#2563eb"],
            ),
            (
                "opacity transition",
                "perf-opacity",
                "opacity",
                ["0.2", "1"],
            ),
        ] {
            let element = find(&document.body(), slot, &mut 0).expect("the box");
            show(&document, &mut time, &element);
            let property = div::typed_style::StyleProperty::from_css_name(property).unwrap();
            counted = document.raster_stats();
            let mut frames = Vec::new();
            for index in 0..FRAMES {
                frames.push(frame(&document, &mut time, || {
                    if index % 15 == 0 {
                        let value = values[(index / 15) % 2];
                        let value = div::typed_style::parse_literal(property, value).unwrap();
                        element.set_property(property, value).unwrap();
                    }
                }));
            }
            rows.push((name, frames));
            count!(name);
        }

        let list = find(&document.body(), "perf-list", &mut 0).expect("the list");
        let over = show(&document, &mut time, &list);
        counted = document.raster_stats();
        let mut frames = Vec::new();
        for index in 0..FRAMES {
            // Down for 40 frames, then back up.
            let delta = if index < 40 { 40.0 } else { -80.0 };
            frames.push(frame(&document, &mut time, || {
                document
                    .dispatch_wheel_event(over.0, over.1, 0.0, delta, Modifiers::NONE)
                    .unwrap()
            }));
        }
        rows.push(("scroll a long list 40px", frames));
        count!("scroll a long list 40px");

        // Dragging the window's edge: 4 px narrower each frame, then wider.
        let mut frames = Vec::new();
        for index in 0..FRAMES {
            let width = SIZE.0
                - 4.0
                    * if index < 30 {
                        index + 1
                    } else {
                        FRAMES - index
                    } as f64;
            frames.push(frame(&document, &mut time, || {
                document
                    .set_viewport(ViewportMetrics::from_logical_size(width, SIZE.1, 1.0).unwrap())
                    .unwrap()
            }));
        }
        document
            .set_viewport(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0).unwrap())
            .unwrap();
        frame(&document, &mut time, || {});
        rows.push(("drag the window's size", frames));
        count!("drag the window's size");

        let mut frames = Vec::new();
        for index in 0..FRAMES {
            let delta = if index % 2 == 0 { 40.0 } else { -40.0 };
            frames.push(frame(&document, &mut time, || {
                document
                    .dispatch_wheel_event(640.0, 450.0, 0.0, delta, Modifiers::NONE)
                    .unwrap()
            }));
        }
        rows.push(("scroll 40px", frames));
        count!("scroll 40px");
        let damage = document.last_render_damage().unwrap_or_default();
        println!(
            "one scroll frame: {} damage rects: {:?}",
            damage.len(),
            &damage[..damage.len().min(40)]
        );
        println!("work per frame | partial frames | tiles | pixels rastered again");
        for (name, partial, tiles, pixels) in &work {
            if *name == "focus" {
                continue;
            }
            let per = |value: u64| value as f64 / FRAMES as f64;
            println!(
                "{name} | {partial} of {FRAMES} | {:.1} | {:.0}",
                per(*tiles),
                per(*pixels)
            );
        }
        println!("font cache {:?}", document.font_cache_stats()?);
        println!(
            "median ms over {FRAMES} frames | total | input | style | layout | paint recording | scene | engine other | raster | present (copy) | frame callbacks and other"
        );
        for (name, frames) in &mut rows {
            let columns: [fn(&Frame) -> Duration; 10] = [
                |f| f.total(),
                |f| f.input,
                |f| f.style,
                |f| f.layout,
                |f| f.paint_recording,
                |f| f.scene,
                |f| f.other,
                |f| f.raster,
                |f| f.present,
                |f| f.rest,
            ];
            let cells: Vec<String> = columns
                .iter()
                .map(|c| format!("{:.2}", median(frames, *c)))
                .collect();
            println!("{name} | {}", cells.join(" | "));
        }
        Ok(())
    }
}

#[cfg(test)]
mod accessibility_tests;
#[cfg(test)]
mod tests {
    mod overview;

    use div::{KeyEventType, Modifiers, MouseButton, MouseEventType};
    include!("palette_tests.rs");
    include!("orca_tests.rs");

    use super::*;

    /// A small page of one component's examples, in the light theme.
    fn page(name: &str) -> (HeadlessApp, Document) {
        let build = COMPONENTS
            .iter()
            .find(|entry| entry.name == name)
            .expect("a component")
            .build;
        let mut app =
            HeadlessApp::new(ViewportMetrics::from_logical_size(800.0, 600.0, 1.0).unwrap())
                .unwrap();
        app.mount(move || {
            prepare_document();
            with_theme(Theme::LIGHT, build)
        })
        .unwrap();
        let document = app.document().clone();
        document.update_all().unwrap();
        (app, document)
    }

    /// A window that showed a component's examples leaves nothing in memory.
    #[test]
    fn every_component_goes_with_its_window() {
        let mut kept = Vec::new();
        for entry in COMPONENTS {
            let (app, document) = page(entry.name);
            document.advance_time_by(1000.0).unwrap();
            document.update_all().unwrap();
            let root = document.document_element().downgrade();
            drop((document, app));
            if root.upgrade().is_some() {
                kept.push(entry.name);
            }
        }
        assert!(kept.is_empty(), "still in memory: {kept:?}");
    }

    /// The colors, borders, shadows and corners of the components' elements
    /// and icons below `element`. The gallery's own boxes are left out: they
    /// write the colors of `current_theme()`.
    fn looks(element: &Element, found: &mut Vec<String>) {
        let slot = element.get_attribute("data-slot").unwrap();
        let name = element.local_name().unwrap();
        if slot.is_some() || name.as_deref() == Some("svg") {
            let style = element.computed_style().unwrap();
            found.push(format!(
                "{name:?} {slot:?} {:?}",
                (
                    (style.color, style.background_color),
                    (style.border_top_color, style.border_right_color),
                    (style.border_bottom_color, style.border_left_color),
                    (style.border_top_left_radius, style.border_top_right_radius),
                    (
                        style.border_bottom_left_radius,
                        style.border_bottom_right_radius
                    ),
                    (style.outline_color(), &style.box_shadow),
                    (style.fill(), style.stroke()),
                )
            ));
        }
        let mut child = element.first_child().unwrap();
        while let Some(node) = child {
            looks(&node, found);
            child = node.next_sibling().unwrap();
        }
    }

    /// Every component, mounted on a light page: with the class `dark` on
    /// the root, and without it again, each of its parts looks as in one
    /// built with that theme.
    #[test]
    fn every_component_follows_the_pages_class() {
        fn mount(build: impl FnOnce() -> ViewNode) -> Document {
            let document = Document::new(800, 600).unwrap();
            div::with_document(&document, || {
                prepare_document();
                create_scope(|| div::mount_view(&document.body(), build()));
            });
            document
        }
        fn settled(document: &Document) -> Vec<String> {
            document.update_all().unwrap();
            // Longer than every transition.
            document.advance_time_by(1000.0).unwrap();
            document.update_all().unwrap();
            let mut found = Vec::new();
            looks(&document.body(), &mut found);
            found
        }
        let mut differences = Vec::new();
        for entry in COMPONENTS {
            // It keeps its toaster's theme itself; `toasts_follow_the_page`
            // in the components' tests has it.
            if entry.name == "Toast" {
                continue;
            }
            let followed = mount(entry.build);
            let root = followed.document_element();
            let light = settled(&followed);
            root.add_class("dark").unwrap();
            let dark = settled(&followed);
            root.remove_class("dark").unwrap();
            let again = settled(&followed);
            for (name, theme, seen) in [
                ("light", Theme::LIGHT, light),
                ("dark", Theme::DARK, dark),
                ("light again", Theme::LIGHT, again),
            ] {
                let page = mount(|| with_theme(theme, entry.build));
                if theme.dark {
                    // For the gallery's own `var(--border)`.
                    page.document_element().add_class("dark").unwrap();
                }
                let built = settled(&page);
                assert!(!built.is_empty(), "{}", entry.name);
                assert_eq!(seen.len(), built.len(), "{} {name}", entry.name);
                for (seen, built) in seen.iter().zip(&built) {
                    if seen != built {
                        differences.push(format!("{} {name}:\n  {seen}\n  {built}", entry.name));
                    }
                }
            }
        }
        assert!(
            differences.is_empty(),
            "{} differ:\n{}",
            differences.len(),
            differences.join("\n")
        );
    }

    /// Move to the middle of `element`, press and release.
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
        document.update_all().unwrap();
    }

    fn key(document: &Document, key: div::Key) {
        for kind in [KeyEventType::Down, KeyEventType::Up] {
            document
                .dispatch_key(kind, key, Modifiers::NONE, false)
                .unwrap();
        }
        document.update_all().unwrap();
    }

    fn is_open(content: &Element) -> bool {
        content.backdrop_style().unwrap().is_some()
    }

    /// Let the open and close animations end: the longest, the sheet's
    /// opening, takes 500 ms.
    fn end_motion(document: &Document) {
        document.update_all().unwrap();
        let start = document.get_time().unwrap();
        for frame in 1..=32 {
            document
                .begin_frame(start + 16.0 * f64::from(frame))
                .unwrap();
        }
    }

    /// The whole gallery: the sidebar lists every component, and choosing
    /// one shows its examples in the light and the dark panel; the theme
    /// switch hides a panel.
    #[test]
    fn every_component_shows_in_both_themes() {
        let mut app =
            HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0).unwrap())
                .unwrap();
        app.mount(application_view).unwrap();
        let document = app.document().clone();
        document.update_all().unwrap();
        let mut items = Vec::new();
        all_slots(&document.body(), "gallery-nav-item", &mut items);
        let names = items
            .iter()
            .map(|item| item.text_content().unwrap())
            .collect::<Vec<_>>();
        let expected = COMPONENTS
            .iter()
            .map(|entry| entry.name)
            .collect::<Vec<_>>();
        assert_eq!(names, expected);
        let panels = ["Light", "Dark"].map(|name| {
            find(&document.body(), &|element| {
                element.get_attribute("data-panel").unwrap().as_deref() == Some(name)
            })
            .expect("a panel")
        });
        for (item, entry) in items.iter().zip(COMPONENTS) {
            // The sidebar scrolls once its list is taller than the window.
            item.scroll_into_view(div::ScrollIntoViewOptions::default())
                .unwrap();
            document.update_all().unwrap();
            click(&document, item);
            for panel in &panels {
                let text = panel.text_content().unwrap();
                assert!(text.starts_with(entry.name), "{} in {text:?}", entry.name);
                let slots = text_slots(panel);
                for slot in entry.slots {
                    assert!(
                        slots.contains(&slot.to_string()),
                        "{}: no {slot} in {slots:?}",
                        entry.name
                    );
                }
            }
        }
        let mut themes = Vec::new();
        all_slots(&document.body(), "gallery-theme", &mut themes);
        let shows = |panel: &Element| {
            panel
                .bounding_rect()
                .unwrap()
                .is_some_and(|rect| rect.width > 0.0)
        };
        assert!(shows(&panels[0]) && shows(&panels[1]));
        themes[2]
            .scroll_into_view(div::ScrollIntoViewOptions::default())
            .unwrap();
        document.update_all().unwrap();
        let sidebar = themes[0]
            .parent()
            .unwrap()
            .unwrap()
            .parent()
            .unwrap()
            .unwrap();
        let background = |element: &Element| element.computed_style().unwrap().background_color;
        assert_eq!(background(&sidebar), Theme::LIGHT.muted.color());
        click(&document, &themes[2]);
        assert!(!shows(&panels[0]) && shows(&panels[1]), "Dark only");
        assert_eq!(
            background(&sidebar),
            Theme::DARK.muted.color(),
            "the sidebar turns dark"
        );
        assert_eq!(
            themes[2].computed_style().unwrap().color,
            Theme::DARK.foreground.color()
        );
        click(&document, &themes[1]);
        assert!(shows(&panels[0]) && !shows(&panels[1]), "Light only");
        assert_eq!(background(&sidebar), Theme::LIGHT.muted.color());
    }

    /// A label belongs to the control beside it, in each theme's panel.
    #[test]
    fn a_label_clicks_the_control_beside_it() {
        for (name, control) in [("Checkbox", "checkbox"), ("Switch", "switch")] {
            let index = COMPONENTS
                .iter()
                .position(|entry| entry.name == name)
                .expect("a component");
            let mut app =
                HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0).unwrap())
                    .unwrap();
            app.mount(move || gallery(index, Themes::Both)).unwrap();
            let document = app.document().clone();
            document.update_all().unwrap();
            for theme in ["Light", "Dark"] {
                let panel = find(&document.body(), &|element| {
                    element.get_attribute("data-panel").unwrap().as_deref() == Some(theme)
                })
                .expect("a panel");
                let control = first_slot(&panel, control).expect("a control");
                let checked = || control.get_attribute("aria-checked").unwrap();
                assert_eq!(checked().as_deref(), Some("false"));
                click(&document, &first_slot(&panel, "label").expect("a label"));
                assert_eq!(checked().as_deref(), Some("true"), "{name}, {theme}");
            }
        }
    }

    /// Clicking a button updates the count below the buttons.
    #[test]
    fn clicking_a_button_counts() {
        let (_app, document) = page("Button");
        let button = first_slot(&document.body(), "button").expect("a button");
        click(&document, &button);
        let text = document.body().text_content().unwrap();
        assert!(text.contains("Clicks: 1"), "{text:?}");
    }

    /// The profile dialog opens from its trigger over a backdrop, and its
    /// cancel button closes it.
    #[test]
    fn the_profile_dialog_opens_and_cancels() {
        let (_app, document) = page("Dialog");
        let trigger = first_slot(&document.body(), "dialog-trigger").expect("a trigger");
        let content = first_slot(&document.body(), "dialog-content").expect("a dialog");
        click(&document, &trigger);
        assert!(is_open(&content), "open");
        let cancel = first_slot(&content, "dialog-close").expect("a cancel button");
        assert_eq!(cancel.text_content().unwrap(), "Cancel");
        click(&document, &cancel);
        assert!(is_open(&content), "closing: it zooms out first");
        end_motion(&document);
        assert!(!is_open(&content), "closed");
    }

    /// The first alert dialog and the first sheet open from their triggers;
    /// Escape closes them.
    #[test]
    fn the_alert_dialog_and_the_sheet_open_and_close() {
        for (name, trigger, content) in [
            (
                "Alert Dialog",
                "alert-dialog-trigger",
                "alert-dialog-content",
            ),
            ("Sheet", "sheet-trigger", "sheet-content"),
        ] {
            let (_app, document) = page(name);
            let trigger = first_slot(&document.body(), trigger).expect("a trigger");
            let content = first_slot(&document.body(), content).expect("a content");
            click(&document, &trigger);
            assert!(is_open(&content), "{name} open");
            key(&document, div::Key::Escape);
            assert!(is_open(&content), "{name} closing");
            end_motion(&document);
            assert!(!is_open(&content), "{name} closed");
        }
    }

    /// The dropdown menu's trigger opens the menu, and choosing an item
    /// closes it and runs the item's action.
    #[test]
    fn the_dropdown_menu_opens_and_chooses() {
        let (_app, document) = page("Dropdown Menu");
        document.accessibility_update().unwrap();
        assert!(first_slot(&document.body(), "dropdown-menu-content").is_none());
        let trigger =
            first_slot(&document.body(), "dropdown-menu-trigger").expect("a menu trigger");
        click(&document, &trigger);
        let item = first_slot(&document.body(), "dropdown-menu-item").expect("an open menu");
        assert_eq!(item.text_content().unwrap(), "Profile⇧⌘P");
        click(&document, &item);
        end_motion(&document);
        assert!(first_slot(&document.body(), "dropdown-menu-content").is_none());
        let text = document.body().text_content().unwrap();
        assert!(text.contains("Chosen: Profile"), "{text:?}");
        assert!(document
            .accessibility_update()
            .unwrap()
            .nodes
            .iter()
            .any(|(_, node)| node.value() == Some("Profile chosen")));
    }

    /// The submenu opens from its trigger and its item chooses.
    #[test]
    fn the_dropdown_submenu_opens_and_chooses() {
        let (_app, document) = page("Dropdown Menu");
        let trigger =
            first_slot(&document.body(), "dropdown-menu-trigger").expect("a menu trigger");
        click(&document, &trigger);
        let sub_trigger =
            first_slot(&document.body(), "dropdown-menu-sub-trigger").expect("a submenu trigger");
        click(&document, &sub_trigger);
        let email = slot_with_text(&document.body(), "dropdown-menu-item", "Email")
            .expect("an open submenu");
        click(&document, &email);
        end_motion(&document);
        assert!(first_slot(&document.body(), "dropdown-menu-content").is_none());
        assert!(first_slot(&document.body(), "dropdown-menu-sub-content").is_none());
        let text = document.body().text_content().unwrap();
        assert!(text.contains("Chosen: Email"), "{text:?}");
    }

    /// The first select opens from the keyboard on its first option, and
    /// Enter chooses it and shows it in the trigger.
    #[test]
    fn the_select_opens_and_chooses() {
        let (_app, document) = page("Select");
        let trigger = first_slot(&document.body(), "select-trigger").expect("a select");
        assert_eq!(trigger.text_content().unwrap(), "Theme");
        trigger.focus().unwrap();
        key(&document, div::Key::Enter);
        let item = first_slot(&document.body(), "select-item").expect("an open list");
        assert!(item.has_focus().unwrap(), "the first option takes focus");
        key(&document, div::Key::Enter);
        end_motion(&document);
        assert!(first_slot(&document.body(), "select-content").is_none());
        assert_eq!(trigger.text_content().unwrap(), "Light");
    }

    /// Hovering the tooltip demo's trigger shows "Add to library".
    #[test]
    fn hovering_shows_the_tooltip() {
        let (_app, document) = page("Tooltip");
        let trigger = slot_with_text(&document.body(), "button", "Hover").expect("the trigger");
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
    }

    /// The scroll bars follow the page's theme, and the toaster sits at the
    /// bottom right unless both panels show. Choosing another theme changes
    /// both.
    #[test]
    fn the_theme_sets_the_scroll_bars_and_the_toaster() {
        let toast = COMPONENTS
            .iter()
            .position(|entry| entry.name == "Toast")
            .expect("the toast page");
        let mut app =
            HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0).unwrap())
                .unwrap();
        app.mount(move || gallery(toast, Themes::Both)).unwrap();
        let document = app.document().clone();
        document.update_all().unwrap();
        let is_dark = |element: &Element| {
            let scheme = element.computed_style().unwrap().color_scheme.clone();
            (scheme.light, scheme.dark) == (false, true)
        };
        let slot_with = |parent: &Element, name: &str, value: &str| {
            find(parent, &|element| {
                element.get_attribute(name).unwrap().as_deref() == Some(value)
            })
        };
        let look = |name: &str| {
            let panel = slot_with(&document.body(), "data-panel", name).expect("a panel");
            let region = slot_with(&panel, "data-slot", "sonner").expect("a toaster");
            let position = region.get_attribute("data-position").unwrap().unwrap();
            (is_dark(&panel), position)
        };
        let root = document.document_element();
        assert_eq!(look("Light"), (false, "bottom-left".to_owned()));
        assert_eq!(look("Dark"), (true, "bottom-right".to_owned()));
        assert!(!is_dark(&root));
        for (name, dark) in [("Light", false), ("Dark", true)] {
            let button = slot_with_text(&document.body(), "gallery-theme", name).unwrap();
            click(&document, &button);
            document.update_all().unwrap();
            assert_eq!(look(name), (dark, "bottom-right".to_owned()));
            assert_eq!(is_dark(&root), dark);
        }
    }

    /// Pressing "Default" raises a toast.
    #[test]
    fn pressing_default_raises_a_toast() {
        let (_app, document) = page("Toast");
        let button = slot_with_text(&document.body(), "button", "Default").expect("a button");
        click(&document, &button);
        let toast = slot_with_text(&document.body(), "toast-title", "Event has been created.")
            .expect("a toast");
        assert!(toast.is_connected().unwrap());
    }

    fn find(element: &Element, test: &dyn Fn(&Element) -> bool) -> Option<Element> {
        if test(element) {
            return Some(element.clone());
        }
        let mut child = element.first_child().unwrap();
        while let Some(node) = child {
            if let Some(found) = find(&node, test) {
                return Some(found);
            }
            child = node.next_sibling().unwrap();
        }
        None
    }

    fn first_slot(element: &Element, slot: &str) -> Option<Element> {
        find(element, &|element| {
            element.get_attribute("data-slot").unwrap().as_deref() == Some(slot)
        })
    }

    fn slot_with_text(element: &Element, slot: &str, text: &str) -> Option<Element> {
        find(element, &|element| {
            element.get_attribute("data-slot").unwrap().as_deref() == Some(slot)
                && element.text_content().unwrap().trim() == text
        })
    }

    fn all_slots(element: &Element, slot: &str, found: &mut Vec<Element>) {
        if element.get_attribute("data-slot").unwrap().as_deref() == Some(slot) {
            found.push(element.clone());
        }
        let mut child = element.first_child().unwrap();
        while let Some(node) = child {
            all_slots(&node, slot, found);
            child = node.next_sibling().unwrap();
        }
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
}
