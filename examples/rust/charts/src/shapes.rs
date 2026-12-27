//! The path data of the charts.

use std::f64::consts::TAU;
use std::fmt::Write;

/// A plot area: values from 0 to `top` over `width` by `height` units.
#[derive(Clone, Copy)]
pub struct Plot {
    pub width: f64,
    pub height: f64,
    pub top: f64,
}

impl Plot {
    /// The middle of the slot of value `index` of `count`.
    pub fn x(&self, index: usize, count: usize) -> f64 {
        self.width * (index as f64 + 0.5) / count as f64
    }

    pub fn y(&self, value: f64) -> f64 {
        self.height * (1.0 - value / self.top)
    }

    /// The slot at `x`.
    pub fn index(&self, x: f64, count: usize) -> usize {
        ((x / self.width * count as f64).max(0.0) as usize).min(count - 1)
    }

    /// A smooth line through the values. Each segment's control points are a
    /// third of the way along, at the height the neighbouring values' slope
    /// gives, kept between the two values so that the line never overshoots.
    pub fn line(&self, values: &[f64]) -> String {
        let count = values.len();
        let point = |index: usize| (self.x(index, count), self.y(values[index]));
        let slope = |index: usize| {
            let (before, after) = (
                point(index.saturating_sub(1)),
                point((index + 1).min(count - 1)),
            );
            (after.1 - before.1) / (after.0 - before.0)
        };
        let mut path = String::new();
        for index in 0..count {
            let (x, y) = point(index);
            if index == 0 {
                write!(path, "M{x:.2},{y:.2}").unwrap();
                continue;
            }
            let (from_x, from_y) = point(index - 1);
            let step = (x - from_x) / 3.0;
            let (low, high) = (from_y.min(y), from_y.max(y));
            let first = (from_y + slope(index - 1) * step).clamp(low, high);
            let second = (y - slope(index) * step).clamp(low, high);
            write!(
                path,
                "C{:.2},{first:.2} {:.2},{second:.2} {x:.2},{y:.2}",
                from_x + step,
                x - step
            )
            .unwrap();
        }
        path
    }

    /// The area under [`Plot::line`].
    pub fn area(&self, values: &[f64]) -> String {
        let count = values.len();
        format!(
            "{}V{height}H{:.2}Z",
            self.line(values),
            self.x(0, count),
            height = self.height
        )
    }

    /// A bar in slot `index`, `width` wide, with rounded upper corners.
    pub fn bar(&self, index: usize, count: usize, value: f64, width: f64) -> String {
        let (left, top) = (self.x(index, count) - width / 2.0, self.y(value));
        let radius = 4.0_f64.min(self.height - top);
        format!(
            "M{left:.2},{base}V{:.2}a{radius},{radius} 0 0 1 {radius},-{radius}h{:.2}\
             a{radius},{radius} 0 0 1 {radius},{radius}V{base}Z",
            top + radius,
            width - 2.0 * radius,
            base = self.height
        )
    }
}

/// Slice `index` of a ring around the origin, clockwise from the top.
pub fn slice(values: &[f64], index: usize, inner: f64, outer: f64) -> String {
    let total: f64 = values.iter().sum();
    let start = TAU * values[..index].iter().sum::<f64>() / total;
    let end = start + TAU * values[index] / total;
    let at = |radius: f64, angle: f64| {
        let (sin, cos) = angle.sin_cos();
        format!("{:.3},{:.3}", radius * sin, -radius * cos)
    };
    let large = u8::from(end - start > TAU / 2.0);
    format!(
        "M{}A{outer},{outer} 0 {large} 1 {}L{}A{inner},{inner} 0 {large} 0 {}Z",
        at(outer, start),
        at(outer, end),
        at(inner, end),
        at(inner, start)
    )
}
