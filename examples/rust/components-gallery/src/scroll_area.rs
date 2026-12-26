//! Scroll Area gallery section.
use div::prelude::*;
use div_components::*;

/// A border with the theme's radius around a scroll area.
fn frame(area: ViewNode) -> ViewNode {
    let theme = current_theme();
    view! {
        <div
            style:border-width="1px"
            style:border-style="solid"
            style:border-color={theme.border.css()}
            style:border-radius={format!("{}px", theme.radius * 0.8)}
            style:max-width="100%"
        >
            {area}
        </div>
    }
}

/// A list that scrolls down and a row that scrolls sideways. Their scroll
/// bars show while the pointer is over them.
pub fn section() -> ViewNode {
    let theme = current_theme();
    let releases = (1..=24)
        .rev()
        .map(|number| {
            view! {
                <div>
                    <Separator orientation={Orientation::Horizontal} />
                    <div style:padding="8px 0px">{format!("Release 0.{number}")}</div>
                </div>
            }
        })
        .collect::<Vec<_>>();
    let days = [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ]
    .into_iter()
    .map(|day| {
        view! {
            <div
                style:display="flex"
                style:flex-shrink="0"
                style:align-items="center"
                style:justify-content="center"
                style:width="112px"
                style:height="128px"
                style:border-radius={format!("{}px", theme.radius * 0.8)}
                style:background-color={theme.muted.color()}
            >
                {day}
            </div>
        }
    })
    .collect::<Vec<_>>();
    view! {
        <div
            style:display="flex"
            style:flex-wrap="wrap"
            style:align-items="flex-start"
            style:gap="24px"
            style:font-size="14px"
            style:line-height="20px"
        >
            {frame(view! {
                <ScrollArea label="Releases" css={&[("width", "192px"), ("height", "288px")]}>
                    <div style:padding="16px">
                        <div style:padding-bottom="8px" style:font-weight="500">"Releases"</div>
                        {releases}
                    </div>
                </ScrollArea>
            })}
            {frame(view! {
                <ScrollArea label="Days" axes={ScrollAxes::Horizontal}
                    css={&[("width", "384px"), ("max-width", "100%")]}>
                    <div style:display="flex" style:gap="16px" style:padding="16px">{days}</div>
                </ScrollArea>
            })}
        </div>
    }
}
