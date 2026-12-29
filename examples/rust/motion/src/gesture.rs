//! A captured drag and keyboard-friendly toggle share a spring-driven knob.

use crate::spring::{self, Flight};
use div::prelude::*;
use std::{cell::RefCell, rc::Rc};

struct State {
    right: Signal<bool>,
    drag: Option<Drag>,
    flight: Option<Flight>,
}

#[derive(Clone, Copy)]
struct Drag {
    pointer: PointerId,
    start: f32,
    from: f32,
}

pub(crate) fn panel() -> ViewNode {
    let track = create_node_ref();
    let knob = create_node_ref();
    let right = create_signal(false);
    let state = Rc::new(RefCell::new(State {
        right,
        drag: None,
        flight: None,
    }));
    let toggle = state.clone();
    let start = state.clone();
    let moved = state.clone();
    let ended = state.clone();
    let cancelled = state.clone();
    view! {
        <section>
            <h2>"Spring and drag"</h2>
            <button id="spring-toggle" type="button" aria-pressed={right.get()} on:click={move |_| {
                let (track, knob) = nodes(track, knob);
                let mut state = toggle.borrow_mut();
                if state.drag.is_none() {
                    let right = !state.right.get_untracked();
                    settle(&track, &knob, &mut state, right);
                }
            }}>"Toggle spring"</button>
            <div id="spring-track" ref={track}>
                <div id="spring-knob" ref={knob}
                    on:pointerdown={move |event: &Event| {
                        let (_, knob) = nodes(track, knob);
                        let Some(pointer) = event.pointer_info() else { return };
                        let mut state = start.borrow_mut();
                        if state.drag.is_some() || pointer.mouse.button != Some(MouseButton::Main) {
                            return;
                        }
                        let from = position(&knob);
                        cancel(&mut state);
                        spring::move_x(&knob, from).expect("hold current spring position");
                        knob.set_pointer_capture(pointer.pointer_id).expect("capture drag pointer");
                        state.drag = Some(Drag {
                            pointer: pointer.pointer_id,
                            start: event.mouse_x,
                            from,
                        });
                        event.prevent_default();
                    }}
                    on:pointermove={move |event: &Event| {
                        let (track, knob) = nodes(track, knob);
                        if let Some(drag) = matching_drag(&moved.borrow(), event) {
                            spring::move_x(&knob, drag_x(drag, event, travel(&track, &knob)))
                                .expect("move captured knob");
                        }
                    }}
                    on:pointerup={move |event: &Event| {
                        let (track, knob) = nodes(track, knob);
                        let mut state = ended.borrow_mut();
                        if let Some(drag) = matching_drag(&state, event) {
                            let limit = travel(&track, &knob);
                            let x = drag_x(drag, event, limit);
                            spring::move_x(&knob, x).expect("apply release point");
                            settle(&track, &knob, &mut state, x > limit / 2.0);
                        }
                    }}
                    on:pointercancel={move |event: &Event| restore(track, knob, &cancelled, event)}
                    on:lostpointercapture={move |event: &Event| restore(track, knob, &state, event)}
                >"Drag"</div>
            </div>
        </section>
    }
}

fn nodes(track: NodeRef, knob: NodeRef) -> (Element, Element) {
    (
        track.get().expect("mounted spring track"),
        knob.get().expect("mounted spring knob"),
    )
}

fn position(knob: &Element) -> f32 {
    knob.computed_style()
        .expect("read current spring position")
        .transform
        .e
}

fn travel(track: &Element, knob: &Element) -> f32 {
    (track.width().expect("measure track") - knob.width().expect("measure knob")).max(0.0)
}

fn matching_drag(state: &State, event: &Event) -> Option<Drag> {
    let pointer = event.pointer_info()?.pointer_id;
    state.drag.filter(|drag| drag.pointer == pointer)
}

fn drag_x(drag: Drag, event: &Event, limit: f32) -> f32 {
    (drag.from + event.mouse_x - drag.start).clamp(0.0, limit)
}

fn restore(track: NodeRef, knob: NodeRef, state: &RefCell<State>, event: &Event) {
    let (track, knob) = nodes(track, knob);
    let mut state = state.borrow_mut();
    if matching_drag(&state, event).is_some() {
        let right = state.right.get_untracked();
        settle(&track, &knob, &mut state, right);
    }
}

fn cancel(state: &mut State) -> f64 {
    state.flight.take().map_or(0.0, |flight| {
        flight
            .cancel(&current_document())
            .expect("cancel spring flight")
    })
}

fn settle(track: &Element, knob: &Element, state: &mut State, right: bool) {
    let from = position(knob);
    let velocity = cancel(state);
    let to = if right { travel(track, knob) } else { 0.0 };
    state.drag = None;
    state.right.set(right);
    state.flight = spring::start(knob, from, to, velocity).expect("start spring flight");
}
