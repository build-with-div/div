use div::prelude::*;
use div_components::prelude::*;

fn main() -> Result<(), Error> {
    App::new("dev.example.preferences")
        .style_preset(PRESET)
        .window(
            WindowSpec::new("main").title("Settings").size(520., 380.),
            settings,
        )
        .run()
}

fn settings() -> ViewNode {
    register_fonts(&current_document()).unwrap();
    let saved = create_signal(String::new());
    let form = FormState::new(move |data| {
        saved.set(data.get("email").unwrap_or_default().to_owned());
    });
    let work = validate(|address, _| {
        (!address.ends_with("@example.org")).then(|| "Use a work email.".to_owned())
    });
    view! {
        <main style:padding="20px">
            <Form state={form}>
                <Field name="email" validate={work}>
                    <FieldLabel>"Email"</FieldLabel>
                    <Input input_type="email" required=true default_value=saved />
                    <FieldError />
                </Field>
                <Button>"Save"</Button>
                <Button button_type="reset">"Undo"</Button>
            </Form>
            <p>{format!("Saved: {}", saved.get())}</p>
        </main>
    }
}

#[test]
fn validate_save_and_undo() {
    use div::testing::TestApp;
    let mut app = TestApp::new(LogicalSize::new(520., 380.))
        .style_preset(PRESET)
        .mount(settings);
    app.click(&app.by_label("Email"));
    app.type_text("ada@example.net");
    app.click(&app.by_text("Save"));
    app.by_text("Use a work email.");
    app.click(&app.by_text("Undo"));
    app.click(&app.by_label("Email"));
    app.type_text("ada@example.org");
    app.click(&app.by_text("Save"));
    app.by_text("Saved: ada@example.org");
}
