//! Form and its fields: a label, a control, a description and an error
//! message that belong together, and a form that checks them.
//!
//! These have the parts of shadcn/ui's forms, but shadcn's source for them is
//! not in the repository. So the behavior is written for Div from the HTML
//! Standard's constraint validation and WAI-ARIA (`aria-describedby`,
//! `aria-invalid`), and the styles from the recorded label (`text-sm
//! font-medium`), card description (`text-sm text-muted-foreground`) and
//! `destructive` token. They have not been compared with shadcn's pixels.
//!
//! - A [`Form`] checks its fields when it is submitted: first what the
//!   control's own attributes ask (`required`, `type="email"`, `minlength`),
//!   with Chromium's messages, then the field's `validate`. If all are valid
//!   it calls [`FormState`]'s callback with the data. If not, each field
//!   shows its error and the first invalid control gets the focus. From then
//!   on every change checks the fields again.
//! - A [`Field`] connects the parts in it. The control gets its id, so a
//!   click on the [`FieldLabel`] reaches it; the name its value is sent
//!   under; `aria-describedby`; and `aria-invalid` while there is an error,
//!   which the controls style with the destructive color.
//! - Resetting the form clears the errors.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use div::prelude::*;

use crate::bool_prop::BoolProp;
use crate::css::{element, set, set_color};
use crate::label::label_element;
use crate::primitives::collection::sort_in_tree_order;
use crate::primitives::id::unique_id;
use crate::primitives::roving_focus::listen;
use crate::theme::look;

/// Checks a field's value: the error to show, or `None`. The [`FormData`] has
/// the other fields, for checks such as a repeated password.
pub type Validate = Rc<dyn Fn(&str, &FormData) -> Option<String>>;

/// A field's `validate` from a closure.
pub fn validate(check: impl Fn(&str, &FormData) -> Option<String> + 'static) -> Validate {
    Rc::new(check)
}

struct FormParts {
    on_submit: Box<dyn Fn(FormData)>,
    element: RefCell<Option<WeakElement>>,
    fields: RefCell<Vec<FieldState>>,
    /// Whether a submission failed, so that changes check the fields again.
    checking: Cell<bool>,
}

/// The state of one [`Form`]. Clones share it.
#[derive(Clone)]
pub struct FormState {
    form: Rc<FormParts>,
}

impl FormState {
    /// A form that calls `on_submit` with its data when it is submitted and
    /// every field is valid.
    pub fn new(on_submit: impl Fn(FormData) + 'static) -> Self {
        Self {
            form: Rc::new(FormParts {
                on_submit: Box::new(on_submit),
                element: RefCell::new(None),
                fields: RefCell::new(Vec::new()),
                checking: Cell::new(false),
            }),
        }
    }

    /// The `form` element, once a [`Form`] has built it.
    pub fn element(&self) -> Option<Element> {
        self.form.element.borrow().as_ref()?.upgrade()
    }

    /// The form's current data.
    pub fn data(&self) -> FormData {
        self.element()
            .and_then(|form| form.form_data(None).ok())
            .unwrap_or_default()
    }

    /// Submit the form, as its submit button does.
    pub fn submit(&self) -> Result<(), Error> {
        self.element()
            .map_or(Ok(()), |form| form.request_submit(None))
    }

    /// Give every control its first value back and clear the errors.
    pub fn reset(&self) -> Result<(), Error> {
        self.element().map_or(Ok(()), |form| form.reset())
    }

    /// Check every field, show the errors, and return whether there was
    /// none.
    pub fn check(&self) -> bool {
        let data = self.data();
        let fields = self.form.fields.borrow().clone();
        let mut valid = true;
        batch(|| {
            for field in &fields {
                let error = field.find_error(&data);
                valid &= error.is_none();
                field.set_error(error);
            }
        });
        valid
    }

    /// Show `error` at the field `name`, or clear it: for an error that a
    /// server found. The next change of the form replaces it.
    pub fn set_error(&self, name: &str, error: Option<String>) {
        self.form.checking.set(true);
        for field in self.form.fields.borrow().clone() {
            if field.field.name == name {
                field.set_error(error.clone());
            }
        }
    }

    fn focus_first_error(&self) {
        let mut controls: Vec<Element> = self
            .form
            .fields
            .borrow()
            .iter()
            .filter(|field| field.has_error())
            .filter_map(FieldState::focus_target)
            .collect();
        sort_in_tree_order(&mut controls, Clone::clone);
        if let Some(control) = controls.first() {
            let _ = control.focus();
        }
    }
}

/// A `form` element that checks its [`Field`]s before it submits. `gap` is
/// the space between its children (24px by default). Without a state it
/// validates the fields. Pass a FormState to handle a valid submission.
#[allow(non_snake_case)]
#[component]
pub fn Form(
    #[prop(builder_default = FormState::new(|_| {}))] state: FormState,
    #[prop(default = "24px")] gap: &'static str,
    children: Children,
) -> ViewNode {
    let form = element(
        "form",
        "form",
        &[("display", "flex"), ("flex-direction", "column")],
    );
    set(&form, &[("gap", gap)]);
    // The fields show their errors themselves.
    form.set_attribute("novalidate", "")
        .expect("set novalidate");
    *state.form.element.borrow_mut() = Some(form.downgrade());

    let own = state.clone();
    listen(&form, "submit", move |event| {
        if event.default_prevented() {
            return;
        }
        if own.check() {
            own.form.checking.set(false);
            let submitter = event.submitter();
            let data = own
                .element()
                .and_then(|form| form.form_data(submitter.as_ref()).ok())
                .unwrap_or_default();
            (own.form.on_submit)(data);
        } else {
            // A dialog around the form stays open.
            event.prevent_default();
            own.form.checking.set(true);
            own.focus_first_error();
        }
    });
    for kind in ["input", "change"] {
        let own = state.clone();
        listen(&form, kind, move |_| {
            if own.form.checking.get() {
                own.check();
            }
        });
    }
    let own = state.clone();
    listen(&form, "reset", move |event| {
        if !event.default_prevented() {
            own.form.checking.set(false);
            for field in own.form.fields.borrow().clone() {
                field.set_error(None);
            }
        }
    });

    provide_context(state);
    for child in children.build() {
        mount_view(&form, child);
    }
    ViewNode::Element(form)
}

#[path = "field_message.rs"]
mod field_message;

struct FieldParts {
    invalid_message: Option<&'static str>,
    id: String,
    name: String,
    validate: Option<Validate>,
    disabled: BoolProp,
    error: Signal<Option<String>>,
    /// Whether the field has a description for `aria-describedby`.
    described: Signal<bool>,
    /// The control that the form reads.
    control: RefCell<Option<WeakElement>>,
}

/// The state that a [`Field`]'s parts share.
#[derive(Clone)]
pub(crate) struct FieldState {
    field: Rc<FieldParts>,
}

impl FieldState {
    fn set_error(&self, error: Option<String>) {
        if self
            .field
            .error
            .try_get()
            .is_some_and(|current| current != error)
        {
            self.field.error.set(error);
        }
    }

    fn has_error(&self) -> bool {
        self.field.error.try_get().flatten().is_some()
    }

    fn find_error(&self, data: &FormData) -> Option<String> {
        let native = self
            .field
            .control
            .borrow()
            .as_ref()
            .and_then(WeakElement::upgrade);
        let message = native
            .and_then(|native| field_message::message(&native, self.field.invalid_message))
            .unwrap_or_default();
        if !message.is_empty() {
            return Some(message);
        }
        let value = data.get(&self.field.name).unwrap_or_default();
        self.field.validate.as_ref()?(value, data)
    }

    /// The control to focus. A hidden one passes the focus on.
    fn focus_target(&self) -> Option<Element> {
        self.field.control.borrow().as_ref()?.upgrade()
    }

    fn description_id(&self) -> String {
        format!("{}-description", self.field.id)
    }

    fn error_id(&self) -> String {
        format!("{}-error", self.field.id)
    }

    fn label_id(&self) -> String {
        format!("{}-label", self.field.id)
    }

    /// Keep `aria-describedby` on `control` at the field's description and
    /// error.
    fn describe(&self, control: &Element) {
        let field = self.clone();
        let weak = control.downgrade();
        create_effect(move || {
            let mut ids = Vec::new();
            if field.field.described.get() {
                ids.push(field.description_id());
            }
            if field.field.error.get().is_some() {
                ids.push(field.error_id());
            }
            let Some(control) = weak.upgrade() else {
                return;
            };
            if ids.is_empty() {
                let _ = control.remove_attribute("aria-describedby");
            } else {
                let _ = control.set_attribute("aria-describedby", &ids.join(" "));
            }
        });
    }
}

/// The name that the field around a control gives it.
pub(crate) fn field_name() -> Option<String> {
    use_context::<FieldState>()
        .map(|field| field.field.name.clone())
        .filter(|name| !name.is_empty())
}

/// Whether the field around a control is disabled.
pub(crate) fn field_disabled() -> BoolProp {
    use_context::<FieldState>().map_or_else(BoolProp::default, |field| field.field.disabled.clone())
}

/// Connect a control to the [`Field`] around it, if there is one. `native` is
/// the control that the form reads, when `control` is a button in front of
/// it. `always_invalid` is the control's own `invalid` prop.
pub(crate) fn connect(control: &Element, native: Option<&Element>, always_invalid: BoolProp) {
    let set_attribute = |name: &str, value: &str| {
        control
            .set_attribute(name, value)
            .unwrap_or_else(|error| panic!("set {name}: {error}"));
    };
    let Some(state) = use_context::<FieldState>() else {
        always_invalid.attributes(control, INVALID);
        return;
    };
    let is_radio = control
        .get_attribute("role")
        .expect("read the role")
        .is_some_and(|role| role == "radio");
    let is_first = state.field.control.borrow().is_none();
    if is_first {
        // A field's radios are named and described by their group.
        if !is_radio {
            if control.get_attribute("id").expect("read the id").is_none() {
                set_attribute("id", &state.field.id);
            }
            state.describe(control);
        }
        *state.field.control.borrow_mut() = Some(native.unwrap_or(control).downgrade());
    }
    always_invalid
        .or((move || state.field.error.get().is_some()).into())
        .attributes(control, INVALID);
}

const INVALID: &[(&str, &str)] = &[("aria-invalid", "true")];

/// Connect a group of controls, such as a radio group's root: the field's
/// label names it and its description and error describe it.
pub(crate) fn connect_group(group: &Element) {
    let Some(state) = use_context::<FieldState>() else {
        return;
    };
    group
        .set_attribute("aria-labelledby", &state.label_id())
        .expect("set aria-labelledby");
    state.describe(group);
}

/// The way a [`Field`] places its parts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FieldOrientation {
    /// The label above the control.
    #[default]
    Vertical,
    /// The control beside its label: a checkbox or switch, with a
    /// [`FieldContent`] for the label and the texts below it.
    Horizontal,
}

/// One control with its label, description and error. `name` is the name its
/// value is sent under, and `validate` a check of the application's own.
/// `invalid_message` replaces changing native constraint messages while typing.
/// Required fields and application errors keep their own messages.
/// While `disabled` is true the control is too, and the label is faded.
#[allow(non_snake_case)]
#[component]
pub fn Field(
    #[prop(optional, into)] name: String,
    #[prop(optional, into)] validate: Option<Validate>,
    #[prop(optional, into)] invalid_message: Option<&'static str>,
    #[prop(optional)] orientation: FieldOrientation,
    #[prop(optional, into)] disabled: BoolProp,
    children: Children,
) -> ViewNode {
    let root = element(
        "div",
        "field",
        &[("display", "flex"), ("width", "100%"), ("gap", "8px")],
    );
    let (direction, align, name_of) = match orientation {
        FieldOrientation::Vertical => ("column", "stretch", "vertical"),
        FieldOrientation::Horizontal => ("row", "flex-start", "horizontal"),
    };
    set(
        &root,
        &[("flex-direction", direction), ("align-items", align)],
    );
    for (attribute, value) in [("role", "group"), ("data-orientation", name_of)] {
        root.set_attribute(attribute, value)
            .unwrap_or_else(|error| panic!("set {attribute}: {error}"));
    }
    let state = FieldState {
        field: Rc::new(FieldParts {
            invalid_message,
            id: unique_id("field"),
            name,
            validate,
            disabled: disabled.clone(),
            error: create_signal(None),
            described: create_signal(false),
            control: RefCell::new(None),
        }),
    };
    if let Some(form) = use_context::<FormState>() {
        form.form.fields.borrow_mut().push(state.clone());
        let own = state.clone();
        on_cleanup(move || {
            form.form
                .fields
                .borrow_mut()
                .retain(|field| !Rc::ptr_eq(&field.field, &own.field));
        });
    }
    disabled.attributes(&root, &[("data-disabled", "true")]);
    let (own, weak) = (state.clone(), root.downgrade());
    create_effect(move || {
        let invalid = own.field.error.get().is_some();
        if let Some(root) = weak.upgrade() {
            if invalid {
                let _ = root.set_attribute("data-invalid", "true");
            } else {
                let _ = root.remove_attribute("data-invalid");
            }
        }
    });
    provide_context(state);
    for child in children.build() {
        mount_view(&root, child);
    }
    ViewNode::Element(root)
}

/// The column beside the control of a horizontal [`Field`].
#[allow(non_snake_case)]
#[component]
pub fn FieldContent(children: Children) -> ViewNode {
    let root = element(
        "div",
        "field-content",
        &[
            ("display", "flex"),
            ("flex-direction", "column"),
            ("gap", "6px"),
            ("min-width", "0"),
        ],
    );
    // The label's 14px line is centered on a 16px control.
    set(&root, &[("padding-top", "1px")]);
    for child in children.build() {
        mount_view(&root, child);
    }
    ViewNode::Element(root)
}

fn field(part: &str) -> FieldState {
    use_context::<FieldState>().unwrap_or_else(|| panic!("{part} must be inside a Field"))
}

/// The label of the control in the same [`Field`], in the destructive color
/// while the field has an error.
#[allow(non_snake_case)]
#[component]
pub fn FieldLabel(children: Vec<ViewNode>) -> ViewNode {
    let state = field("FieldLabel");
    let theme = look();
    let label = label_element(children);
    // `w-fit leading-snug`
    set(
        &label,
        &[("width", "fit-content"), ("line-height", "1.375")],
    );
    for (name, value) in [
        ("data-slot", "field-label"),
        ("for", &state.field.id),
        ("id", &state.label_id()),
    ] {
        label
            .set_attribute(name, value)
            .unwrap_or_else(|error| panic!("set {name}: {error}"));
    }
    let weak = label.downgrade();
    create_effect(move || {
        let invalid = state.field.error.get().is_some();
        if let Some(label) = weak.upgrade() {
            let color = if invalid {
                theme.destructive
            } else {
                theme.foreground
            };
            set_color(&label, "color", color);
        }
    });
    ViewNode::Element(label)
}

/// A paragraph of `text-sm` in `color`.
fn text(slot: &str, id: &str, color: impl AsRef<str>) -> Element {
    let text = element(
        "p",
        slot,
        &[
            ("font-size", "14px"),
            ("line-height", "calc(1.25 / 0.875)"),
            ("font-weight", "400"),
        ],
    );
    text.set_id(id).expect("set the id");
    set_color(&text, "color", color);
    text
}

/// Help for the control in the same [`Field`], which `aria-describedby`
/// names.
#[allow(non_snake_case)]
#[component]
pub fn FieldDescription(children: Vec<ViewNode>) -> ViewNode {
    let state = field("FieldDescription");
    let theme = look();
    let description = text(
        "field-description",
        &state.description_id(),
        theme.muted_foreground,
    );
    state.field.described.set(true);
    for child in children {
        mount_view(&description, child);
    }
    ViewNode::Element(description)
}

/// The error of the [`Field`] around it; nothing while there is none. It is
/// an alert, so a screen reader says it when it appears.
// `#[component]` names an unused `props` parameter for a component without
// props.
#[allow(non_snake_case, unused_variables)]
#[component]
pub fn FieldError() -> ViewNode {
    let state = field("FieldError");
    let theme = look();
    let error = text("field-error", &state.error_id(), theme.destructive);
    error.set_attribute("role", "alert").expect("set the role");
    let weak = error.downgrade();
    create_effect(move || {
        let message = state.field.error.get();
        if let Some(error) = weak.upgrade() {
            let display = if message.is_some() { "block" } else { "none" };
            set(&error, &[("display", display)]);
            error
                .set_text(&message.unwrap_or_default())
                .expect("set the error text");
        }
    });
    ViewNode::Element(error)
}

#[cfg(test)]
#[path = "form_tests.rs"]
mod tests;
