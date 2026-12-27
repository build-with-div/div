//! Charts as inline SVG. Each fills the width of its box and measures it,
//! draws its marks as `<path>` in CSS pixels, and shows the values at the
//! pointer, or at the arrow keys, in a tooltip.
//!
//! Colors are CSS: a series names one, for example `var(--chart-1)`, so a
//! style sheet decides what it is in a light and in a dark theme.

mod cartesian;
mod path;
mod pie;
mod scale;
mod tooltip;
mod tween;

pub use cartesian::{cartesian, Chart, Mark, Table};
pub use pie::{pie, Pie};
#[cfg(test)]
pub use tween::DURATION;

use div::prelude::*;

/// One set of values: a line, the bars of one color, or a slice.
#[derive(Clone, Copy, PartialEq)]
pub struct Series {
    pub name: &'static str,
    pub color: &'static str,
    pub dashed: bool,
}

impl Series {
    pub const fn new(name: &'static str, color: &'static str) -> Self {
        Self {
            name,
            color,
            dashed: false,
        }
    }

    pub const fn dashed(self) -> Self {
        Self {
            dashed: true,
            ..self
        }
    }
}

/// What the person points at or has reached with the arrow keys: a category
/// or a slice, and the place in the chart's box the tooltip goes beside.
#[derive(Clone, Copy, Default, PartialEq)]
struct Hover {
    index: usize,
    x: f64,
    y: f64,
}

/// Which series the legend has switched off, and the one it points out.
#[derive(Clone, Copy)]
struct Choice {
    hidden: Signal<Vec<bool>>,
    pointed: Signal<Option<usize>>,
}

impl Choice {
    fn new(count: usize) -> Self {
        Self {
            hidden: create_signal(vec![false; count]),
            pointed: create_signal(None),
        }
    }

    fn is_hidden(&self, index: usize) -> bool {
        self.hidden.with(|hidden| hidden[index])
    }

    /// Whether another series is pointed out.
    fn is_faded(&self, index: usize) -> bool {
        self.pointed.get().is_some_and(|pointed| pointed != index)
    }

    /// Switch a series on or off. The last one on brings all back instead.
    fn toggle(&self, index: usize) {
        let mut hidden = self.hidden.get_untracked();
        hidden[index] = !hidden[index];
        if hidden.iter().all(|hidden| *hidden) {
            hidden.fill(false);
        }
        self.hidden.set(hidden);
    }
}

/// The legend: a button for each series that switches it off and on.
/// `detail` is a text after the name.
fn legend(
    id: &'static str,
    series: &'static [Series],
    choice: Choice,
    detail: impl Fn(usize) -> String + Clone + 'static,
) -> ViewNode {
    let items: Vec<ViewNode> = series
        .iter()
        .enumerate()
        .map(|(index, series)| {
            let detail = detail.clone();
            view! {
                <button type="button" class="legend-item" id={format!("{id}-legend-{index}")}
                        aria-pressed={!choice.is_hidden(index)}
                        on:click={move |_| choice.toggle(index)}
                        on:pointerenter={move |_| choice.pointed.set(Some(index))}
                        on:pointerleave={move |_| choice.pointed.set(None)}>
                    <span class="swatch" style={format!("background-color: {}", series.color)}></span>
                    <span>{series.name}</span>
                    <span class="muted">{detail(index)}</span>
                </button>
            }
        })
        .collect();
    view! { <div class="legend">{items}</div> }
}

/// A closure for `ref={..}` that keeps `size` at the element's border box.
fn measure(size: Signal<(f64, f64)>) -> impl Fn(&Element) + 'static {
    let observer = ResizeObserver::new(&current_document(), move |entries, _| {
        if let Some(entry) = entries.last() {
            let measured = entry.border_box_size;
            let measured = (measured.inline_size, measured.block_size);
            if size.get_untracked() != measured {
                size.set(measured);
            }
        }
    });
    on_cleanup({
        let observer = observer.clone();
        move || observer.disconnect()
    });
    move |element: &Element| observer.observe(element, ResizeObserverBox::BorderBox)
}

/// Where a pointer event is in the box of the element that listens.
fn local(event: &Event) -> Option<(f64, f64)> {
    let pointer = event.mouse_info()?;
    let rect = event.current_target()?.bounding_rect().ok()??;
    Some((
        pointer.client.x - f64::from(rect.x),
        pointer.client.y - f64::from(rect.y),
    ))
}

/// The category or slice the arrow keys go to from `at`.
fn key_target(event: &Event, at: Option<usize>, count: usize) -> Option<usize> {
    let last = count.checked_sub(1)?;
    let next = match event.key()? {
        Key::ArrowRight => at.map_or(0, |at| (at + 1).min(last)),
        Key::ArrowLeft => at.map_or(last, |at| at.saturating_sub(1)),
        Key::Home => 0,
        Key::End => last,
        _ => return None,
    };
    event.prevent_default();
    Some(next)
}
