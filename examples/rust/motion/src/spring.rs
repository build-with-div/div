//! Sample an underdamped unit-mass spring into linear transform keyframes.

use div::AnimationId;
use div::prelude::*;
use std::f64::consts::PI;

pub(crate) const DURATION_MS: f64 = 1200.0;
const SAMPLES: usize = 120;
const DECAY: f64 = 20.0;
const FREQUENCY: f64 = 10.0 * PI;

/// The displacement from `to` satisfies x'' + 2βx' + (β² + ω²)x = 0.
#[derive(Clone, Copy)]
struct Curve {
    from: f32,
    to: f32,
    velocity: f64,
}

impl Curve {
    fn at(self, time: f64) -> (f32, f64) {
        let a = f64::from(self.from - self.to);
        let b = (self.velocity + DECAY * a) / FREQUENCY;
        let (sin, cos) = (FREQUENCY * time).sin_cos();
        let decay = (-DECAY * time).exp();
        let wave = a * cos + b * sin;
        let slope = FREQUENCY * (b * cos - a * sin);
        (
            (f64::from(self.to) + decay * wave) as f32,
            decay * (slope - DECAY * wave),
        )
    }
}

pub(crate) struct Flight {
    id: AnimationId,
    curve: Curve,
}

impl Flight {
    pub(crate) fn cancel(self, document: &Document) -> Result<f64, Error> {
        let state = document.animation_state(self.id)?;
        let velocity = if state.finished {
            0.0
        } else {
            self.curve.at(state.current_time_ms / 1000.0).1
        };
        document.cancel_animation(self.id)?;
        Ok(velocity)
    }
}

pub(crate) fn translate(x: f32, y: f32) -> TransformList {
    TransformList(vec![TransformOperation::Translate(
        LengthValue::px(x),
        LengthValue::px(y),
    )])
}

pub(crate) fn move_x(node: &Element, x: f32) -> Result<(), Error> {
    node.set_property(StyleProperty::Transform, translate(x, 0.0).into())
}

pub(crate) fn start(
    node: &Element,
    from: f32,
    to: f32,
    velocity: f64,
) -> Result<Option<Flight>, Error> {
    // The underlying value is the resting position; no permanent fill effect is needed.
    move_x(node, to)?;
    if super::reduced(&current_document()) || (from == to && velocity == 0.0) {
        return Ok(None);
    }
    let curve = Curve { from, to, velocity };
    let frames = (0..=SAMPLES)
        .map(|sample| {
            let offset = sample as f64 / SAMPLES as f64;
            let x = if sample == SAMPLES {
                to
            } else {
                curve.at(offset * DURATION_MS / 1000.0).0
            };
            Keyframe::new(offset, translate(x, 0.0))
        })
        .collect();
    let id = node.animate(
        StyleProperty::Transform,
        Keyframes::new(frames).expect("ordered spring samples"),
        AnimationOptions {
            duration_ms: DURATION_MS,
            ..Default::default()
        },
    )?;
    Ok(Some(Flight { id, curve }))
}
