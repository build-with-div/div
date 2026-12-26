//! Resizable gallery section.
use div::prelude::*;
use div_components::*;

/// A keyboard- and pointer-resizable split between two panes.
pub fn section() -> ViewNode {
    let state = ResizableState::new(ResizableOptions {
        min: 20.0,
        max: 80.0,
        collapsible: true,
        ..Default::default()
    });
    let border = current_theme().border.css();
    let pane = |name: &'static str| {
        view! {
            <div
                style:display="flex"
                style:align-items="center"
                style:justify-content="center"
                style:height="100%"
                style:font-weight="600"
            >
                {name}
            </div>
        }
    };
    view! { <div
        style:box-sizing="border-box"
        style:height="200px"
        style:width="420px"
        style:border-width="1px"
        style:border-style="solid"
        style:border-color={border}
        style:border-radius="8px"
        style:overflow="hidden"
    >
        <ResizablePanelGroup state={state}>
            <ResizablePanel primary={true}>{pane("Files")}</ResizablePanel>
            <ResizableHandle label="Files" with_handle={true} />
            <ResizablePanel>{pane("Editor")}</ResizablePanel>
        </ResizablePanelGroup>
    </div> }
}
