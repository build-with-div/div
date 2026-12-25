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
                <Textarea placeholder={Some("Type your message here.")} default_value={None}
                    rows={None} disabled={false} invalid={false} />
            },
        ),
        field(
            "With text",
            view! {
                <Textarea placeholder={None}
                    default_value={Some("Div renders this textarea without a webview.")}
                    rows={None} disabled={false} invalid={false} />
            },
        ),
        field(
            "Grows with its text",
            view! {
                <Textarea default_value={Some("First line
Second line
Third line
Fourth line")}
                    rows={None} disabled={false} invalid={false} />
            },
        ),
        field(
            "Disabled",
            view! {
                <Textarea placeholder={Some("Disabled")} default_value={None}
                    rows={None} disabled={true} invalid={false} />
            },
        ),
        field(
            "Invalid",
            view! {
                <Textarea placeholder={None} default_value={Some("Too short")}
                    rows={None} disabled={false} invalid={true} />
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
