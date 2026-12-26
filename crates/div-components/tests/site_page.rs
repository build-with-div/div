//! The Rust samples of the website's pages about the components
//! (`components.mdx` and `docs/guides/shadcn.mdx` in
//! `site/src/content/docs`): each is a part of this file, so it compiles, and
//! the views build. The tests below use the ones that do something.

// Components have names like types, and the page shows whole functions.
#![allow(non_snake_case)]

use std::rc::Rc;

use div::prelude::*;
use div::testing::TestApp;
use div::ColorScheme;
use div_components::primitives::{
    DialogOptions, DialogState, SelectOptions, SelectState, SwitchOptions, SwitchState,
};
use div_components::*;

#[path = "../../divui/tests/support/page_samples.rs"]
#[allow(dead_code)]
mod page_samples;

/// What the page tells an app to import.
#[allow(unused_imports)]
mod imports {
    use div::prelude::*;
    use div_components::*;
}

use page_samples::{is_part_of, pages, rust_blocks};

#[rustfmt::skip]
fn root() -> ViewNode {
    let document = current_document();
    document.set_style_preset(PRESET).expect("the preset is valid");
    register_fonts(&document).expect("the bundled fonts are valid");
    view! {
        <main style:padding="24px">
            <Button>"Save"</Button>
        </main>
    }
}

fn dark() -> ViewNode {
    with_theme(Theme::DARK, badge)
}

fn export() {}

fn button() -> ViewNode {
    view! {
        <Button variant={ButtonVariant::Outline} size={ButtonSize::Sm}
                on:click={move |_| export()}>
            "Export"
        </Button>
    }
}

fn badge() -> ViewNode {
    view! { <Badge variant={BadgeVariant::Secondary}>"Live"</Badge> }
}

fn card() -> ViewNode {
    view! {
        <Card css={&[("width", "320px")]}>
            <CardHeader>
                <CardTitle>"Notifications"</CardTitle>
                <CardDescription>"You have 3 unread messages."</CardDescription>
            </CardHeader>
            <CardContent>"Build finished"</CardContent>
        </Card>
    }
}

fn label_and_separator() -> ViewNode {
    view! {
        <Label>"Div"</Label>
        <Separator orientation={Orientation::Horizontal} />
    }
}

fn wide_button() -> ViewNode {
    view! {
        <Button ref={|button: &Element| {
            button.apply_style(&style!("width: 100%")).expect("a button takes a style");
        }}>
            "Continue"
        </Button>
    }
}

fn name_field(name: Signal<String>) -> ViewNode {
    let field = create_node_ref();
    create_effect(move || {
        if let Some(input) = field.get() {
            input
                .set_control_value(&name.get())
                .expect("a text field takes a value");
        }
    });
    view! {
        <Input input_type={"text"} ref={field} on:input={move |event: &Event| {
            let input = event.target().expect("an input event has a target");
            name.set(input.control_value().ok().flatten().unwrap_or_default());
        }} />
    }
}

fn notify_switch(notify: Signal<bool>) -> ViewNode {
    let switch = SwitchState::new(SwitchOptions {
        checked: Some(notify),
        on_checked_change: Some(Rc::new(move |on| notify.set(on))),
        ..Default::default()
    });
    view! {
        <div style:display="flex" style:gap="8px">
            <Switch state={switch} id="notify" />
            <Label html_for="notify">"Notify me"</Label>
        </div>
    }
}

fn role_select(role: Signal<Option<String>>) -> ViewNode {
    let select = SelectState::new(SelectOptions {
        value: Some(role),
        on_value_change: Some(Rc::new(move |next| role.set(next))),
        ..Default::default()
    });
    view! {
        <Select state={select}>
            <SelectTrigger width="180px"><SelectValue placeholder="Role" /></SelectTrigger>
            <SelectContent>
                <SelectItem value="editor">"Editor"</SelectItem>
                <SelectItem value="viewer">"Viewer"</SelectItem>
            </SelectContent>
        </Select>
    }
}

fn invite_form(invite: impl Fn(&str) + 'static) -> ViewNode {
    let form = FormState::new(move |data| invite(data.get("email").unwrap_or_default()));
    let at_work = validate(|email, _| {
        (!email.ends_with("@example.com")).then(|| "Use a work address.".to_owned())
    });
    view! {
        <Form state={form}>
            <Field name="email" validate={at_work}>
                <FieldLabel>"Email"</FieldLabel>
                <Input input_type={"email"} placeholder={"ada@example.com"} required=true />
                <FieldDescription>"They get a link to join."</FieldDescription>
                <FieldError />
            </Field>
            <Button>"Invite"</Button>
        </Form>
    }
}

fn rename_dialog(name: Signal<String>) -> ViewNode {
    let dialog = DialogState::new(DialogOptions::default());
    let opened = dialog.clone();
    let form = FormState::new(move |data| {
        name.set(data.get("name").unwrap_or_default().to_owned());
        opened.set_open(false);
    });
    view! {
        <Dialog state={dialog}>
            <DialogTrigger variant={ButtonVariant::Outline}>"Rename"</DialogTrigger>
            <DialogContent>
                <DialogHeader>
                    <DialogTitle>"Rename the project"</DialogTitle>
                    <DialogDescription>"Everyone sees the new name."</DialogDescription>
                </DialogHeader>
                <Form state={form}>
                    <Field name="name">
                        <FieldLabel>"New name"</FieldLabel>
                        <Input input_type={"text"} required=true />
                        <FieldError />
                    </Field>
                    <DialogFooter>
                        <DialogClose variant={ButtonVariant::Outline}>"Cancel"</DialogClose>
                        <Button>"Save"</Button>
                    </DialogFooter>
                </Form>
            </DialogContent>
        </Dialog>
    }
}

#[derive(Clone)]
struct Invoice {
    id: u32,
    status: String,
    amount: String,
}

const RIGHT: &[(&str, &str)] = &[("text-align", "right")];

fn invoice_table(invoices: Signal<Vec<Invoice>>) -> ViewNode {
    view! {
        <Table>
            <TableHeader>
                <TableRow selected={None}>
                    <TableHead css={&[]}>"Invoice"</TableHead>
                    <TableHead css={&[]}>"Status"</TableHead>
                    <TableHead css={RIGHT}>"Amount"</TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                {For(
                    move || invoices.get(),
                    |invoice| invoice.id,
                    |Invoice { id, status, amount }| view! {
                        <TableRow selected={None}>
                            <TableCell css={&[]}>{format!("INV-{id}")}</TableCell>
                            <TableCell css={&[]}>{status}</TableCell>
                            <TableCell css={RIGHT}>{amount}</TableCell>
                        </TableRow>
                    },
                )}
            </TableBody>
        </Table>
    }
}

fn save_with_toast() -> ViewNode {
    view! {
        <Button on:click={move |_| {
            toast(ToastOptions::new("Saved").description("The file is on disk."));
        }}>
            "Save"
        </Button>
        <Toaster />
    }
}

fn icon_buttons() -> ViewNode {
    view! {
        <Button variant={ButtonVariant::Ghost} size={ButtonSize::Icon} label="Search">
            <LucideIcon icon={Icon::Search} />
        </Button>
        <Button variant={ButtonVariant::Outline}><BarsIcon />"Report"</Button>
    }
}

#[component]
fn BarsIcon() -> ViewNode {
    view! {
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor"
             stroke-width="2" stroke-linecap="round" aria-hidden="true">
            <path d="M5 21v-6M12 21V3M19 21v-10" />
        </svg>
    }
}

fn dark_mode_switch() -> ViewNode {
    let document = current_document();
    let system = document.color_scheme().expect("the document has a scheme");
    let dark = create_signal(system == ColorScheme::Dark);
    let page = document.document_element();
    create_effect(move || {
        let changed = if dark.get() {
            page.add_class("dark")
        } else {
            page.remove_class("dark")
        };
        changed.expect("the page takes a class");
    });
    let switch = SwitchState::new(SwitchOptions {
        checked: Some(dark),
        on_checked_change: Some(Rc::new(move |on| dark.set(on))),
        ..Default::default()
    });
    view! {
        <label style:display="flex" style:gap="8px">"Dark mode" <Switch state={switch} /></label>
    }
}

stylesheet!(brand {
    :root { --primary: rgb(37, 99, 235); --primary-foreground: white; --radius: 0.5rem }
    .dark { --primary: rgb(96, 165, 250); --primary-foreground: black }
});

fn branded() -> ViewNode {
    current_document()
        .adopt_stylesheet(&brand::SHEET)
        .expect("the sheet is valid");
    view! { <Button>"Save"</Button> }
}

// The page of `docs/guides/shadcn.mdx`.

stylesheet!(team_sheet {
    .members { display: flex; flex-direction: column; gap: 16px; padding: 24px }
    .member { display: flex; align-items: center; gap: 8px }
    .email { flex-grow: 1; font-size: 14px; line-height: calc(1.25 / 0.875); color: var(--muted-foreground) }
    @media (width >= 48rem) { .members { padding: 48px } }
});

#[derive(Clone)]
struct Member {
    email: String,
    admin: bool,
}

fn team_page() -> ViewNode {
    current_document()
        .adopt_stylesheet(&team_sheet::SHEET)
        .expect("the sheet is valid");
    let members = create_signal(vec![Member {
        email: "ada@example.com".into(),
        admin: true,
    }]);
    let remove = move |email: &str| members.update(|all| all.retain(|one| one.email != email));
    view! {
        <Card css={&[]}>
            <CardHeader>
                <CardTitle>"Team"</CardTitle>
                <CardDescription>{format!("People: {}", members.with(Vec::len))}</CardDescription>
            </CardHeader>
            <CardContent>
                <div class="members">
                    {For(
                        move || members.get(),
                        |member| member.email.clone(),
                        move |Member { email, admin }| {
                            let own = email.clone();
                            view! {
                                <div class="member">
                                    <span class="email">{email}</span>
                                    {admin.then(|| view! { <Badge>"Admin"</Badge> })}
                                    <Button variant={ButtonVariant::Ghost} size={ButtonSize::Icon}
                                            label="Remove" on:click={move |_| remove(&own)}>
                                        <LucideIcon icon={Icon::X} />
                                    </Button>
                                </div>
                            }
                        },
                    )}
                    {Show(
                        move || members.with(Vec::is_empty),
                        || ViewNode::Empty,
                        || view! { <p>"Nobody is here yet."</p> },
                    )}
                </div>
            </CardContent>
        </Card>
    }
}

/// The pages whose samples are here, by the end of their path.
const PAGES: [&str; 2] = ["components.mdx", "/guides/shadcn.mdx"];

#[test]
fn every_rust_sample_of_the_pages_is_in_this_file() {
    let source = [include_str!("site_page.rs").to_owned()];
    let pages = pages();
    for name in PAGES {
        let page = pages.iter().find(|(page, _)| page.ends_with(name));
        let samples = rust_blocks(&page.unwrap_or_else(|| panic!("no page {name}")).1);
        assert!(!samples.is_empty(), "{name} has no sample");
        for (line, sample) in samples {
            assert!(
                is_part_of(&sample, &source),
                "{name}:{line} is not in site_page.rs:\n{sample}"
            );
        }
    }
}

#[test]
fn the_views_of_the_page_have_a_box() {
    let views = [
        root,
        dark,
        button,
        badge,
        card,
        label_and_separator,
        wide_button,
        icon_buttons,
        branded,
        team_page,
    ];
    for view in views {
        let document = Document::new(480, 320).unwrap();
        mount_view(&document.body(), div::with_document(&document, view));
        let first = document.body().first_child().unwrap().unwrap();
        assert!(first.bounding_rect().unwrap().unwrap().height > 0.0);
    }
}

/// A headless app with the components' preset.
fn app(view: impl FnOnce() -> ViewNode + 'static) -> TestApp {
    TestApp::new(LogicalSize::new(480.0, 400.0))
        .style_preset(PRESET)
        .mount(view)
}

/// A signal that a test reads: signals belong to the thread, so one made
/// outside the app outlives it.
fn signal<T: Clone + 'static>(value: T) -> Signal<T> {
    create_signal(value)
}

#[test]
fn a_field_shows_and_changes_its_signal() {
    let name = signal("Ada".to_owned());
    let mut app = app(move || name_field(name));
    let input = app.document().elements_of_kind(ElementTag::Input).unwrap()[0].clone();
    assert_eq!(input.control_value().unwrap().as_deref(), Some("Ada"));
    app.click(&input);
    app.press(Key::End);
    app.type_text(" L");
    assert_eq!(name.get(), "Ada L");
    name.set("Grace".to_owned());
    app.run_until_idle();
    assert_eq!(input.control_value().unwrap().as_deref(), Some("Grace"));
}

#[test]
fn a_switch_writes_the_signal_through_its_callback() {
    let notify = signal(false);
    let mut app = app(move || notify_switch(notify));
    app.click(&app.by_text("Notify me"));
    assert!(notify.get());
}

#[test]
fn a_select_writes_the_signal_through_its_callback() {
    let role = signal(None);
    let mut app = app(move || role_select(role));
    app.click(&app.by_text("Role"));
    app.press(Key::ArrowDown);
    app.press(Key::Enter);
    assert!(role.get().is_some());
}

#[test]
fn a_form_calls_back_only_when_its_fields_are_valid() {
    let invited = signal(String::new());
    let mut app = app(move || invite_form(move |email| invited.set(email.to_owned())));
    app.click(&app.by_text("Invite"));
    assert_eq!(invited.get(), "");
    let input = app.document().elements_of_kind(ElementTag::Input).unwrap()[0].clone();
    app.click(&input);
    app.type_text("ada@example.org");
    app.find_by_text("Use a work address.");
    app.press(Key::Enter);
    assert_eq!(invited.get(), "");
    app.click(&input);
    app.press(Key::End);
    for _ in 0..3 {
        app.press(Key::Backspace);
    }
    app.type_text("com");
    app.press(Key::Enter);
    assert_eq!(invited.get(), "ada@example.com");
}

#[test]
fn a_dialog_closes_when_its_form_is_sent() {
    let name = signal("Old".to_owned());
    let mut app = app(move || rename_dialog(name));
    app.click(&app.by_text("Rename"));
    app.advance_frames(20, 16.0);
    let input = app.document().elements_of_kind(ElementTag::Input).unwrap()[0].clone();
    app.click(&input);
    app.type_text("New");
    let is_open = |element: &Element| element.get_attribute("open").unwrap().is_some();
    let dialog = std::iter::successors(Some(input.clone()), |one| one.parent().unwrap())
        .find(is_open)
        .expect("an open dialog around the field");
    app.click(&app.by_text("Save"));
    app.advance_frames(20, 16.0);
    assert_eq!(name.get(), "New");
    assert!(!is_open(&dialog));
    // The closed dialog keeps what was typed, as the page says.
    assert_eq!(input.control_value().unwrap().as_deref(), Some("New"));
}

#[test]
fn a_table_has_a_row_for_each_invoice() {
    let invoices = signal(vec![Invoice {
        id: 1,
        status: "Paid".to_owned(),
        amount: "$250.00".to_owned(),
    }]);
    let mut app = app(move || invoice_table(invoices));
    app.find_by_text("INV-1");
    invoices.update(|all| {
        all.push(Invoice {
            id: 2,
            status: "Open".to_owned(),
            amount: "$80.00".to_owned(),
        })
    });
    app.run_until_idle();
    app.find_by_text("INV-2");
}

#[test]
fn a_click_raises_a_toast() {
    let mut app = app(save_with_toast);
    app.click(&app.by_text("Save"));
    app.find_by_text("The file is on disk.");
}

#[test]
fn the_switch_puts_dark_on_the_page() {
    let mut app = app(dark_mode_switch);
    let page = app.document().document_element();
    assert!(!page.has_class("dark").unwrap());
    app.click(&app.by_text("Dark mode"));
    assert!(page.has_class("dark").unwrap());
}

#[test]
fn a_removed_member_leaves_the_empty_state() {
    let mut app = app(team_page);
    app.find_by_text("People: 1");
    let remove = app.document().elements_of_kind(ElementTag::Button).unwrap()[0].clone();
    app.click(&remove);
    app.find_by_text("Nobody is here yet.");
}
