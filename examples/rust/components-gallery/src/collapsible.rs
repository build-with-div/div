//! Collapsible gallery section.
use div::prelude::*;
use div_components::primitives::CollapsibleState;
use div_components::*;

/// One bordered line of the list.
fn line(text: &'static str) -> ViewNode {
    let theme = current_theme();
    view! {
        <div
            style:margin-top="8px"
            style:padding="8px 16px"
            style:border-width="1px"
            style:border-style="solid"
            style:border-color={theme.border.css()}
            style:border-radius={format!("{}px", theme.radius * 0.8)}
        >
            {text}
        </div>
    }
}

/// A list whose first line always shows and whose other lines open and
/// close. The trigger's chevron turns with it.
pub fn section() -> ViewNode {
    let state = CollapsibleState::new(Default::default());
    let shown = state.clone();
    view! {
        <div style:width="350px" style:max-width="100%" style:font-size="14px" style:line-height="20px">
            <Collapsible state={state}>
                <CollapsibleTrigger>
                    <span style:display="flex" style:align-items="center" style:gap="8px" style:padding="6px 0px">
                        <span style:font-size="14px" style:font-weight="600">"Release details"</span>
                        <span style:transform={if shown.is_open() { "rotate(180deg)" } else { "none" }}>
                            <LucideIcon icon={Icon::ChevronDown} />
                        </span>
                    </span>
                </CollapsibleTrigger>
                {line("Div 0.2.0 for Windows and Linux")}
                <CollapsibleContent>
                    {line("Desktop windows and headless pictures")}
                    {line("Fonts, icons and themes included")}
                </CollapsibleContent>
            </Collapsible>
        </div>
    }
}
