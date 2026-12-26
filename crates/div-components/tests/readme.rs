//! The example of the crate's README, compiled and used.

use div::prelude::*;

mod example {
    // README
    use div::prelude::*;
    use div_components::{Button, ButtonProps, ButtonVariant};

    #[component]
    fn Save() -> impl IntoView {
        let saving = create_signal(false);
        view! {
            <Button
                variant=ButtonVariant::Outline
                disabled=saving
                on:click=move |_| saving.set(true)
            >
                "Save"
            </Button>
        }
    }
    // end

    pub fn page() -> impl IntoView {
        view! { <Save/> }
    }
}

#[test]
fn the_example_is_the_code_here_and_disables_its_button() {
    let source = include_str!("readme.rs").replace("\r\n", "\n");
    let shown = source
        .split("    // README\n")
        .nth(1)
        .and_then(|rest| rest.split("    // end\n").next())
        .expect("the marked part")
        .lines()
        .map(|line| line.strip_prefix("    ").unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n");
    let readme = include_str!("../README.md").replace("\r\n", "\n");
    assert!(
        readme.contains(&format!("```rust\n{shown}\n```")),
        "the README shows other code than:\n{shown}"
    );

    let document = Document::new(400, 200).unwrap();
    with_document(&document, || {
        create_scope(|| mount_view(&document.body(), example::page().into_view()));
    });
    document.update_all().unwrap();
    let button = document.body().first_child().unwrap().expect("the button");
    assert_eq!(button.tag_name().unwrap().as_deref(), Some("BUTTON"));
    assert_eq!(button.text_content().unwrap(), "Save");
    assert_eq!(button.get_attribute("disabled").unwrap(), None);
    button.click().unwrap();
    assert!(button.get_attribute("disabled").unwrap().is_some());
}
