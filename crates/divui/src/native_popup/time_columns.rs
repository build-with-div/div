//! The columns of hours, minutes and seconds in a time picker.

use div_dom::DateUnit;

/// How many rows a column shows.
const SHOWN: i64 = 7;

/// A time of day in its parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Time {
    pub hour: i64,
    pub minute: i64,
    pub second: i64,
    pub milli: i64,
}

impl Time {
    pub(super) fn of_seconds(seconds: f64) -> Self {
        let millis = (seconds * 1000.0).round() as i64;
        Self {
            hour: millis / 3_600_000,
            minute: millis / 60_000 % 60,
            second: millis / 1000 % 60,
            milli: millis % 1000,
        }
    }

    /// The text of an input's value. `seconds`: the picker shows them, so
    /// the value has them too.
    pub(super) fn text(&self, seconds: bool) -> String {
        let mut text = format!("{:02}:{:02}", self.hour, self.minute);
        if seconds || self.second != 0 || self.milli != 0 {
            text.push_str(&format!(":{:02}", self.second));
        }
        if self.milli != 0 {
            text.push_str(format!(".{:03}", self.milli).trim_end_matches('0'));
        }
        text
    }
}

/// One column.
#[derive(Debug, Clone)]
pub(super) struct Column {
    pub unit: DateUnit,
    /// What the column offers, in order.
    pub values: Vec<i64>,
    /// How far the wheel turned the column.
    pub turned: i64,
}

impl Column {
    /// The columns for a field that goes in steps of `step` seconds from
    /// `base`, and whether a value has seconds.
    pub(super) fn all(step: Option<f64>, base: f64, seconds: bool) -> Vec<Self> {
        let step = step.map_or(0, |step| (step * 1000.0).round() as i64);
        let base = (base * 1000.0).round() as i64;
        // The values of a unit of `size` that some step reaches.
        let reached = |size: i64, next: i64| {
            let all: Vec<i64> = (0..next / size).collect();
            if step <= size || next % step != 0 || step % size != 0 {
                return all;
            }
            let hit = |value: &i64| (value * size - base).rem_euclid(step) < size;
            all.into_iter().filter(hit).collect()
        };
        let mut columns = vec![
            Self::new(DateUnit::Hour, (0..12).collect()),
            Self::new(DateUnit::Minute, reached(60_000, 3_600_000)),
        ];
        if seconds || step % 60_000 != 0 {
            columns.push(Self::new(DateUnit::Second, reached(1000, 60_000)));
        }
        columns.push(Self::new(DateUnit::Half, vec![0, 1]));
        columns
    }

    fn new(unit: DateUnit, values: Vec<i64>) -> Self {
        Self {
            unit,
            values,
            turned: 0,
        }
    }

    pub(super) fn value_in(&self, time: &Time) -> i64 {
        match self.unit {
            DateUnit::Hour => time.hour % 12,
            DateUnit::Minute => time.minute,
            DateUnit::Second => time.second,
            _ => time.hour / 12,
        }
    }

    pub(super) fn put(&self, value: i64, time: &mut Time) {
        match self.unit {
            DateUnit::Hour => time.hour = time.hour / 12 * 12 + value,
            DateUnit::Minute => time.minute = value,
            DateUnit::Second => time.second = value,
            _ => time.hour = time.hour % 12 + value * 12,
        }
    }

    pub(super) fn text(&self, value: i64) -> String {
        match self.unit {
            DateUnit::Hour => format!("{:02}", (value + 11) % 12 + 1),
            DateUnit::Minute | DateUnit::Second => format!("{value:02}"),
            _ => if value == 0 { "AM" } else { "PM" }.to_owned(),
        }
    }

    /// The value after `value`, or before it. A column of numbers goes round.
    pub(super) fn next(&self, value: i64, down: bool) -> i64 {
        let (first, last) = (self.values[0], self.values[self.values.len() - 1]);
        let next = if down {
            self.values.iter().find(|other| **other > value)
        } else {
            self.values.iter().rev().find(|other| **other < value)
        };
        match next {
            Some(next) => *next,
            None if self.unit == DateUnit::Half => value,
            None if down => first,
            None => last,
        }
    }

    fn goes_round(&self) -> bool {
        self.values.len() as i64 > SHOWN
    }

    /// The rows the column shows, by their place in `values`: from the one
    /// that is chosen on.
    pub(super) fn shown(&self, chosen: i64) -> Vec<usize> {
        let count = self.values.len() as i64;
        if !self.goes_round() {
            return (0..count as usize).collect();
        }
        let start = self
            .values
            .iter()
            .position(|value| *value >= chosen)
            .unwrap_or(0) as i64;
        (0..SHOWN)
            .map(|row| (start + self.turned + row).rem_euclid(count) as usize)
            .collect()
    }
}
