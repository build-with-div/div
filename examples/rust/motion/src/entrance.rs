//! A keyed presence lifetime with an interruptible opacity animation.

use div::prelude::*;
use div::{AnimationId, PresenceHold, PresenceShow, use_presence};
use std::{cell::Cell, rc::Rc};

const DURATION: f64 = 240.0;

pub(crate) fn panel() -> ViewNode {
    let present = create_signal(true);
    view! {
        <section>
            <h2>"Enter and exit"</h2>
            <button id="presence-toggle" type="button" aria-expanded={present.get()}
                on:click={move |_| present.update(|it| *it = !*it)}>
                "Toggle message"
            </button>
            {PresenceShow(move || present.get(), card)}
        </section>
    }
}

fn card() -> Element {
    let document = current_document();
    let node = Element::create(&document, "p").expect("create presence card");
    node.set_id("presence-card").expect("name presence card");
    node.append_text_node("I stay mounted until the exit finishes.")
        .expect("populate presence card");
    node.set_property(StyleProperty::Opacity, 0.0_f32.into())
        .expect("set initial opacity");

    let presence = use_presence().expect("presence card is inside PresenceShow");
    let hold = Rc::new(presence.hold());
    let animation = Rc::new(Cell::new(None));
    let frame = Rc::new(Cell::new(None));
    on_cleanup({
        let (document, frame, animation) = (document.clone(), frame.clone(), animation.clone());
        move || stop(&document, &frame, &animation)
    });
    let weak = node.downgrade();
    create_effect(move || {
        let present = presence.is_present();
        let Some(node) = weak.upgrade() else { return };
        let from = node.computed_style().expect("read current opacity").opacity;
        stop(&document, &frame, &animation);
        let to = if present { 1.0_f32 } else { 0.0_f32 };
        if super::reduced(&document) {
            node.set_property(StyleProperty::Opacity, to.into())
                .expect("set opacity without motion");
            if !present {
                hold.release();
            }
            return;
        }
        let id = node
            .animate(
                StyleProperty::Opacity,
                Keyframes::from_values(from, to),
                AnimationOptions {
                    duration_ms: DURATION,
                    fill: FillMode::Both,
                    ..Default::default()
                },
            )
            .expect("animate card opacity");
        animation.set(Some(id));
        if !present {
            wait_for_exit(&document, id, frame.clone(), hold.clone());
        }
    });
    node
}

fn stop(
    document: &Document,
    frame: &Cell<Option<AnimationFrameHandle>>,
    animation: &Cell<Option<AnimationId>>,
) {
    if let Some(frame) = frame.take() {
        document.cancel_animation_frame(frame);
    }
    if let Some(id) = animation.take() {
        document.cancel_animation(id).expect("cancel previous fade");
    }
}

fn wait_for_exit(
    document: &Document,
    id: AnimationId,
    frame: Rc<Cell<Option<AnimationFrameHandle>>>,
    hold: Rc<PresenceHold>,
) {
    frame.set(Some(document.request_animation_frame({
        let frame = frame.clone();
        move |_| {
            frame.set(None);
            let document = current_document();
            if document
                .animation_state(id)
                .expect("read exit effect")
                .finished
            {
                hold.release();
            } else {
                wait_for_exit(&document, id, frame, hold);
            }
        }
    })));
}
