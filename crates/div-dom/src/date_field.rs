//! The parts of a date or time field and how the keyboard edits them.
//!
//! HTML section 4.10.5.1.7 to 4.10.5.1.11 leaves both to the browser. Every
//! rule here is recorded from pinned Chromium 147 in English (United States):
//! `tests/fidelity/fixtures/date-fields-v1`.

use std::time::{Duration, Instant};

/// The input types that show a date or a time in parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DateKind {
    Date,
    DateTime,
    Month,
    Week,
    Time,
}

impl DateKind {
    pub fn from_type(kind: &str) -> Option<Self> {
        [
            ("date", Self::Date),
            ("datetime-local", Self::DateTime),
            ("month", Self::Month),
            ("week", Self::Week),
            ("time", Self::Time),
        ]
        .into_iter()
        .find_map(|(name, found)| kind.eq_ignore_ascii_case(name).then_some(found))
    }
}

/// What a part of a field counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DateUnit {
    Year,
    /// A month of a date, in digits.
    Month,
    /// A month of its own, by name.
    MonthName,
    Week,
    Day,
    /// The hour from 1 to 12.
    Hour,
    Minute,
    Second,
    Millisecond,
    /// AM, 0, or PM, 1.
    Half,
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const HALVES: [&str; 2] = ["AM", "PM"];
/// The text between a date and a time, and the one before AM or PM. On Linux
/// that is a narrow no-break space (date-fields-v1, one record per platform).
const DATE_TO_TIME: &str = if cfg!(windows) { " " } else { ", " };
const TIME_TO_HALF: &str = if cfg!(windows) { " " } else { "\u{202f}" };

/// The last year a date can be in (HTML section 2.3.5 with ECMAScript's
/// time range).
const LAST_YEAR: u32 = 275_760;

impl DateUnit {
    fn range(self) -> (u32, u32) {
        match self {
            Self::Year => (1, LAST_YEAR),
            Self::Month | Self::MonthName | Self::Hour => (1, 12),
            Self::Week => (1, 53),
            Self::Day => (1, 31),
            Self::Minute | Self::Second => (0, 59),
            Self::Millisecond => (0, 999),
            Self::Half => (0, 1),
        }
    }

    /// The most digits that can be typed.
    fn digits(self) -> usize {
        match self {
            Self::Year => 6,
            Self::Millisecond => 3,
            _ => 2,
        }
    }

    fn shown(self, value: u32) -> String {
        match self {
            Self::Year => format!("{value:04}"),
            Self::Millisecond => format!("{value:03}"),
            Self::MonthName => MONTHS[value.clamp(1, 12) as usize - 1].to_owned(),
            Self::Half => HALVES[value.min(1) as usize].to_owned(),
            _ => format!("{value:02}"),
        }
    }

    fn names(self) -> &'static [&'static str] {
        match self {
            Self::MonthName => &MONTHS,
            Self::Half => &HALVES,
            _ => &[],
        }
    }
}

/// A part of a field: a unit, or fixed text between two.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatePart {
    pub unit: Option<DateUnit>,
    /// The fixed text, or what stands where there is no value yet.
    empty: &'static str,
    pub value: Option<u32>,
}

impl DatePart {
    fn text(text: &'static str) -> Self {
        Self {
            unit: None,
            empty: text,
            value: None,
        }
    }

    fn of(unit: DateUnit, empty: &'static str) -> Self {
        Self {
            unit: Some(unit),
            empty,
            value: None,
        }
    }

    /// Whether the part has a value. A typed zero isn't one yet where zero
    /// counts nothing, as in a month.
    pub fn is_filled(&self) -> bool {
        self.value.is_some_and(|value| {
            value > 0
                || matches!(
                    self.unit,
                    Some(
                        DateUnit::Minute
                            | DateUnit::Second
                            | DateUnit::Millisecond
                            | DateUnit::Half
                    )
                )
        })
    }

    /// The text the part shows.
    pub fn shown(&self) -> String {
        match (self.unit, self.value) {
            (Some(unit), Some(value)) => unit.shown(value),
            _ => self.empty.to_owned(),
        }
    }

    /// The texts that a field keeps room for in this part. A digit stands for
    /// every digit.
    pub fn candidates(&self) -> Vec<String> {
        let mut texts = vec![self.empty.to_owned()];
        if let Some(unit) = self.unit {
            texts.extend(unit.names().iter().map(|&name| name.to_owned()));
            if unit.names().is_empty() {
                texts.extend((0..10).map(|digit| digit.to_string().repeat(unit.digits())));
            }
        }
        texts
    }
}

/// A key that edits a part, or moves between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateKey {
    Previous,
    Next,
    Up,
    Down,
    Clear,
    Character(char),
}

/// What a key needs to know beside the parts: the field's `step`, where its
/// steps start, the years that `min` and `max` leave, and the time it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateSteps {
    /// `step` in milliseconds, for a field with a time.
    pub step: u64,
    /// The time of day, in milliseconds, of HTML's step base.
    pub base: u64,
    pub first_year: Option<u32>,
    pub last_year: Option<u32>,
    pub this_year: u32,
    pub now: Instant,
}

/// A field's parts as they are shown, which need not make up a value yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateField {
    kind: DateKind,
    pub parts: Vec<DatePart>,
    /// The part the keyboard edits, counted without the fixed texts.
    current: usize,
    /// What has been typed into the current part since it became that.
    typed: String,
    typed_at: Option<Instant>,
}

impl DateField {
    /// The parts for `value`, a valid value of its type or an empty string.
    /// `step` and `base`, as in [`DateSteps`], decide with it whether seconds
    /// are shown.
    pub fn new(kind: DateKind, value: &str, step: u64, base: u64) -> Self {
        use DateUnit::*;
        let numbers: Vec<u32> = value
            .split(|character: char| !character.is_ascii_digit())
            .filter(|digits| !digits.is_empty())
            .map(|digits| digits.parse().unwrap_or(0))
            .collect();
        let dated = matches!(kind, DateKind::Date | DateKind::DateTime);
        let timed = matches!(kind, DateKind::Time | DateKind::DateTime);
        let time = if dated { 3 } else { 0 };
        let second = numbers.get(time + 2).copied().unwrap_or(0);
        // A fraction of a second has one to three digits.
        let fraction = value.split_once('.').map_or("", |(_, digits)| digits);
        let millisecond = format!("{fraction:0<3}")[..3].parse().unwrap_or(0);

        let mut parts = Vec::new();
        if dated {
            parts.extend([
                DatePart::of(Month, "mm"),
                DatePart::text("/"),
                DatePart::of(Day, "dd"),
                DatePart::text("/"),
                DatePart::of(Year, "yyyy"),
            ]);
        }
        if dated && timed {
            parts.push(DatePart::text(DATE_TO_TIME));
        }
        if timed {
            parts.extend([
                DatePart::of(Hour, "--"),
                DatePart::text(":"),
                DatePart::of(Minute, "--"),
            ]);
            let fine = |unit| !step.is_multiple_of(unit) || !base.is_multiple_of(unit);
            let milliseconds = millisecond != 0 || fine(1000);
            if milliseconds || second != 0 || fine(60_000) {
                parts.extend([DatePart::text(":"), DatePart::of(Second, "--")]);
            }
            if milliseconds {
                parts.extend([DatePart::text("."), DatePart::of(Millisecond, "---")]);
            }
            parts.extend([DatePart::text(TIME_TO_HALF), DatePart::of(Half, "--")]);
        }
        match kind {
            DateKind::Month => parts.extend([
                DatePart::of(MonthName, "---------"),
                DatePart::text(" "),
                DatePart::of(Year, "----"),
            ]),
            DateKind::Week => parts.extend([
                DatePart::text("Week "),
                DatePart::of(Week, "--"),
                DatePart::text(", "),
                DatePart::of(Year, "----"),
            ]),
            _ => {}
        }
        if !numbers.is_empty() {
            for part in &mut parts {
                part.value = part.unit.and_then(|unit| match unit {
                    Year => numbers.first().copied(),
                    Month | MonthName | Week => numbers.get(1).copied(),
                    Day => numbers.get(2).copied(),
                    Hour => numbers.get(time).map(|hour| (hour + 11) % 12 + 1),
                    Minute => numbers.get(time + 1).copied(),
                    Second => Some(second),
                    Millisecond => Some(millisecond),
                    Half => numbers.get(time).map(|hour| u32::from(*hour >= 12)),
                });
            }
        }
        Self {
            kind,
            parts,
            current: 0,
            typed: String::new(),
            typed_at: None,
        }
    }

    /// The indexes of the parts the keyboard can edit.
    fn units(&self) -> Vec<usize> {
        (0..self.parts.len())
            .filter(|&index| self.parts[index].unit.is_some())
            .collect()
    }

    /// The index in `parts` of the part the keyboard edits.
    pub fn current_part(&self) -> usize {
        let units = self.units();
        units[self.current.min(units.len() - 1)]
    }

    /// Take over the place of the keyboard from a field shown before.
    pub fn keep_place(&mut self, before: &Self) {
        self.current = before.current.min(self.units().len() - 1);
    }

    /// Edit the part at `index` in `parts` from now on, or the first one.
    pub fn go_to(&mut self, index: Option<usize>) {
        self.typed.clear();
        self.current = self
            .units()
            .iter()
            .position(|&unit| Some(unit) == index)
            .unwrap_or(0);
    }

    pub fn go_to_last(&mut self) {
        self.typed.clear();
        self.current = self.units().len() - 1;
    }

    /// Move to the part before or after this one. `false` at the end.
    pub fn go(&mut self, forward: bool) -> bool {
        let next = if forward {
            Some(self.current + 1).filter(|&next| next < self.units().len())
        } else {
            self.current.checked_sub(1)
        };
        let Some(next) = next else {
            return false;
        };
        self.typed.clear();
        self.current = next;
        true
    }

    fn get(&self, unit: DateUnit) -> Option<u32> {
        self.parts
            .iter()
            .find(|part| part.unit == Some(unit))?
            .value
    }

    fn set(&mut self, unit: DateUnit, value: u32) {
        for part in &mut self.parts {
            if part.unit == Some(unit) {
                part.value = Some(value);
            }
        }
    }

    /// Whether both show the same.
    pub fn shows_the_same(&self, other: &Self) -> bool {
        self.parts
            .iter()
            .map(|part| part.value)
            .eq(other.parts.iter().map(|part| part.value))
    }

    /// The value the parts make up, in the type's own format. Empty while a
    /// part is missing. It need not be valid: there is no 31 February.
    pub fn value(&self) -> String {
        self.composed().unwrap_or_default()
    }

    fn composed(&self) -> Option<String> {
        use DateUnit::*;
        // There is no year zero.
        let year = || {
            let year = self.get(Year).filter(|&year| year > 0)?;
            Some(year.min(LAST_YEAR))
        };
        let date = || {
            let date = (year()?, self.get(Month)?, self.get(Day)?);
            // Chromium has no later day.
            (date <= (LAST_YEAR, 9, 13))
                .then(|| format!("{:04}-{:02}-{:02}", date.0, date.1, date.2))
        };
        let time = || {
            let hour = self.get(Hour).filter(|&hour| hour > 0)? % 12 + 12 * self.get(Half)?;
            let mut text = format!("{hour:02}:{:02}", self.get(Minute)?);
            // Seconds that are shown are part of the value, zero or not.
            let has = |unit| self.parts.iter().any(|part| part.unit == Some(unit));
            if has(Second) {
                text += &format!(":{:02}", self.get(Second)?);
            }
            if has(Millisecond) {
                text += &format!(".{:03}", self.get(Millisecond)?);
            }
            Some(text)
        };
        match self.kind {
            DateKind::Date => date(),
            DateKind::DateTime => Some(format!("{}T{}", date()?, time()?)),
            DateKind::Time => time(),
            DateKind::Month => Some(format!("{:04}-{:02}", year()?, self.get(MonthName)?)),
            DateKind::Week => Some(format!("{:04}-W{:02}", year()?, self.get(Week)?)),
        }
    }

    /// What a key does to the parts.
    pub fn press(&mut self, key: DateKey, steps: &DateSteps) {
        let index = self.current_part();
        let Some(unit) = self.parts[index].unit else {
            return;
        };
        match key {
            DateKey::Previous => {
                self.go(false);
            }
            DateKey::Next => {
                self.go(true);
            }
            DateKey::Up => self.step(index, unit, true, steps),
            DateKey::Down => self.step(index, unit, false, steps),
            DateKey::Clear => {
                self.typed.clear();
                self.parts[index].value = None;
            }
            DateKey::Character(character) => match character.to_digit(10) {
                Some(digit) => self.digit(index, unit, digit, steps.now),
                None if character.is_alphabetic() => self.letter(index, unit, character, steps.now),
                None => {}
            },
        }
    }

    fn step(&mut self, index: usize, unit: DateUnit, up: bool, steps: &DateSteps) {
        self.typed.clear();
        let (mut first, mut last) = unit.range();
        if unit == DateUnit::Year {
            first = steps.first_year.unwrap_or(first);
            last = steps.last_year.unwrap_or(last).max(first);
        }
        let (size, count) = match unit {
            DateUnit::Hour => (3_600_000, 24),
            DateUnit::Minute => (60_000, 60),
            DateUnit::Second => (1000, 60),
            DateUnit::Millisecond => (1, 1000),
            _ => (0, 0),
        };
        let by = if size == 0 {
            Some(1)
        } else {
            part_step(steps.step, size, count)
        };
        // `step` leaves this unit no other value.
        let Some(by) = by else {
            return;
        };
        let before = self.parts[index].value;
        if let (DateUnit::Hour, Some(hour), Some(half)) = (unit, before, self.get(DateUnit::Half)) {
            // Noon and midnight lie between eleven and twelve.
            let hour = hour % 12 + 12 * half;
            let hour = (hour + if up { by } else { 24 - by }) % 24;
            self.parts[index].value = Some((hour + 11) % 12 + 1);
            self.set(DateUnit::Half, hour / 12);
            return;
        }
        let limits = (steps.first_year, steps.last_year);
        let (from, to, by) = (i64::from(first), i64::from(last), i64::from(by));
        // The steps are counted from where the field's own start.
        let base = if size == 0 {
            from
        } else {
            (steps.base / size % count) as i64
        };
        let start = from + (base - from).rem_euclid(by);
        let end = to - (to - base).rem_euclid(by);
        let value = match before.map(i64::from) {
            // The year starts from the limit on that side, or from today.
            None if unit == DateUnit::Year && !up && limits.1.is_none() => {
                i64::from(steps.this_year).max(from)
            }
            None if unit == DateUnit::Year && limits == (None, None) => i64::from(steps.this_year),
            None => {
                if up {
                    start
                } else {
                    end
                }
            }
            Some(value) => {
                let next = if up {
                    base + ((value - base).div_euclid(by) + 1) * by
                } else {
                    base + (value - base - 1).div_euclid(by) * by
                };
                if next > to {
                    start
                } else if next < from {
                    end
                } else {
                    next
                }
            }
        };
        self.parts[index].value = Some(value as u32);
    }

    /// Whether a letter or a digit typed now goes with those before it to
    /// choose a name.
    fn join_typed(&mut self, unit: DateUnit, now: Instant) {
        const JOINED: Duration = Duration::from_secs(1);
        // One key chooses between AM and PM.
        if unit == DateUnit::Half
            || self
                .typed_at
                .is_none_or(|before| now.saturating_duration_since(before) > JOINED)
        {
            self.typed.clear();
        }
        self.typed_at = Some(now);
    }

    fn digit(&mut self, index: usize, unit: DateUnit, digit: u32, now: Instant) {
        if !unit.names().is_empty() {
            // A name goes by its number too.
            self.join_typed(unit, now);
            self.typed.push(char::from_digit(digit, 10).unwrap_or('0'));
            let number = self.typed.parse::<usize>().unwrap_or(0);
            if (1..=unit.names().len()).contains(&number) {
                self.parts[index].value = Some(number as u32 - 1 + unit.range().0);
            }
            return;
        }
        if self.typed.len() >= unit.digits() {
            if unit != DateUnit::Year {
                return;
            }
            // A year keeps the digits typed last.
            self.typed.remove(0);
        }
        self.typed.push(char::from_digit(digit, 10).unwrap_or('0'));
        let mut value = self.typed.parse::<u32>().unwrap_or(0);
        let (first, last) = unit.range();
        if unit == DateUnit::Year {
            self.parts[index].value = Some(value);
            return;
        }
        let full = self.typed.len() == unit.digits() || value * 10 > last;
        if !full {
            self.parts[index].value = Some(value);
            return;
        }
        if unit == DateUnit::Hour && self.typed.len() == 2 {
            // The hour can be typed as one of 24.
            if (13..24).contains(&value) {
                value -= 12;
                self.set(DateUnit::Half, 1);
            } else if value == 0 {
                value = 12;
            }
        }
        self.parts[index].value = Some(value.clamp(first, last));
        if !self.go(true) {
            self.typed.clear();
        }
    }

    /// Choose a name by its first letters. The same letter again goes on to
    /// the next name that starts with it.
    fn letter(&mut self, index: usize, unit: DateUnit, letter: char, now: Instant) {
        let names = unit.names();
        if names.is_empty() {
            return;
        }
        self.join_typed(unit, now);
        self.typed.extend(letter.to_lowercase());
        let first = self.typed.chars().next();
        let repeated = self.typed.chars().all(|typed| Some(typed) == first);
        let (prefix, skip) = if repeated {
            (first.map(String::from).unwrap_or_default(), 1)
        } else {
            (self.typed.clone(), 0)
        };
        let base = unit.range().0;
        let current = self.parts[index]
            .value
            .map_or(0, |value| (value - base) as usize);
        let found = (0..names.len())
            .map(|step| (current + skip + step) % names.len())
            .find(|&name| names[name].to_lowercase().starts_with(&prefix));
        if let Some(name) = found {
            self.parts[index].value = Some(name as u32 + base);
        }
    }
}

/// How far one step moves a unit of `size` milliseconds, of which `count`
/// make the next unit. `None` where `step` never changes the unit.
fn part_step(step: u64, size: u64, count: u64) -> Option<u32> {
    if step == 0 || !step.is_multiple_of(size) {
        return Some(1);
    }
    let units = step / size;
    if units.is_multiple_of(count) {
        None
    } else if count.is_multiple_of(units) {
        Some(units as u32)
    } else {
        Some(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_complete_field_has_a_value() {
        let steps = DateSteps {
            step: 60_000,
            base: 0,
            first_year: None,
            last_year: None,
            this_year: 2026,
            now: Instant::now(),
        };
        let mut field = DateField::new(DateKind::Date, "", 60_000, 0);
        for key in "12252026".chars() {
            field.press(DateKey::Character(key), &steps);
        }
        assert_eq!(field.value(), "2026-12-25");
        field.press(DateKey::Clear, &steps);
        assert_eq!(field.value(), "");
        for (kind, value) in [
            (DateKind::Time, "00:05"),
            (DateKind::Time, "12:05:07"),
            (DateKind::Time, "23:05:00.500"),
            (DateKind::Week, "2026-W53"),
            (DateKind::Month, "2026-05"),
            (DateKind::DateTime, "2026-12-25T13:45"),
        ] {
            assert_eq!(DateField::new(kind, value, 60_000, 0).value(), value);
        }
    }

    #[test]
    fn steps_leave_some_units_alone() {
        assert_eq!(part_step(60_000, 1000, 60), None);
        assert_eq!(part_step(900_000, 60_000, 60), Some(15));
        assert_eq!(part_step(3_600_000, 60_000, 60), None);
        assert_eq!(part_step(420_000, 60_000, 60), Some(1));
    }
}
