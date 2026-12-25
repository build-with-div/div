//! A pie with a hole and the total in it.

use std::f64::consts::TAU;
use std::rc::Rc;

use div::prelude::*;

use super::path::slice;
use super::tooltip::tooltip;
use super::tween::{tween, Values};
use super::{key_target, legend, local, measure, Choice, Hover, Series};

/// What stays the same while a pie is shown.
#[derive(Clone, Copy)]
pub struct Pie {
    /// The element id. Its parts have ids that start with it.
    pub id: &'static str,
    /// The accessible name.
    pub name: &'static str,
    pub series: &'static [Series],
    /// What the total counts.
    pub unit: &'static str,
    /// A value as text.
    pub format: fn(f64) -> String,
}

/// How much of the outer radius the hole takes.
const HOLE: f64 = 0.62;
/// How far the slice pointed at comes out.
const RAISE: f64 = 6.0;

/// Each value's part of the sum of those not hidden.
fn shares(values: &[f64], hidden: &[bool]) -> Vec<f64> {
    let seen: Vec<f64> = values
        .iter()
        .zip(hidden)
        .map(|(value, hidden)| if *hidden { 0.0 } else { value.max(0.0) })
        .collect();
    let sum: f64 = seen.iter().sum();
    seen.iter()
        .map(|value| if sum > 0.0 { value / sum } else { 0.0 })
        .collect()
}

/// The slice at `(x, y)` from the middle of a pie with the radius `outer`.
fn slice_at(shares: &[f64], x: f64, y: f64, outer: f64) -> Option<usize> {
    let distance = x.hypot(y);
    if distance > outer || distance < outer * HOLE {
        return None;
    }
    let turn = x.atan2(-y).rem_euclid(TAU) / TAU;
    let mut end = 0.0;
    shares.iter().position(|share| {
        end += share;
        turn < end
    })
}

/// A pie of `values`, one for each series.
pub fn pie(pie: Pie, values: Memo<Values>) -> ViewNode {
    let Pie { id, series, .. } = pie;
    let choice = Choice::new(series.len());
    let hover = create_signal(None::<Hover>);
    let size = create_signal((0.0_f64, 0.0_f64));
    let target = create_memo(move || {
        let values = values.get();
        choice
            .hidden
            .with(|hidden| Rc::new(shares(&values, hidden)))
    });
    let shown = tween(target, |shares| vec![0.0; shares.len()]);
    let radius = create_memo(move || {
        let (width, height) = size.get();
        (width.min(height) / 2.0 - RAISE).max(0.0)
    });
    let index = create_memo(move || hover.get().map(|hover| hover.index));

    let slices: Vec<ViewNode> = series
        .iter()
        .enumerate()
        .map(|(at, series)| {
            let path = move || {
                let shown = shown.get();
                let from: f64 = shown[..at].iter().sum();
                let radius = radius.get();
                let raised = index.get() == Some(at);
                let outer = radius + if raised { RAISE } else { 0.0 };
                slice(from * TAU, (from + shown[at]) * TAU, radius * HOLE, outer)
            };
            view! {
                <path id={format!("{id}-slice-{at}")} class="slice mark"
                      class:faded={choice.is_faded(at)} d={path()}
                      style={format!("fill: {}", series.color)}/>
            }
        })
        .collect();
    let middle = move || {
        let (width, height) = size.get();
        format!("translate({} {})", width / 2.0, height / 2.0)
    };

    let pointed = move |event: &Event| {
        let Some((x, y)) = local(event) else { return };
        let (width, height) = size.get_untracked();
        let radius = radius.get_untracked();
        let shares = target.get_untracked();
        let index = slice_at(&shares, x - width / 2.0, y - height / 2.0, radius);
        hover.set(index.map(|index| Hover { index, x, y }));
    };
    let key = move |event: &Event| {
        if event.key() == Some(Key::Escape) {
            hover.set(None);
            return;
        }
        let shares = target.get_untracked();
        // The keys walk through the slices that are there.
        let seen: Vec<usize> = (0..shares.len()).filter(|at| shares[*at] > 0.0).collect();
        let at = index
            .get_untracked()
            .and_then(|index| seen.iter().position(|seen| *seen == index));
        if let Some(next) = key_target(event, at, seen.len()) {
            let index = seen[next];
            let turn = (shares[..index].iter().sum::<f64>() + shares[index] / 2.0) * TAU;
            let distance = radius.get_untracked() * (1.0 + HOLE) / 2.0;
            let (width, height) = size.get_untracked();
            hover.set(Some(Hover {
                index,
                x: width / 2.0 + distance * turn.sin(),
                y: height / 2.0 - distance * turn.cos(),
            }));
        }
    };

    let percent = move |at: usize| format!("{:.0}%", 100.0 * target.get()[at]);
    let total = move || {
        let (values, hidden) = (values.get(), choice.hidden.get());
        let seen = values.iter().zip(&hidden).filter(|(_, hidden)| !**hidden);
        (pie.format)(seen.map(|(value, _)| *value).sum())
    };
    let tooltip = tooltip(
        id,
        series,
        choice,
        create_memo(move || hover.get()),
        size,
        true,
        move |_| pie.name.to_owned(),
        move |index, _| format!("{} ({})", (pie.format)(values.get()[index]), percent(index)),
    );
    view! {
        <div class="chart">
            <div class="plot" id={id} role="group" aria-label={pie.name} tabindex="0"
                 ref={measure(size)}
                 on:pointermove={pointed} on:pointerdown={pointed}
                 on:pointerleave={move |_| hover.set(None)}
                 on:keydown={key} on:blur={move |_| hover.set(None)}>
                <svg class="canvas" aria-hidden="true">
                    <g transform={middle()}>{slices}</g>
                </svg>
                <div class="total">
                    <span class="total-value" id={format!("{id}-total")}>{total()}</span>
                    <span class="muted">{pie.unit}</span>
                </div>
                {tooltip}
            </div>
            {legend(id, series, choice, percent)}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_leave_out_what_is_hidden() {
        assert_eq!(shares(&[1.0, 2.0, 1.0], &[false; 3]), [0.25, 0.5, 0.25]);
        assert_eq!(
            shares(&[1.0, 2.0, 1.0], &[false, true, false]),
            [0.5, 0.0, 0.5]
        );
        assert_eq!(shares(&[0.0], &[false]), [0.0]);
    }

    #[test]
    fn a_place_is_in_the_slice_around_it() {
        let shares = [0.25, 0.5, 0.25];
        assert_eq!(slice_at(&shares, 50.0, -60.0, 100.0), Some(0));
        assert_eq!(slice_at(&shares, 50.0, 60.0, 100.0), Some(1));
        assert_eq!(slice_at(&shares, -50.0, -60.0, 100.0), Some(2));
        assert_eq!(slice_at(&shares, 10.0, 10.0, 100.0), None);
        assert_eq!(slice_at(&shares, 100.0, 60.0, 100.0), None);
    }
}
