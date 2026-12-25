//! A multi-track sequence on the document timeline, with explicit cue offsets.

use crate::spring::translate;
use div::AnimationId;
use div::prelude::*;
use std::cell::Cell;

const DURATION_MS: f64 = 480.0;

pub(crate) fn panel() -> ViewNode {
    let chip = create_node_ref();
    let active = Cell::new(None);
    view! {
        <section>
            <h2>"Keyframe sequence"</h2>
            <button id="play-sequence" type="button" on:click={move |_| {
                let chip = chip.get().expect("mounted sequence chip");
                play(&chip, &active).expect("play sequence");
            }}>"Play sequence"</button>
            <span id="sequence-chip"> <span ref={chip} id="sequence-mark">"◆"</span></span>
        </section>
    }
}

fn play(chip: &Element, active: &Cell<Option<[AnimationId; 2]>>) -> Result<(), Error> {
    let document = current_document();
    let style = chip.computed_style()?;
    if let Some(ids) = active.take() {
        for id in ids {
            document.cancel_animation(id)?;
        }
    }
    if super::reduced(&document) {
        return Ok(());
    }
    let options = AnimationOptions {
        duration_ms: DURATION_MS,
        ..Default::default()
    };
    let position = chip.animate(
        StyleProperty::Transform,
        Keyframes::new(vec![
            Keyframe::new(0.0, translate(style.transform.e, 0.0)),
            Keyframe::new(0.25, translate(-8.0, 0.0)),
            Keyframe::new(0.5, translate(64.0, 0.0)),
            Keyframe::new(1.0, translate(0.0, 0.0)),
        ])
        .expect("ordered position cues"),
        options.clone(),
    )?;
    let opacity = chip.animate(
        StyleProperty::Opacity,
        Keyframes::new(vec![
            Keyframe::new(0.0, style.opacity),
            Keyframe::new(0.25, 0.5_f32),
            Keyframe::new(0.5, 1.0_f32),
            Keyframe::new(1.0, 1.0_f32),
        ])
        .expect("ordered opacity cues"),
        options,
    )?;
    active.set(Some([position, opacity]));
    Ok(())
}
