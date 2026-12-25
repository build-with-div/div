//! Loading status gallery section.
use div::prelude::*;
use div_components::*;

/// Loading indicators in four sizes, in disabled buttons, and beside a line
/// of text.
pub fn section() -> ViewNode {
    let theme = current_theme();
    view! {
        <div
            style:display="flex"
            style:flex-direction="column"
            style:align-items="flex-start"
            style:gap="24px"
        >
            <div style:display="flex" style:align-items="center" style:gap="24px">
                <Spinner size={12.0} />
                <Spinner />
                <Spinner size={24.0} />
                <Spinner size={32.0} />
            </div>
            <div style:display="flex" style:align-items="center" style:gap="8px">
                <Button variant={ButtonVariant::Default} size={ButtonSize::Sm} disabled={true}>
                    <Spinner />
                    "Loading…"
                </Button>
                <Button variant={ButtonVariant::Outline} size={ButtonSize::Sm} disabled={true}>
                    <Spinner />
                    "Please wait"
                </Button>
            </div>
            <div
                style:display="flex"
                style:align-items="center"
                style:gap="12px"
                style:padding="12px 16px"
                style:border-radius={format!("{}px", theme.radius)}
                style:background-color={theme.muted.color()}
                style:font-size="14px"
            >
                <Spinner />
                <span>"Saving your changes…"</span>
            </div>
        </div>
    }
}
