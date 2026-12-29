//! Textarea examples: empty with a placeholder, with text, disabled and
//! invalid.

use div::prelude::*;
use div_components::{Textarea, TextareaProps};

use crate::field;

/// The textarea section of one theme's panel.
pub fn section() -> ViewNode {
    let fields = vec![
        field(
            "Message",
            view! {
                <Textarea placeholder={"Type your message here."} />
            },
        ),
        field(
            "With text",
            view! {
                <Textarea default_value={"Div renders this textarea without a webview."} />
            },
        ),
        field(
            "Grows with its text",
            view! {
                <Textarea default_value={"First line
Second line
Third line
Fourth line"} />
            },
        ),
        field(
            "Disabled",
            view! {
                <Textarea placeholder={"Disabled"} disabled={true} />
            },
        ),
        field(
            "Invalid",
            view! {
                <Textarea default_value={"Too short"} invalid={true} />
            },
        ),
    ];
    view! {
        <div
            style:display="flex"
            style:flex-wrap="wrap"
            style:align-items="flex-start"
            style:gap="24px"
        >
            {fields}
        </div>
    }
}
