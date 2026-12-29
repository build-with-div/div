//! Sign up: a form of styled components that checks its fields.
//!
//! Press "Create account" on the empty form to see each field's error and the
//! focus go to the first one. The errors go away as the fields are filled in.
//! A form that passes shows what it sends. The address `taken@example.com`
//! shows an error that a server would find.

// A release build with a window opens no console on Windows.
#![cfg_attr(
    all(feature = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

use std::rc::Rc;

use div::prelude::*;
use div_components::primitives::{
    CheckboxOptions, CheckboxState, RadioGroupOptions, RadioGroupState, SelectOptions, SelectState,
    SwitchOptions, SwitchState,
};
use div_components::*;

/// The countries that the select offers.
const COUNTRIES: [(&str, &str); 4] = [
    ("br", "Brazil"),
    ("fr", "France"),
    ("jp", "Japan"),
    ("us", "United States"),
];

/// The fonts, and the body's font, which the select's list inherits.
fn prepare_document() {
    let document = current_document();
    register_fonts(&document).expect("register the bundled fonts");
    for (name, value) in [
        ("font-family", "Geist"),
        ("line-height", "1.5"),
        ("margin-top", "0px"),
        ("margin-right", "0px"),
        ("margin-bottom", "0px"),
        ("margin-left", "0px"),
    ] {
        let property = div::typed_style::StyleProperty::from_css_name(name).expect("a property");
        let value = div::typed_style::parse_literal(property, value).expect("a value");
        document
            .body()
            .set_property(property, value)
            .expect("style the body");
    }
}

/// The sign-up form. `on_account` receives the data of a valid one, and may
/// refuse it with an error for a field.
fn sign_up_form(
    on_account: impl Fn(&FormData) -> Result<(), (String, String)> + 'static,
) -> ViewNode {
    // The callback names the form that it belongs to.
    let own: Rc<std::cell::OnceCell<FormState>> = Rc::default();
    let this = own.clone();
    let form = FormState::new(move |data| {
        if let (Err((field, error)), Some(form)) = (on_account(&data), this.get()) {
            form.set_error(&field, Some(error));
        }
    });
    let _ = own.set(form.clone());

    let country = SelectState::new(SelectOptions {
        required: true,
        ..Default::default()
    });
    let plan = RadioGroupState::new(RadioGroupOptions {
        default_value: Some("free".to_owned()),
        ..Default::default()
    });
    let news = SwitchState::new(SwitchOptions::default());
    let terms = CheckboxState::new(CheckboxOptions {
        required: true,
        ..Default::default()
    });
    let same_password = validate(|value, data| {
        (data.get("password") != Some(value)).then(|| "The passwords are not the same.".to_owned())
    });

    view! {
        <Form state={form}>
            <Field name="name">
                <FieldLabel>"Name"</FieldLabel>
                <Input input_type={"text"} placeholder={"Ada Lovelace"} required={true} />
                <FieldError />
            </Field>
            <Field name="email" invalid_message={"Please enter an email address."}>
                <FieldLabel>"Email"</FieldLabel>
                <Input input_type={"email"} placeholder={"ada@example.com"} required={true} />
                <FieldDescription>"We send a link to confirm it."</FieldDescription>
                <FieldError />
            </Field>
            <Field name="password" invalid_message={"Please use at least 8 characters."}>
                <FieldLabel>"Password"</FieldLabel>
                <Input input_type={"password"} required={true} min_length={8} />
                <FieldDescription>"At least 8 characters."</FieldDescription>
                <FieldError />
            </Field>
            <Field name="repeat" validate={same_password}>
                <FieldLabel>"Repeat the password"</FieldLabel>
                <Input input_type={"password"} required={true} />
                <FieldError />
            </Field>
            <Field name="country">
                <FieldLabel>"Country"</FieldLabel>
                <Select state={country}>
                    <SelectTrigger><SelectValue placeholder={"Choose a country"} /></SelectTrigger>
                    <SelectContent>
                        {ViewNode::Fragment(COUNTRIES.iter().map(|(code, name)| view! {
                            <SelectItem value={*code}>{*name}</SelectItem>
                        }).collect())}
                    </SelectContent>
                </Select>
                <FieldError />
            </Field>
            <Field name="plan">
                <FieldLabel>"Plan"</FieldLabel>
                <RadioGroup state={plan}>
                    <div style:display="flex" style:align-items="center" style:gap="8px">
                        <RadioGroupItem value={"free"} disabled={false} id={"plan-free"} />
                        <Label html_for={"plan-free"}>"Free"</Label>
                    </div>
                    <div style:display="flex" style:align-items="center" style:gap="8px">
                        <RadioGroupItem value={"team"} disabled={false} id={"plan-team"} />
                        <Label html_for={"plan-team"}>"Team"</Label>
                    </div>
                </RadioGroup>
                <FieldError />
            </Field>
            <Field name="news" orientation={FieldOrientation::Horizontal}>
                <Switch state={news} />
                <FieldContent>
                    <FieldLabel>"Send me news"</FieldLabel>
                    <FieldDescription>"Once a month."</FieldDescription>
                </FieldContent>
            </Field>
            <Field name="terms" orientation={FieldOrientation::Horizontal}>
                <Checkbox state={terms} />
                <FieldContent>
                    <FieldLabel>"I agree to the terms"</FieldLabel>
                    <FieldError />
                </FieldContent>
            </Field>
            <div style:display="flex" style:gap="8px">
                <Button variant={ButtonVariant::Default} size={ButtonSize::Default} disabled={false}>
                    "Create account"
                </Button>
                <Button variant={ButtonVariant::Outline} size={ButtonSize::Default} disabled={false}
                    button_type={"reset"}>
                    "Reset"
                </Button>
            </div>
        </Form>
    }
}

/// What the form sent, without the passwords.
fn summary(data: &FormData) -> String {
    data.iter()
        .filter(|(name, _)| !["password", "repeat"].contains(name))
        .map(|(name, value)| format!("{name}: {value}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn application_view() -> ViewNode {
    prepare_document();
    let theme = current_theme();
    let account = create_signal(String::new());
    let form = sign_up_form(move |data| {
        if data.get("email") == Some("taken@example.com") {
            account.set(String::new());
            return Err((
                "email".to_owned(),
                "This address already has an account.".to_owned(),
            ));
        }
        account.set(format!("Account created. {}", summary(data)));
        Ok(())
    });
    let answer = create_node_ref();
    let page = view! {
        <main
            style:display="flex"
            style:justify-content="center"
            style:padding="16px"
            style:background-color={theme.background.color()}
            style:color={theme.foreground.color()}
        >
            <div style:width="100%" style:max-width="440px">
                <p
                    id="account"
                    role="status"
                    ref={answer}
                    style:display={if account.with(String::is_empty) { "none" } else { "block" }}
                    style:box-sizing="border-box"
                    style:margin="0px 0px 12px"
                    style:padding="12px 16px"
                    style:border-radius="10px"
                    style:background-color={theme.muted.color()}
                    style:font-size="14px"
                >
                    {account.get()}
                </p>
                <Card css={&[]}>
                    <CardHeader>
                        <CardTitle>"Create an account"</CardTitle>
                        <CardDescription>"All fields are required, except the news."</CardDescription>
                    </CardHeader>
                    <CardContent>{form}</CardContent>
                </Card>
            </div>
        </main>
    };
    // The answer stands above the form, and the button that asks for it below.
    // This comes after the view, which shows the answer first.
    create_effect(move || {
        if account.with(String::is_empty) {
            return;
        }
        if let Some(answer) = answer.get() {
            answer
                .scroll_into_view(Default::default())
                .expect("show the answer");
        }
    });
    page
}

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
fn main() -> Result<(), Error> {
    App::builder()
        .title("Sign up")
        .size(LogicalSize::new(560.0, 900.0))
        .build()?
        .run(application_view)
}

#[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
fn main() -> Result<(), Error> {
    let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(560.0, 1160.0, 1.0)?)?;
    app.mount(application_view)?;
    app.render_png_to(0.0, "signup.png")?;
    // And as it is after an empty form was submitted.
    let form = find(&app.document().body(), "data-slot", "form").expect("the form");
    form.request_submit(None)?;
    app.render_png_to(1000.0, "signup-errors.png")?;
    println!("Rendered signup.png and signup-errors.png");
    Ok(())
}

/// The first element under `root` whose attribute `name` is `value`.
#[cfg(any(
    test,
    not(any(feature = "linux", feature = "macos", feature = "windows"))
))]
fn find(root: &Element, name: &str, value: &str) -> Option<Element> {
    let mut next = root.first_child().expect("the tree answers");
    while let Some(element) = next {
        if element
            .get_attribute(name)
            .expect("the element answers")
            .as_deref()
            == Some(value)
        {
            return Some(element);
        }
        if let Some(found) = find(&element, name, value) {
            return Some(found);
        }
        next = element.next_sibling().expect("the tree answers");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    include!("message_tests.rs");

    fn type_in(document: &Document, name: &str, text: &str) {
        let field = find(&document.body(), "name", name).expect("a field");
        field.focus().unwrap();
        field.edit_text(EditCommand::SelectAll).unwrap();
        document.dispatch_text_input(text).unwrap();
    }

    fn click(document: &Document, element: &Element) {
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
    }

    /// The labels, controls and buttons as a user works them.
    #[test]
    fn a_user_signs_up() {
        let mut app =
            HeadlessApp::new(ViewportMetrics::from_logical_size(560.0, 1400.0, 1.0).unwrap())
                .unwrap();
        app.mount(application_view).unwrap();
        let document = app.document().clone();
        let body = document.body();
        let by = |name: &str, value: &str| find(&body, name, value).expect(value);
        let send = by("data-slot", "button");
        let account = || by("id", "account").text_content().unwrap();

        click(&document, &send);
        assert_eq!(account(), "");
        let name = by("name", "name");
        assert!(name.has_focus().unwrap());
        assert_eq!(
            name.get_attribute("aria-invalid").unwrap().as_deref(),
            Some("true")
        );

        type_in(&document, "name", "Ada");
        type_in(&document, "email", "taken@example.com");
        type_in(&document, "password", "analytical");
        type_in(&document, "repeat", "analytical");
        // The select, with the keyboard.
        by("role", "combobox").focus().unwrap();
        for key in [Key::ArrowDown, Key::ArrowDown, Key::Enter] {
            for kind in [KeyEventType::Down, KeyEventType::Up] {
                document
                    .dispatch_key(kind, key.clone(), Modifiers::NONE, false)
                    .unwrap();
            }
            document.update_all().unwrap();
        }
        click(&document, &by("for", "plan-team"));
        click(&document, &by("role", "switch"));
        click(&document, &by("role", "checkbox"));
        click(&document, &send);
        assert_eq!(account(), "", "the server refuses the address");

        type_in(&document, "email", "ada@example.com");
        // In a low window the button and the answer do not show together.
        document
            .set_viewport(ViewportMetrics::from_logical_size(560.0, 500.0, 1.0).unwrap())
            .unwrap();
        document.update_all().unwrap();
        send.scroll_into_view(Default::default()).unwrap();
        click(&document, &send);
        document.update_all().unwrap();
        let top = by("id", "account").bounding_rect().unwrap().unwrap().y;
        assert!((0.0..500.0).contains(&top), "the answer is at {top}");
        assert_eq!(
            account(),
            "Account created. name: Ada, email: ada@example.com, country: fr, \
             plan: team, news: on, terms: on"
        );
    }
}
