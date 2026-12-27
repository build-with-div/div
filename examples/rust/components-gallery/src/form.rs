//! Form examples: fields with a label, a description and an error, around an
//! input, a select, a radio group and a checkbox. "Save" checks them; the
//! line below shows what a valid form sends.

use div::prelude::*;
use div_components::primitives::{
    CheckboxOptions, CheckboxState, RadioGroupOptions, RadioGroupState, SelectOptions, SelectState,
};
use div_components::*;

/// The form section of one theme's panel.
pub fn section() -> ViewNode {
    let sent = create_signal(String::new());
    let form = FormState::new(move |data| {
        let entries: Vec<_> = data
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        sent.set(entries.join(" "));
    });
    let role = SelectState::new(SelectOptions {
        required: true,
        ..Default::default()
    });
    let notify = RadioGroupState::new(RadioGroupOptions {
        required: true,
        ..Default::default()
    });
    let terms = CheckboxState::new(CheckboxOptions {
        required: true,
        ..Default::default()
    });
    let id = primitives::id::unique_id("notify");
    let (all, none) = (format!("{id}-all"), format!("{id}-none"));
    let short = validate(|value, _| {
        (value.chars().count() < 2).then(|| "Use at least 2 characters.".to_owned())
    });
    view! {
        <div style:width="320px">
            <Form state={form}>
                <Field name="username" validate={short}>
                    <FieldLabel>"Username"</FieldLabel>
                    <Input input_type={"text"} placeholder={"ada"} />
                    <FieldDescription>"Your public name."</FieldDescription>
                    <FieldError />
                </Field>
                <Field name="role">
                    <FieldLabel>"Role"</FieldLabel>
                    <Select state={role}>
                        <SelectTrigger><SelectValue placeholder={"Choose"} /></SelectTrigger>
                        <SelectContent>
                            <SelectItem value={"editor"}>"Editor"</SelectItem>
                            <SelectItem value={"viewer"}>"Viewer"</SelectItem>
                        </SelectContent>
                    </Select>
                    <FieldError />
                </Field>
                <Field name="notify">
                    <FieldLabel>"Notify me about"</FieldLabel>
                    <RadioGroup state={notify}>
                        <div style:display="flex" style:align-items="center" style:gap="8px">
                            <RadioGroupItem value={"all"} disabled={false} id={all.clone()} />
                            <Label html_for={all}>"Everything"</Label>
                        </div>
                        <div style:display="flex" style:align-items="center" style:gap="8px">
                            <RadioGroupItem value={"none"} disabled={false} id={none.clone()} />
                            <Label html_for={none}>"Nothing"</Label>
                        </div>
                    </RadioGroup>
                    <FieldError />
                </Field>
                <Field name="terms" orientation={FieldOrientation::Horizontal}>
                    <Checkbox state={terms} />
                    <FieldContent>
                        <FieldLabel>"Accept the terms"</FieldLabel>
                        <FieldError />
                    </FieldContent>
                </Field>
                <Button variant={ButtonVariant::Default} size={ButtonSize::Default} disabled={false}>
                    "Save"
                </Button>
            </Form>
            <p role="status">{sent.get()}</p>
        </div>
    }
}
