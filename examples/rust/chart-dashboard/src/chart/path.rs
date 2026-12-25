//! SVG path data of the marks.

use std::f64::consts::TAU;
use std::fmt::Write;

pub type Point = (f64, f64);

/// Add a smooth line through `points` to `path`, starting with the command
/// `start`. It is a cubic Hermite spline whose slopes are weighted harmonic
/// means of the neighbouring segments' slopes, and zero where those change
/// sign, so between two points it stays between their values (Fritsch and
/// Butland, "A method for constructing local monotone piecewise cubic
/// interpolants", 1984).
pub fn curve(path: &mut String, start: char, points: &[Point]) {
    let Some(first) = points.first() else {
        return;
    };
    write!(path, "{start}{:.2},{:.2}", first.0, first.1).unwrap();
    let secant = |index: usize| {
        let (from, to) = (points[index], points[index + 1]);
        (to.1 - from.1) / (to.0 - from.0)
    };
    let last = points.len() - 1;
    let slope = |index: usize| {
        if index == 0 {
            return secant(0);
        }
        if index == last {
            return secant(last - 1);
        }
        let (before, after) = (secant(index - 1), secant(index));
        if before * after <= 0.0 {
            return 0.0;
        }
        let left = points[index].0 - points[index - 1].0;
        let right = points[index + 1].0 - points[index].0;
        let (first, second) = (2.0 * right + left, right + 2.0 * left);
        (first + second) / (first / before + second / after)
    };
    for index in 1..points.len() {
        let (from, to) = (points[index - 1], points[index]);
        let third = (to.0 - from.0) / 3.0;
        write!(
            path,
            "C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2}",
            from.0 + third,
            from.1 + slope(index - 1) * third,
            to.0 - third,
            to.1 - slope(index) * third,
            to.0,
            to.1
        )
        .unwrap();
    }
}

/// Add a bar from `base` to `tip` to `path`, its two corners at the tip
/// rounded.
pub fn bar(path: &mut String, left: f64, width: f64, base: f64, tip: f64, radius: f64) {
    let length = (tip - base).abs();
    if width <= 0.0 || length <= 0.0 {
        return;
    }
    let radius = radius.min(width / 2.0).min(length);
    // Up from the base the corners turn right, down from it left.
    let (direction, sweep) = if tip < base { (-1.0, 1) } else { (1.0, 0) };
    let side = tip - direction * radius;
    let right = left + width;
    write!(
        path,
        "M{left:.2},{base:.2}V{side:.2}A{radius:.2},{radius:.2} 0 0 {sweep} {:.2},{tip:.2}\
         H{:.2}A{radius:.2},{radius:.2} 0 0 {sweep} {right:.2},{side:.2}V{base:.2}Z",
        left + radius,
        right - radius,
    )
    .unwrap();
}

/// The part of a ring around the origin between two angles, clockwise from
/// the top.
pub fn slice(from: f64, to: f64, inner: f64, outer: f64) -> String {
    if to <= from {
        return String::new();
    }
    let at = |radius: f64, angle: f64| {
        let (sin, cos) = angle.sin_cos();
        format!("{:.3},{:.3}", radius * sin, -radius * cos)
    };
    let arc = |radius: f64, from: f64, to: f64| {
        let sweep = u8::from(to > from);
        let large = u8::from((to - from).abs() > TAU / 2.0);
        format!("A{radius},{radius} 0 {large} {sweep} {}", at(radius, to))
    };
    if to - from >= TAU - 1e-9 {
        // An arc whose ends meet draws nothing, so a whole ring is four
        // halves, the inner two the other way round.
        let half = from + TAU / 2.0;
        return format!(
            "M{}{}{}ZM{}{}{}Z",
            at(outer, from),
            arc(outer, from, half),
            arc(outer, half, from + TAU),
            at(inner, from + TAU),
            arc(inner, from + TAU, half),
            arc(inner, half, from)
        );
    }
    format!(
        "M{}{}L{}{}Z",
        at(outer, from),
        arc(outer, from, to),
        at(inner, to),
        arc(inner, to, from)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curve_through_a_straight_line_is_straight() {
        let mut path = String::new();
        curve(&mut path, 'M', &[(0.0, 0.0), (30.0, 30.0), (60.0, 60.0)]);
        assert_eq!(
            path,
            "M0.00,0.00C10.00,10.00 20.00,20.00 30.00,30.00\
             C40.00,40.00 50.00,50.00 60.00,60.00"
        );
    }

    /// Every control point lies between the values of its segment's ends,
    /// so the curve does too (it is inside its control points' hull).
    #[test]
    fn a_curve_never_overshoots() {
        let values = [3.0, 90.0, 88.0, 10.0, 10.0, 70.0];
        let points: Vec<Point> = (0..6).map(|i| (i as f64 * 20.0, values[i])).collect();
        let mut path = String::new();
        curve(&mut path, 'M', &points);
        for (index, segment) in path.split('C').skip(1).enumerate() {
            let (low, high) = (
                values[index].min(values[index + 1]),
                values[index].max(values[index + 1]),
            );
            for point in segment.split(' ') {
                let y: f64 = point.split_once(',').unwrap().1.parse().unwrap();
                assert!((low..=high).contains(&y), "{y} in segment {index}");
            }
        }
    }

    #[test]
    fn bars_round_the_corners_at_their_tip() {
        let mut up = String::new();
        bar(&mut up, 10.0, 20.0, 100.0, 40.0, 4.0);
        assert_eq!(
            up,
            "M10.00,100.00V44.00A4.00,4.00 0 0 1 14.00,40.00H26.00\
             A4.00,4.00 0 0 1 30.00,44.00V100.00Z"
        );
        let mut down = String::new();
        bar(&mut down, 10.0, 20.0, 100.0, 160.0, 4.0);
        assert!(down.starts_with("M10.00,100.00V156.00A4.00,4.00 0 0 0 14.00,160.00"));
        let mut empty = String::new();
        bar(&mut empty, 10.0, 20.0, 100.0, 100.0, 4.0);
        assert_eq!(empty, "");
    }

    #[test]
    fn slices_run_clockwise_from_the_top() {
        assert_eq!(
            slice(0.0, TAU / 4.0, 50.0, 100.0),
            "M0.000,-100.000A100,100 0 0 1 100.000,-0.000L50.000,-0.000\
             A50,50 0 0 0 0.000,-50.000Z"
        );
        assert!(slice(0.0, TAU, 50.0, 100.0).matches('A').count() == 4);
        assert_eq!(slice(1.0, 1.0, 50.0, 100.0), "");
    }
}
