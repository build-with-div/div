//! The box with the values at the pointer.

use div::prelude::*;

use super::{measure, Choice, Hover, Series};

/// How far the tooltip stays from the pointer.
const DISTANCE: f64 = 14.0;

/// Where a box of `size` goes so that it is beside `at` and inside a chart
/// `width` by `height`: to the right, or to the left where that is too
/// narrow.
fn place(at: Hover, size: (f64, f64), width: f64, height: f64) -> (f64, f64) {
    let right = at.x + DISTANCE;
    let left = at.x - DISTANCE - size.0;
    let x = if right + size.0 <= width || left < 0.0 {
        right.min(width - size.0).max(0.0)
    } else {
        left
    };
    let y = (at.y + DISTANCE).min(height - size.1).max(0.0);
    (x.round(), y.round())
}

/// The tooltip of a chart whose box has the size `chart`. `title` and
/// `value` give the texts for a category and, of `value`, a series. With
/// `only`, it has the one row of the series the pointer is at.
#[allow(clippy::too_many_arguments)]
pub fn tooltip(
    id: &'static str,
    series: &'static [Series],
    choice: Choice,
    hover: Memo<Option<Hover>>,
    chart: Signal<(f64, f64)>,
    only: bool,
    title: impl Fn(usize) -> String + 'static,
    value: impl Fn(usize, usize) -> String + Clone + 'static,
) -> ViewNode {
    // It keeps its last texts while it goes away.
    let at = create_signal(Hover::default());
    create_effect(move || {
        if let Some(hover) = hover.get() {
            at.set(hover);
        }
    });
    let index = create_memo(move || at.get().index);
    let size = create_signal((0.0, 0.0));
    let place = create_memo(move || {
        let (width, height) = chart.get();
        place(at.get(), size.get(), width, height)
    });
    let rows: Vec<ViewNode> = series
        .iter()
        .enumerate()
        .map(|(row, series)| {
            let value = value.clone();
            view! {
                <div class="tooltip-row"
                     class:off={choice.is_hidden(row) || (only && index.get() != row)}>
                    <span class="swatch" style={format!("background-color: {}", series.color)}></span>
                    <span class="muted">{series.name}</span>
                    <span class="tooltip-value">{value(index.get(), row)}</span>
                </div>
            }
        })
        .collect();
    view! {
        <div class="tooltip" id={format!("{id}-tooltip")} role="status"
             class:open={hover.get().is_some()} ref={measure(size)}
             style:left={format!("{}px", place.get().0)}
             style:top={format!("{}px", place.get().1)}>
            <div class="tooltip-title">{title(index.get())}</div>
            {rows}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_turns_to_the_side_with_room() {
        let at = |x, y| Hover { index: 0, x, y };
        let place = |hover| place(hover, (120.0, 60.0), 400.0, 200.0);
        assert_eq!(place(at(100.0, 20.0)), (114.0, 34.0));
        assert_eq!(place(at(300.0, 20.0)), (166.0, 34.0));
        // It never leaves the box.
        assert_eq!(place(at(100.0, 190.0)), (114.0, 140.0));
        assert_eq!(
            super::place(at(60.0, 0.0), (120.0, 60.0), 130.0, 200.0),
            (10.0, 14.0)
        );
    }
}
