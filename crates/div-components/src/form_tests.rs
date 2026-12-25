use std::cell::RefCell;
use std::rc::Rc;

use div::prelude::*;

use crate::primitives::{
    CheckboxOptions, CheckboxState, CheckedState, RadioGroupOptions, RadioGroupState,
    SelectOptions, SelectState, SwitchOptions, SwitchState,
};
use crate::test_support::{child, click, page, press};
use crate::*;

type Sent = Rc<RefCell<Vec<Vec<(String, String)>>>>;

struct Controls {
    accept: CheckboxState,
    plan: RadioGroupState,
    news: SwitchState,
    country: SelectState,
}

fn entries(data: &FormData) -> Vec<(String, String)> {
    data.iter()
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect()
}

fn owned(entries: &[(&str, &str)]) -> Vec<(String, String)> {
    entries
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

fn attribute(element: &Element, name: &str) -> Option<String> {
    element.get_attribute(name).unwrap()
}

/// A plain `<form>` with the four controls, no [`Form`] and no [`Field`].
fn native_page(required: bool, disabled: bool) -> (Document, Element, Controls) {
    let slot = Rc::new(RefCell::new(None));
    let sink = slot.clone();
    let document = page(600, 600, move || {
        let named = |name: &str| Some(name.to_owned());
        let accept = CheckboxState::new(CheckboxOptions {
            name: named("accept"),
            required,
            disabled,
            ..Default::default()
        });
        let plan = RadioGroupState::new(RadioGroupOptions {
            name: named("plan"),
            required,
            disabled,
            ..Default::default()
        });
        let news = SwitchState::new(SwitchOptions {
            name: named("news"),
            value: "yes".to_owned(),
            default_checked: true,
            required,
            disabled,
            ..Default::default()
        });
        let country = SelectState::new(SelectOptions {
            name: named("country"),
            required,
            disabled,
            ..Default::default()
        });
        *sink.borrow_mut() = Some(Controls {
            accept: accept.clone(),
            plan: plan.clone(),
            news: news.clone(),
            country: country.clone(),
        });
        view! {
            <form>
                <Checkbox state={accept} />
                <RadioGroup state={plan}>
                    <RadioGroupItem value={"free"} disabled={false} />
                    <RadioGroupItem value={"pro"} disabled={false} />
                </RadioGroup>
                <Switch state={news} />
                <Select state={country}>
                    <SelectTrigger><SelectValue placeholder={"Country"} /></SelectTrigger>
                    <SelectContent>
                        <SelectItem value={"fr"}>"France"</SelectItem>
                        <SelectItem value={"jp"}>"Japan"</SelectItem>
                    </SelectContent>
                </Select>
                <button>"Send"</button>
            </form>
        }
    });
    let form = document.body().first_child().unwrap().unwrap();
    let controls = slot.borrow_mut().take().unwrap();
    (document, form, controls)
}

/// The values are the ones Chromium's `FormData` has for native controls in
/// the same states (`form-data-v1`, `entries_checkables` and
/// `entries_select`): unchecked boxes send nothing, and a select sends its
/// placeholder's empty value.
#[test]
fn controls_send_their_values_and_reset_with_a_plain_form() {
    let (document, form, controls) = native_page(false, false);
    let first = owned(&[("news", "yes"), ("country", "")]);
    assert_eq!(entries(&form.form_data(None).unwrap()), first);

    let changes = Rc::new(RefCell::new(0));
    let count = changes.clone();
    form.on("change", move |_| *count.borrow_mut() += 1)
        .unwrap();
    click(&document, &child(&form, 0));
    controls.plan.select("pro");
    controls.news.toggle();
    controls.country.set_value(Some("jp".to_owned()));
    assert_eq!(*changes.borrow(), 4);
    assert_eq!(
        entries(&form.form_data(None).unwrap()),
        owned(&[("accept", "on"), ("plan", "pro"), ("country", "jp")])
    );
    controls.plan.select("free");
    assert_eq!(form.form_data(None).unwrap().get("plan"), Some("free"));

    form.reset().unwrap();
    assert_eq!(entries(&form.form_data(None).unwrap()), first);
    assert_eq!(controls.accept.checked(), CheckedState::Unchecked);
    assert_eq!(controls.plan.value(), None);
    assert!(controls.news.is_checked());
    assert_eq!(controls.country.value(), None);
    // And they still follow after a reset.
    controls.country.set_value(Some("jp".to_owned()));
    assert_eq!(form.form_data(None).unwrap().get("country"), Some("jp"));
}

#[test]
fn a_required_control_stops_a_plain_form_and_takes_the_focus() {
    let (document, form, controls) = native_page(true, false);
    let submits = Rc::new(RefCell::new(0));
    let count = submits.clone();
    form.on("submit", move |_| *count.borrow_mut() += 1)
        .unwrap();

    form.request_submit(None).unwrap();
    assert_eq!(*submits.borrow(), 0);
    let checkbox = child(&form, 0);
    assert!(checkbox.has_focus().unwrap());
    assert_eq!(
        attribute(&checkbox, "aria-required").as_deref(),
        Some("true")
    );

    // Space on the focused checkbox, then the next empty control is next.
    press(&document, " ");
    assert_eq!(controls.accept.checked(), CheckedState::Checked);
    form.request_submit(None).unwrap();
    let group = child(&form, 2);
    assert!(child(&group, 0).has_focus().unwrap());

    controls.plan.select("free");
    controls.country.set_value(Some("fr".to_owned()));
    form.request_submit(None).unwrap();
    assert_eq!(*submits.borrow(), 1);
}

#[test]
fn disabled_controls_send_nothing_and_are_not_required() {
    let (_document, form, _controls) = native_page(true, true);
    assert_eq!(entries(&form.form_data(None).unwrap()), []);
    assert!(form.check_validity().unwrap());
}

#[test]
fn a_hidden_input_takes_no_space_and_no_tab_stop() {
    let (document, form, _controls) = native_page(false, false);
    let (checkbox, input) = (child(&form, 0), child(&form, 1));
    assert_eq!(attribute(&input, "aria-hidden").as_deref(), Some("true"));
    let style = input.computed_style().unwrap();
    assert_eq!(style.opacity, 0.0);
    assert_eq!(style.position, Position::Absolute);
    checkbox.focus().unwrap();
    press(&document, "Tab");
    assert!(child(&child(&form, 2), 0).has_focus().unwrap());
}

/// A form of fields: an email, a password and its repetition, and a box.
fn field_page() -> (Document, FormState, Sent) {
    let sent = Sent::default();
    let sink = sent.clone();
    let slot = Rc::new(RefCell::new(None));
    let out = slot.clone();
    let document = page(600, 800, move || {
        let form = FormState::new(move |data| sink.borrow_mut().push(entries(&data)));
        *out.borrow_mut() = Some(form.clone());
        let terms = CheckboxState::new(CheckboxOptions {
            required: true,
            ..Default::default()
        });
        view! {
            <Form state={form}>
                <Field name="email">
                    <FieldLabel>"Email"</FieldLabel>
                    <Input input_type={"email"} required={true} />
                    <FieldDescription>"We never share it."</FieldDescription>
                    <FieldError />
                </Field>
                <Field name="password">
                    <FieldLabel>"Password"</FieldLabel>
                    <Input input_type={"password"} min_length={8} />
                    <FieldError />
                </Field>
                <Field name="repeat" validate={validate(|value, data| {
                    (data.get("password") != Some(value))
                        .then(|| "The passwords differ.".to_owned())
                })}>
                    <FieldLabel>"Repeat"</FieldLabel>
                    <Input input_type={"password"} />
                    <FieldError />
                </Field>
                <Field name="terms" orientation={FieldOrientation::Horizontal}>
                    <Checkbox state={terms} />
                    <FieldContent>
                        <FieldLabel>"I agree"</FieldLabel>
                        <FieldError />
                    </FieldContent>
                </Field>
                <button>"Sign up"</button>
            </Form>
        }
    });
    let form = slot.borrow_mut().take().unwrap();
    (document, form, sent)
}

fn type_in(document: &Document, control: &Element, text: &str) {
    control.focus().unwrap();
    control.edit_text(EditCommand::SelectAll).unwrap();
    document.dispatch_text_input(text).unwrap();
    document.update_all().unwrap();
}

/// The messages are Chromium's, from `form-data-v1`: `required_empty`,
/// `email_no_at`, `minlength_typed` and `required_checkbox`.
#[test]
fn a_form_shows_errors_until_they_are_fixed_and_then_submits() {
    let (document, state, sent) = field_page();
    let form = state.element().unwrap();
    let fields: Vec<Element> = (0..4).map(|index| child(&form, index)).collect();
    let error = |field: &Element| {
        let slot = |element: &Element| attribute(element, "data-slot").unwrap_or_default();
        let parent = if slot(field) == "field" && attribute(field, "data-orientation").as_deref()
            == Some("horizontal")
        {
            child(field, 2)
        } else {
            field.clone()
        };
        let last = crate::test_support::last_child(&parent);
        assert_eq!(slot(&last), "field-error");
        let text = last.text_content().unwrap();
        assert_eq!(last.bounding_rect().unwrap().is_some(), !text.is_empty());
        text
    };
    let email = child(&fields[0], 1);
    let password = child(&fields[1], 1);
    let repeat = child(&fields[2], 1);
    let terms = child(&fields[3], 0);
    let id = attribute(&email, "id").unwrap();
    assert_eq!(
        attribute(&email, "aria-describedby"),
        Some(format!("{id}-description"))
    );
    assert_eq!(attribute(&email, "aria-invalid"), None);

    type_in(&document, &password, "ab");
    click(&document, &child(&form, 4));
    assert!(sent.borrow().is_empty());
    assert_eq!(error(&fields[0]), "Please fill out this field.");
    assert_eq!(
        error(&fields[1]),
        "Please lengthen this text to 8 characters or more \
         (you are currently using 2 characters)."
    );
    assert_eq!(error(&fields[2]), "The passwords differ.");
    assert_eq!(
        error(&fields[3]),
        "Please check this box if you want to proceed."
    );
    assert!(email.has_focus().unwrap());
    for control in [&email, &password, &repeat, &terms] {
        assert_eq!(attribute(control, "aria-invalid").as_deref(), Some("true"));
    }
    assert_eq!(
        attribute(&email, "aria-describedby"),
        Some(format!("{id}-description {id}-error"))
    );

    // Each change checks again.
    type_in(&document, &email, "me");
    assert_eq!(
        error(&fields[0]),
        "Please include an '@' in the email address. 'me' is missing an '@'."
    );
    type_in(&document, &email, "me@div.build");
    assert_eq!(error(&fields[0]), "");
    assert_eq!(attribute(&email, "aria-invalid"), None);
    type_in(&document, &password, "long enough");
    type_in(&document, &repeat, "long enough");
    // The label is the checkbox's.
    click(&document, &child(&child(&fields[3], 2), 0));
    assert_eq!(attribute(&terms, "aria-checked").as_deref(), Some("true"));
    assert_eq!(error(&fields[3]), "");

    click(&document, &child(&form, 4));
    let data = owned(&[
        ("email", "me@div.build"),
        ("password", "long enough"),
        ("repeat", "long enough"),
        ("terms", "on"),
    ]);
    assert_eq!(*sent.borrow(), [data]);

    // A server's answer, and a reset.
    state.set_error("email", Some("Already registered.".to_owned()));
    document.update_all().unwrap();
    assert_eq!(error(&fields[0]), "Already registered.");
    state.reset().unwrap();
    document.update_all().unwrap();
    assert_eq!(error(&fields[0]), "");
    assert_eq!(
        entries(&state.data()),
        owned(&[("email", ""), ("password", ""), ("repeat", "")])
    );
}
