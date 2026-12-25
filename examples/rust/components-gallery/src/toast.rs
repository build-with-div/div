//! Toast examples: buttons that raise each kind of toast on this panel's
//! toaster (the light panel's at the bottom left, the dark panel's at the
//! bottom right).

use div::prelude::*;
use div_components::primitives::toast::ToastVariant;
use div_components::{
    current_theme, Button, ButtonProps, ButtonSize, ButtonVariant, ToastOptions, Toaster,
    ToasterPosition, ToasterProps, Toasts,
};

fn raise(toasts: &Toasts, label: &'static str, options: ToastOptions) -> ViewNode {
    let toasts = toasts.clone();
    view! {
        <span on:click={move |_| {
            toasts.toast(options.clone());
        }}>
            <Button variant={ButtonVariant::Outline} size={ButtonSize::Default} disabled={false}>
                {label}
            </Button>
        </span>
    }
}

/// The toast section.
pub fn section() -> ViewNode {
    let toasts = Toasts::new();
    let position = if current_theme().dark {
        ToasterPosition::BottomRight
    } else {
        ToasterPosition::BottomLeft
    };
    let event = || {
        ToastOptions::new("Event has been created.")
            .description("Sunday, December 03, 2023 at 9:00 AM")
    };
    let buttons = vec![
        raise(&toasts, "Default", event()),
        raise(&toasts, "Success", event().variant(ToastVariant::Success)),
        raise(&toasts, "Info", event().variant(ToastVariant::Info)),
        raise(&toasts, "Warning", event().variant(ToastVariant::Warning)),
        raise(
            &toasts,
            "Error",
            ToastOptions::new("Event could not be created.").variant(ToastVariant::Error),
        ),
        raise(&toasts, "With action", event().action("Undo", || {})),
        raise(&toasts, "With close", event().close_button()),
    ];
    view! {
        <div>
            {crate::row(buttons)}
            <Toaster toasts={toasts} position={position} />
        </div>
    }
}
