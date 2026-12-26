//! Line, area and bar charts: marks over categories, with two axes.

use std::rc::Rc;

use div::prelude::*;

use super::path::{bar, curve, Point};
use super::scale::{every, ticks};
use super::tooltip::tooltip;
use super::tween::{tween, Values};
use super::{key_target, legend, local, measure, Choice, Hover, Series};

#[derive(Clone, Copy, PartialEq)]
pub enum Mark {
    Line,
    /// A line with its area filled down to the axis.
    Area,
    Bar,
}

/// The figures of a chart: a label for each category and, for each series, a
/// value for each category.
#[derive(Clone, PartialEq, Default)]
pub struct Table {
    pub labels: Vec<String>,
    pub values: Vec<Vec<f64>>,
}

/// What stays the same while a chart is shown.
#[derive(Clone, Copy)]
pub struct Chart {
    /// The element id. Its parts have ids that start with it.
    pub id: &'static str,
    /// The accessible name.
    pub name: &'static str,
    pub mark: Mark,
    pub series: &'static [Series],
    /// A value as text, on the axis and in the tooltip.
    pub format: fn(f64) -> String,
}

/// Space above the plot, so that half a label fits.
const TOP: f64 = 10.0;
/// Space below the plot for the category labels.
const BOTTOM: f64 = 28.0;
/// The height of a line of an axis label.
const LINE: f64 = 16.0;
/// Space between the value labels and the plot.
const GUTTER: f64 = 10.0;
/// The least space between two category labels.
const LABEL_GAP: f64 = 8.0;
/// How many steps the value axis has, about.
const STEPS: usize = 4;
/// How much of a category's width its bars take.
const BAND: f64 = 0.7;
/// The space between two bars of one category.
const BAR_GAP: f64 = 3.0;

/// The values to draw, in one list so that a change can move them together:
/// the lower and the upper end of the value axis; for each series, the part
/// of a category's width where its bars start and how much they take; then
/// for each series and category the value where a mark starts and ends.
fn targets(table: &Table, hidden: &[bool], stacked: bool, zero: bool) -> (Vec<f64>, Vec<f64>) {
    let count = table.labels.len();
    let shown = hidden.iter().filter(|hidden| !**hidden).count().max(1);
    let mut slots = Vec::new();
    let mut spans = Vec::new();
    let (mut above, mut below) = (vec![0.0; count], vec![0.0; count]);
    let mut slot = 0;
    for (values, hidden) in table.values.iter().zip(hidden) {
        let width = 1.0 / shown as f64;
        if stacked {
            slots.extend([0.0, 1.0]);
        } else {
            let start = slot as f64 * width;
            slots.extend([start, if *hidden { 0.0 } else { width }]);
        }
        slot += usize::from(!hidden);
        for (index, value) in values.iter().enumerate() {
            let value = if *hidden { 0.0 } else { *value };
            let base = if !stacked {
                0.0
            } else if value < 0.0 {
                below[index]
            } else {
                above[index]
            };
            let end = base + value;
            above[index] = above[index].max(end);
            below[index] = below[index].min(end);
            spans.extend([base, end]);
        }
    }
    let mut high = above.iter().copied().fold(0.0, f64::max);
    let mut low = below.iter().copied().fold(0.0, f64::min);
    if !zero {
        let seen = || {
            let rows = table.values.iter().zip(hidden);
            rows.filter(|(_, hidden)| !**hidden)
                .flat_map(|(values, _)| values.iter().copied())
        };
        low = seen().fold(f64::INFINITY, f64::min);
        high = seen().fold(f64::NEG_INFINITY, f64::max);
        if !low.is_finite() {
            (low, high) = (0.0, 0.0);
        }
    }
    let steps = ticks(low, high, STEPS);
    let mut all = vec![steps[0], steps[steps.len() - 1]];
    all.extend(slots);
    all.extend(spans);
    (all, steps)
}

/// The marks before a chart enters: every one flat on its base.
fn flat(all: &[f64], series: usize) -> Vec<f64> {
    let mut all = all.to_vec();
    let base = 0.0_f64.clamp(all[0], all[1].max(all[0]));
    for span in all[2 + 2 * series..].chunks_exact_mut(2) {
        span.fill(base);
    }
    all
}

/// Where the plot is in the chart's box, and what its axes span.
#[derive(Clone, Copy, PartialEq)]
struct Frame {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
    count: usize,
    /// Categories are bands with their mark in the middle, not points.
    bands: bool,
}

impl Frame {
    fn step(&self) -> f64 {
        let parts = if self.bands {
            self.count
        } else {
            self.count.saturating_sub(1)
        };
        (self.right - self.left) / parts.max(1) as f64
    }

    fn x(&self, index: usize) -> f64 {
        let offset = if self.bands { 0.5 } else { 0.0 };
        self.left + (index as f64 + offset) * self.step()
    }

    fn y(&self, value: f64, low: f64, high: f64) -> f64 {
        self.bottom - (value - low) / (high - low) * (self.bottom - self.top)
    }

    /// The category at `x`, if `x` and `y` are over the plot.
    fn index(&self, x: f64, y: f64) -> Option<usize> {
        let margin = if self.bands { 0.0 } else { GUTTER };
        let over = x >= self.left - margin
            && x <= self.right + margin
            && y >= 0.0
            && y <= self.bottom + BOTTOM;
        if !over || self.count == 0 || self.right <= self.left {
            return None;
        }
        let offset = if self.bands { 0.5 } else { 0.0 };
        let index = ((x - self.left) / self.step() - offset).round().max(0.0);
        Some((index as usize).min(self.count - 1))
    }

    /// The path data of the line of `series`, one of `series_count`, from
    /// the values of [`targets`].
    fn line(&self, all: &[f64], series: usize, series_count: usize) -> String {
        let mut path = String::new();
        curve(&mut path, 'M', &self.edge(all, series, series_count, 1));
        path
    }

    fn area(&self, all: &[f64], series: usize, series_count: usize) -> String {
        let mut path = String::new();
        curve(&mut path, 'M', &self.edge(all, series, series_count, 1));
        let mut base = self.edge(all, series, series_count, 0);
        base.reverse();
        if !base.is_empty() {
            curve(&mut path, 'L', &base);
            path.push('Z');
        }
        path
    }

    fn bars(&self, all: &[f64], series: usize, series_count: usize) -> String {
        let mut path = String::new();
        let band = self.step() * BAND;
        let (start, part) = (all[2 + 2 * series], all[3 + 2 * series]);
        let gap = if part < 1.0 {
            BAR_GAP.min(band * part / 4.0)
        } else {
            0.0
        };
        let base = self.edge(all, series, series_count, 0);
        let tip = self.edge(all, series, series_count, 1);
        for (index, (base, tip)) in base.iter().zip(&tip).enumerate() {
            // In a stack only the outermost bar has round corners.
            let outermost = (series + 1..series_count).all(|above| {
                let at = 2 + 2 * series_count + 2 * (above * self.count + index);
                let length = match all.get(at..at + 2) {
                    Some(span) => span[1] - span[0],
                    None => 0.0,
                };
                // Another one goes on in this one's direction.
                length * (base.1 - tip.1) <= 0.0
            });
            let radius = if outermost || part < 1.0 { 4.0 } else { 0.0 };
            let left = base.0 - band / 2.0 + band * start + gap / 2.0;
            bar(&mut path, left, band * part - gap, base.1, tip.1, radius);
        }
        path
    }

    /// The points where the marks of a series start, `end` 0, or end, 1.
    fn edge(&self, all: &[f64], series: usize, series_count: usize, end: usize) -> Vec<Point> {
        let first = 2 + 2 * series_count + 2 * series * self.count;
        (0..self.count)
            .filter_map(|index| {
                let value = *all.get(first + 2 * index + end)?;
                Some((self.x(index), self.y(value, all[0], all[1])))
            })
            .collect()
    }
}

/// A chart of `table`. Bars and areas stand on each other while `stacked` is
/// true. A line's axis covers its values, the other marks' starts at zero.
pub fn cartesian(chart: Chart, table: Memo<Rc<Table>>, stacked: Signal<bool>) -> ViewNode {
    let Chart {
        id, mark, series, ..
    } = chart;
    let count = series.len();
    let choice = Choice::new(count);
    let hover = create_signal(None::<Hover>);
    let size = create_signal((0.0, 0.0));
    // The box of the widest label of each axis.
    let widest_value = create_signal((0.0, 0.0));
    let widest_label = create_signal((0.0, 0.0));

    let target = create_memo(move || {
        let table = table.get();
        choice.hidden.with(|hidden| {
            let (all, steps) = targets(&table, hidden, stacked.get(), mark != Mark::Line);
            (Rc::new(all), Rc::new(steps))
        })
    });
    let steps = create_memo(move || target.get().1);
    let shown: Signal<Values> = tween(create_memo(move || target.get().0), move |all| {
        flat(all, count)
    });
    let labels = create_memo(move || table.get().labels.clone());
    let frame = create_memo(move || {
        let (width, height) = size.get();
        let bands = mark == Mark::Bar;
        let edge = if bands {
            0.0
        } else {
            widest_label.get().0 / 2.0
        };
        let left = (widest_value.get().0 + GUTTER).max(edge).ceil();
        Frame {
            left,
            right: (width - edge).floor().max(left),
            top: TOP,
            bottom: (height - BOTTOM).max(TOP),
            count: labels.with(Vec::len),
            bands,
        }
    });
    // Fewer categories than before may end left of the one pointed at.
    let hovered = create_memo(move || hover.get().filter(|hover| hover.index < frame.get().count));
    let index = create_memo(move || hovered.get().map(|hover| hover.index));

    let pointed = move |event: &Event| {
        let Some((x, y)) = local(event) else { return };
        let index = frame.get_untracked().index(x, y);
        hover.set(index.map(|index| Hover { index, x, y }));
    };
    let key = move |event: &Event| {
        if event.key() == Some(Key::Escape) {
            hover.set(None);
            return;
        }
        let frame = frame.get_untracked();
        let at = index.get_untracked();
        if let Some(index) = key_target(event, at, frame.count) {
            let (x, y) = (frame.x(index), frame.top);
            hover.set(Some(Hover { index, x, y }));
        }
    };
    let title =
        move |index: usize| labels.with(|labels| labels.get(index).cloned().unwrap_or_default());
    let value = move |index: usize, series: usize| {
        let value = table.with(|table| table.values[series].get(index).copied());
        value.map(chart.format).unwrap_or_default()
    };
    let tooltip = tooltip(id, series, choice, hovered, size, false, title, value);

    let plot = Plot {
        chart,
        choice,
        shown,
        frame,
        index,
    };
    view! {
        <div class="chart">
            <div class="plot" id={id} role="group" aria-label={chart.name} tabindex="0"
                 ref={measure(size)}
                 on:pointermove={pointed} on:pointerdown={pointed}
                 on:pointerleave={move |_| hover.set(None)}
                 on:keydown={key} on:blur={move |_| hover.set(None)}>
                {plot.drawing(steps, labels, widest_label)}
                <div class="ruler" aria-hidden="true" ref={measure(widest_value)}>
                    {ruler(move || steps.with(|steps| steps.iter().map(|step| (chart.format)(*step)).collect()))}
                </div>
                <div class="ruler" aria-hidden="true" ref={measure(widest_label)}>
                    {ruler(move || labels.get())}
                </div>
                {tooltip}
            </div>
            {legend(id, series, choice, |_| String::new())}
        </div>
    }
}

/// The texts of an axis once more, unseen, so that their box is as wide as
/// the widest.
fn ruler(texts: impl Fn() -> Vec<String> + 'static) -> ViewNode {
    For(texts, String::clone, |text| view! { <div>{text}</div> })
}

/// What the parts of a chart are drawn from.
#[derive(Clone, Copy)]
struct Plot {
    chart: Chart,
    choice: Choice,
    shown: Signal<Values>,
    frame: Memo<Frame>,
    /// The category pointed at.
    index: Memo<Option<usize>>,
}

impl Plot {
    /// Where a value is now, if that is in the plot.
    fn y(&self, value: f64) -> Option<f64> {
        let (frame, shown) = (self.frame.get(), self.shown.get());
        let y = frame.y(value, shown[0], shown[1]);
        (frame.top - 1.0..=frame.bottom + 1.0)
            .contains(&y)
            .then_some(y)
    }

    fn drawing(
        self,
        steps: Memo<Rc<Vec<f64>>>,
        labels: Memo<Vec<String>>,
        widest_label: Signal<(f64, f64)>,
    ) -> ViewNode {
        let Chart {
            id, mark, series, ..
        } = self.chart;
        let grid = move || {
            let frame = self.frame.get();
            let steps = steps.get();
            let lines = steps.iter().filter_map(|step| self.y(*step));
            lines
                .map(|y| format!("M{:.2},{y:.2}H{:.2}", frame.left, frame.right))
                .collect::<String>()
        };
        let cursor = move || {
            let frame = self.frame.get();
            let x = frame.x(self.index.get().unwrap_or(0));
            let (half, top, bottom) = (frame.step() / 2.0, frame.top, frame.bottom);
            if frame.bands {
                format!(
                    "M{:.2},{top}H{:.2}V{bottom}H{:.2}Z",
                    x - half,
                    x + half,
                    x - half
                )
            } else {
                format!("M{x:.2},{top}V{bottom}")
            }
        };
        let cursor = view! {
            <path id={format!("{id}-cursor")} class="cursor" class:band={mark == Mark::Bar}
                  class:open={self.index.get().is_some()} d={cursor()}/>
        };
        // Behind bars, but over areas and lines.
        let (behind, above) = if mark == Mark::Bar {
            (Some(cursor), None)
        } else {
            (None, Some(cursor))
        };
        let all = 0..series.len();
        let gradients: Vec<ViewNode> = match mark {
            Mark::Area => all.clone().map(|at| self.gradient(at)).collect(),
            _ => Vec::new(),
        };
        let marks: Vec<ViewNode> = all.clone().map(|at| self.mark(at)).collect();
        let dots: Vec<ViewNode> = match mark {
            Mark::Bar => Vec::new(),
            _ => all.map(|at| self.dot(at)).collect(),
        };
        view! {
            <svg class="canvas" aria-hidden="true">
                <defs>{gradients}</defs>
                <path class="grid" d={grid()}/>
                {behind}
                {marks}
                {above}
                <g class="dots" class:open={self.index.get().is_some()}>{dots}</g>
                {self.value_labels(steps)}
                {self.category_labels(labels, widest_label)}
            </svg>
        }
    }

    fn gradient(self, at: usize) -> ViewNode {
        let color = format!("stop-color: {}", self.chart.series[at].color);
        view! {
            <linearGradient id={format!("{}-fill-{at}", self.chart.id)} x2="0" y2="1">
                <stop offset="0.05" stop-opacity="0.6" style={color.clone()}/>
                <stop offset="0.95" stop-opacity="0.08" style={color}/>
            </linearGradient>
        }
    }

    fn mark(self, at: usize) -> ViewNode {
        let Chart {
            id, mark, series, ..
        } = self.chart;
        let (choice, count) = (self.choice, series.len());
        let body = move || {
            let (frame, shown) = (self.frame.get(), self.shown.get());
            match mark {
                Mark::Line => None,
                Mark::Area => Some(frame.area(&shown, at, count)),
                Mark::Bar => Some(frame.bars(&shown, at, count)),
            }
        };
        let line = move || {
            let (frame, shown) = (self.frame.get(), self.shown.get());
            (mark != Mark::Bar).then(|| frame.line(&shown, at, count))
        };
        let color = series[at].color;
        let fill = match mark {
            Mark::Area => format!("fill: url(#{id}-fill-{at})"),
            _ => format!("fill: {color}"),
        };
        view! {
            <g class="mark" class:faded={choice.is_faded(at)} class:off={choice.is_hidden(at)}>
                <path id={format!("{id}-body-{at}")} d={body()} style={fill}/>
                <path id={format!("{id}-line-{at}")} class="line" class:dashed={series[at].dashed}
                      d={line()} style={format!("stroke: {color}")}/>
            </g>
        }
    }

    /// The mark of a series at the category pointed at.
    fn dot(self, at: usize) -> ViewNode {
        let series = self.chart.series;
        let place = move |axis: fn(Point) -> f64| {
            let points = self
                .frame
                .get()
                .edge(&self.shown.get(), at, series.len(), 1);
            let point = points.get(self.index.get().unwrap_or(0)).copied();
            point.map(|point| format!("{:.2}", axis(point)))
        };
        view! {
            <circle class="dot" r="4.5" class:off={self.choice.is_hidden(at)}
                    cx={place(|point| point.0)} cy={place(|point| point.1)}
                    style={format!("fill: {}", series[at].color)}/>
        }
    }

    fn value_labels(self, steps: Memo<Rc<Vec<f64>>>) -> ViewNode {
        For(
            move || steps.get().to_vec(),
            |step| step.to_bits(),
            move |step| {
                let x = move || (self.frame.get().left - GUTTER).max(0.0);
                // A label that the moving axis has not reached yet waits.
                view! {
                    <text class="value-label" class:off={self.y(step).is_none()}
                          text-anchor="end" dominant-baseline="central"
                          x={format!("{:.2}", x())}
                          y={format!("{:.2}", self.y(step).unwrap_or(0.0))}>
                        {(self.chart.format)(step)}
                    </text>
                }
            },
        )
    }

    /// The labels of the categories, as many as have room.
    fn category_labels(self, labels: Memo<Vec<String>>, widest: Signal<(f64, f64)>) -> ViewNode {
        let with_room = move || {
            let every = every(widest.get().0, LABEL_GAP, self.frame.get().step());
            let labels = labels.get().into_iter().enumerate();
            labels
                .filter(|(index, _)| index % every == 0)
                .collect::<Vec<_>>()
        };
        For(with_room, Clone::clone, move |(index, label)| {
            // In the middle of the line under the plot.
            let y = move || self.frame.get().bottom + BOTTOM - LINE / 2.0;
            view! {
                <text class="category-label" text-anchor="middle" dominant-baseline="central"
                      x={format!("{:.2}", self.frame.get().x(index))}
                      y={format!("{:.2}", y())}>{label}</text>
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Table {
        Table {
            labels: vec!["a".into(), "b".into()],
            values: vec![vec![10.0, 20.0], vec![30.0, 40.0]],
        }
    }

    #[test]
    fn stacked_marks_stand_on_each_other() {
        let (all, steps) = targets(&table(), &[false, false], true, true);
        assert_eq!(steps, [0.0, 20.0, 40.0, 60.0]);
        assert_eq!(all[..6], [0.0, 60.0, 0.0, 1.0, 0.0, 1.0]);
        assert_eq!(all[6..], [0.0, 10.0, 0.0, 20.0, 10.0, 40.0, 20.0, 60.0]);
    }

    #[test]
    fn a_hidden_series_gives_its_place_to_the_others() {
        let (all, _) = targets(&table(), &[false, false], false, true);
        assert_eq!(all[2..6], [0.0, 0.5, 0.5, 0.5]);
        let (all, _) = targets(&table(), &[true, false], false, true);
        assert_eq!(all[2..6], [0.0, 0.0, 0.0, 1.0]);
        let (all, steps) = targets(&table(), &[false, true], false, true);
        assert_eq!(steps, [0.0, 5.0, 10.0, 15.0, 20.0]);
        assert_eq!(all[10..], [0.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn a_place_belongs_to_the_nearest_category() {
        let mut frame = Frame {
            left: 50.0,
            right: 250.0,
            top: 10.0,
            bottom: 110.0,
            count: 5,
            bands: false,
        };
        assert_eq!(frame.index(74.0, 50.0), Some(0));
        assert_eq!(frame.index(76.0, 50.0), Some(1));
        assert_eq!(frame.index(20.0, 50.0), None);
        assert_eq!(frame.y(25.0, 0.0, 100.0), 85.0);
        frame.bands = true;
        assert_eq!(frame.index(89.0, 50.0), Some(0));
        assert_eq!(frame.index(91.0, 50.0), Some(1));
        assert_eq!(frame.index(250.0, 50.0), Some(4));
    }
}
