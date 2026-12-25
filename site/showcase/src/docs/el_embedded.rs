use div::prelude::*;
use div::{CanvasRenderingContext2dSettings, HtmlCanvasElement};

pub fn example() -> ViewNode {
    let node = create_node_ref();
    create_effect(move || {
        let Some(element) = node.get() else { return };
        let canvas = HtmlCanvasElement::from_element(&element).expect("a <canvas>");
        let context = canvas
            .get_context_2d(CanvasRenderingContext2dSettings::default())
            .expect("the canvas answers")
            .expect("no other context");
        context.set_fill_style("#266efb");
        for (index, height) in [30.0, 80.0, 55.0].into_iter().enumerate() {
            context.fill_rect(index as f64 * 40.0, 100.0 - height, 30.0, height);
        }
    });
    view! {
        <div style:display="flex" style:gap="32px" style:align-items="center">
            <canvas ref={node} width="110" height="100"></canvas>
            <svg width="96" height="96" viewBox="0 0 24 24" fill="none"
                 stroke="#266efb" stroke-width="2" stroke-linecap="round">
                <circle cx="12" cy="12" r="10" />
                <path d="M8 12l3 3 5-6" />
            </svg>
            <video controls style:width="160px" style:height="96px"></video>
        </div>
    }
}
