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
    view! { <div style:height="112px" style:width="280px">
        <ResizablePanelGroup state={state}>
            <ResizablePanel primary={true}>"Files"</ResizablePanel>
            <ResizableHandle label="Files" with_handle={true} />
            <ResizablePanel>"Editor"</ResizablePanel>
        </ResizablePanelGroup>
    </div> }
}
