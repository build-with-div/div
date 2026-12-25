//! Progress: shadcn's demo value of 33%, and buttons that change it.

use div::prelude::*;
use div_components::{Button, ButtonProps, ButtonSize, ButtonVariant, Progress, ProgressProps};

/// `w-[60%]` on the demo bar.
const WIDTH: &[(&str, &str)] = &[("width", "60%")];

/// A 33% bar, buttons that set 0, 33, 66 and 100% or add 10%, and an
/// indeterminate bar.
pub fn section() -> ViewNode {
    let value = create_signal(Some(33.0));
    let buttons: Vec<ViewNode> = [0.0, 33.0, 66.0, 100.0]
        .into_iter()
        .map(|target: f64| {
            view! {
                <span on:click={move |_| value.set(Some(target))}>
                    <Button variant={ButtonVariant::Outline} size={ButtonSize::Sm} disabled={false}>
                        {format!("{target}%")}
                    </Button>
                </span>
            }
        })
        .chain(std::iter::once(view! {
            <span on:click={move |_| value.set(Some((value.get().unwrap_or(0.0) + 10.0).min(100.0)))}>
                <Button variant={ButtonVariant::Default} size={ButtonSize::Sm} disabled={false}>
                    "+10%"
                </Button>
            </span>
        }))
        .collect();
    view! {
        <div style:display="flex" style:flex-direction="column" style:gap="12px">
            <Progress value={value} max={100.0} css={WIDTH} />
            <div style:display="flex" style:flex-wrap="wrap" style:align-items="center" style:gap="8px">
                {buttons}
            </div>
            <Progress value={create_signal(None)} max={100.0} css={WIDTH} />
        </div>
    }
}
