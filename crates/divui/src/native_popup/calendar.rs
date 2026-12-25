//! The picker of a date, month, week, time or `datetime-local` input.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use div_engine::{day_date, day_number, week_of_year, NodeHandle};

use super::time_columns::{Column, Time};
use super::{After, Anchor, Closing, Content, Popup, PopupKey};
use crate::document::Document;
use crate::pointer::PointerInputKind;
use crate::{Element, Error};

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
const DAY: f64 = 86400.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Date,
    Month,
    Week,
    Time,
    DateTime,
}

/// What of the picker has the keyboard, in the order of the Tab key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Region {
    Grid,
    Clear,
    Today,
    Column(usize),
}

struct DatePicker {
    kind: Kind,
    /// The field's value when the picker opened, for Escape and `change`.
    original: String,
    /// The month the grid shows, counted from January 1970; for a month field
    /// the first month of the year it shows.
    month: Cell<i64>,
    /// The highlighted day, month or week, counted from 1970.
    at: Cell<i64>,
    time: Cell<Time>,
    columns: RefCell<Vec<Column>>,
    region: Cell<Region>,
    now: f64,
}

/// The month of a day, counted from January 1970.
fn month_of(day: i64) -> i64 {
    let (year, month, _) = day_date(day);
    (year - 1970) * 12 + month - 1
}

fn month_start(month: i64) -> i64 {
    day_number(1970 + month.div_euclid(12), month.rem_euclid(12) + 1, 1)
}

/// `day` moved by `count` months, on the last day where the month is shorter.
fn by_months(day: i64, count: i64) -> i64 {
    let (_, _, of_month) = day_date(day);
    let month = month_of(day) + count;
    (month_start(month) + of_month - 1).min(month_start(month + 1) - 1)
}

/// The Thursday of a week, which decides its month and year.
fn thursday(week: i64) -> i64 {
    // 1970-01-01 is a Thursday.
    week * 7
}

fn week_of(day: i64) -> i64 {
    (day + 3).div_euclid(7)
}

impl DatePicker {
    fn has_grid(&self) -> bool {
        self.kind != Kind::Time
    }

    fn has_time(&self) -> bool {
        matches!(self.kind, Kind::Time | Kind::DateTime)
    }

    fn regions(&self) -> Vec<Region> {
        let mut regions = Vec::new();
        if self.has_grid() {
            regions.extend([Region::Grid, Region::Clear, Region::Today]);
        }
        regions.extend((0..self.columns.borrow().len()).map(Region::Column));
        regions
    }

    /// The day, month or week that holds a day.
    fn unit_of(&self, day: i64) -> i64 {
        match self.kind {
            Kind::Month => month_of(day),
            Kind::Week => week_of(day),
            _ => day,
        }
    }

    /// The month to show for the highlighted unit.
    fn month_at(&self, at: i64) -> i64 {
        match self.kind {
            Kind::Month => at.div_euclid(12) * 12,
            Kind::Week => month_of(thursday(at)),
            _ => month_of(at),
        }
    }

    /// The nearest unit the field takes from `at` on, up or down.
    fn allowed(&self, popup: &Popup, at: i64, up: bool) -> Result<Option<i64>, Error> {
        let Some(owner) = popup.owner else {
            return Ok(None);
        };
        popup
            .page
            .with_engine(|engine| {
                if self.kind == Kind::DateTime {
                    let (least, most) = engine.field_limits(owner)?;
                    let day = |limit: Option<f64>| limit.map(|limit| (limit / DAY).floor() as i64);
                    let inside = day(least).is_none_or(|least| at >= least)
                        && day(most).is_none_or(|most| at <= most);
                    return Ok(Some(at).filter(|_| inside));
                }
                let value = engine.allowed_number(owner, at as f64, up)?;
                Ok::<_, div_engine::EngineError>(value.map(|value| value as i64))
            })?
            .map_err(Into::into)
    }

    fn text(&self) -> Option<String> {
        let seconds = self
            .columns
            .borrow()
            .iter()
            .any(|column| column.unit == div_dom::DateUnit::Second);
        let time = || self.time.get().text(seconds);
        let at = self.at.get();
        let date = |day: i64| {
            let (year, month, day) = day_date(day);
            (1..=275_760)
                .contains(&year)
                .then(|| format!("{year:04}-{month:02}-{day:02}"))
        };
        match self.kind {
            Kind::Date => date(at),
            Kind::DateTime => date(at).map(|date| format!("{date}T{}", time())),
            Kind::Time => Some(time()),
            Kind::Month => {
                let year = 1970 + at.div_euclid(12);
                (year >= 1).then(|| format!("{year:04}-{:02}", at.rem_euclid(12) + 1))
            }
            Kind::Week => {
                let (year, _, _) = day_date(thursday(at));
                (year >= 1).then(|| format!("{year:04}-W{:02}", week_of_year(at)))
            }
        }
    }

    fn value(&self, popup: &Popup) -> Result<String, Error> {
        let Some(owner) = popup.owner else {
            return Ok(String::new());
        };
        let value = popup
            .page
            .with_engine(|engine| engine.control_value(owner))??;
        Ok(value.unwrap_or_default())
    }

    /// Give the field `text` as its value, with `input` when it is another.
    fn apply(&self, popup: &Popup, text: &str) -> Result<(), Error> {
        let Some(owner) = popup.owner else {
            return Ok(());
        };
        if self.value(popup)? == text {
            return Ok(());
        }
        popup
            .page
            .with_engine_mut(|engine| engine.set_control_value(owner, text))?;
        popup.tell_owner(&["input"])
    }

    fn apply_choice(&self, popup: &Popup) -> Result<(), Error> {
        match self.text() {
            Some(text) => self.apply(popup, &text),
            None => Ok(()),
        }
    }

    /// Highlight another unit and make it the field's value.
    fn go(&self, popup: &Popup, to: Option<i64>) -> Result<After, Error> {
        if let Some(to) = to.filter(|to| *to != self.at.get()) {
            self.at.set(to);
            self.month.set(self.month_at(to));
            self.apply_choice(popup)?;
        }
        self.draw(popup)?;
        Ok(After::Stay)
    }

    fn grid_key(&self, popup: &Popup, key: &PopupKey<'_>) -> Result<Option<After>, Error> {
        let at = self.at.get();
        let across = match self.kind {
            Kind::Month => 4,
            Kind::Week => 1,
            _ => 7,
        };
        let by_page = |count: i64| match self.kind {
            Kind::Month => at + 12 * count,
            Kind::Week => week_of(by_months(thursday(at), count)),
            _ => by_months(at, count),
        };
        let (to, up) = if key.is(37, "ArrowLeft") {
            (at - 1, false)
        } else if key.is(39, "ArrowRight") {
            (at + 1, true)
        } else if key.is(38, "ArrowUp") {
            (at - across, false)
        } else if key.is(40, "ArrowDown") {
            (at + across, true)
        } else if key.is(33, "PageUp") {
            (by_page(-1), false)
        } else if key.is(34, "PageDown") {
            (by_page(1), true)
        } else if key.is(36, "Home") || key.is(35, "End") {
            let end = key.is(35, "End");
            let to = match (self.kind, end) {
                (Kind::Week, _) => return Ok(None),
                (Kind::Month, false) => at.div_euclid(12) * 12,
                (Kind::Month, true) => at.div_euclid(12) * 12 + 11,
                (_, false) => month_start(month_of(at)),
                (_, true) => month_start(month_of(at) + 1) - 1,
            };
            (to, !end)
        } else {
            return Ok(None);
        };
        let to = self.allowed(popup, to, up)?;
        self.go(popup, to).map(Some)
    }

    fn column_key(
        &self,
        popup: &Popup,
        index: usize,
        key: &PopupKey<'_>,
    ) -> Result<Option<After>, Error> {
        let (count, column) = {
            let columns = self.columns.borrow();
            (columns.len(), columns[index].clone())
        };
        let mut time = self.time.get();
        let value = column.value_in(&time);
        let to = if key.is(37, "ArrowLeft") || key.is(39, "ArrowRight") {
            let next = if key.is(37, "ArrowLeft") {
                index.saturating_sub(1)
            } else {
                (index + 1).min(count - 1)
            };
            self.region.set(Region::Column(next));
            self.draw(popup)?;
            return Ok(Some(After::Stay));
        } else if key.is(38, "ArrowUp") {
            column.next(value, false)
        } else if key.is(40, "ArrowDown") {
            column.next(value, true)
        } else if key.is(36, "Home") {
            column.values[0]
        } else if key.is(35, "End") {
            column.values[column.values.len() - 1]
        } else {
            return Ok(None);
        };
        column.put(to, &mut time);
        self.set_time(popup, index, time)?;
        Ok(Some(After::Stay))
    }

    fn set_time(&self, popup: &Popup, column: usize, time: Time) -> Result<(), Error> {
        self.columns.borrow_mut()[column].turned = 0;
        self.time.set(time);
        self.apply_choice(popup)?;
        self.draw(popup)
    }

    fn clear(&self, popup: &Popup) -> Result<After, Error> {
        self.apply(popup, "")?;
        Ok(After::Close(Closing::Chosen))
    }

    fn choose_today(&self, popup: &Popup) -> Result<After, Error> {
        let today = self.unit_of((self.now / DAY).floor() as i64);
        if self.allowed(popup, today, true)? != Some(today) {
            return Ok(After::Stay);
        }
        self.go(popup, Some(today))?;
        self.apply_choice(popup)?;
        Ok(self.after_choice())
    }

    /// A chosen date is all a date field needs; another part of a
    /// `datetime-local` field may follow.
    fn after_choice(&self) -> After {
        if self.has_time() {
            After::Stay
        } else {
            After::Close(Closing::Chosen)
        }
    }

    fn draw(&self, popup: &Popup) -> Result<(), Error> {
        let sides = popup.element("sides", "")?;
        if self.has_grid() {
            sides.append_child(&self.draw_grid(popup)?)?;
        }
        if self.has_time() {
            let columns = popup.element("columns", "")?;
            for (index, column) in self.columns.borrow().iter().enumerate() {
                let chosen = column.value_in(&self.time.get());
                let element = popup.part("column", "", &format!("c{index}"))?;
                for row in column.shown(chosen) {
                    let value = column.values[row];
                    let on = value == chosen;
                    let focused = on && self.region.get() == Region::Column(index);
                    let class = match (on, focused) {
                        (true, true) => "item on",
                        (true, false) => "item focus",
                        _ => "item",
                    };
                    let part = format!("c{index}:{row}");
                    element.append_child(&popup.part(class, &column.text(value), &part)?)?;
                }
                columns.append_child(&element)?;
            }
            sides.append_child(&columns)?;
        }
        popup.show(&[sides])
    }

    fn draw_grid(&self, popup: &Popup) -> Result<Element, Error> {
        let month = self.month.get();
        let year = 1970 + month.div_euclid(12);
        let grid = popup.element("month", "")?;
        let head = popup.element("head", "")?;
        let title = match self.kind {
            Kind::Month => format!("{year}"),
            _ => format!("{} {year}", MONTHS[month.rem_euclid(12) as usize]),
        };
        head.append_child(&popup.element("title", &title)?)?;
        head.append_child(&popup.part("arrow", "\u{2039}", "previous")?)?;
        head.append_child(&popup.part("arrow", "\u{203a}", "next")?)?;
        grid.append_child(&head)?;
        let today = self.unit_of((self.now / DAY).floor() as i64);
        let focused = self.region.get() == Region::Grid;
        let cell = |class: &str, text: &str, unit: i64| -> Result<Element, Error> {
            let mut class = class.to_owned();
            if unit == today {
                class.push_str(" today");
            }
            if self.allowed(popup, unit, true)? != Some(unit) {
                class.push_str(" gone");
            } else if unit == self.at.get() {
                class.push_str(if focused { " on" } else { " focus" });
            }
            popup.part(&class, text, &format!("u{unit}"))
        };
        if self.kind == Kind::Month {
            for row in 0..3 {
                let line = popup.element("week", "")?;
                for column in 0..4 {
                    let index = row * 4 + column;
                    line.append_child(&cell(
                        "cell wide",
                        &MONTHS[index][..3],
                        month + index as i64,
                    )?)?;
                }
                grid.append_child(&line)?;
            }
        } else {
            let weeks = self.kind == Kind::Week;
            let names = popup.element("week", "")?;
            let days: &[&str] = if weeks {
                &["Week", "Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
            } else {
                &["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"]
            };
            for day in days {
                names.append_child(&popup.element("cell name", day)?)?;
            }
            grid.append_child(&names)?;
            let first = month_start(month);
            // Day 0 is a Thursday; weeks start on Sunday, or on Monday where
            // they are numbered.
            let start = if weeks {
                first - (first + 3).rem_euclid(7)
            } else {
                first - (first + 4).rem_euclid(7)
            };
            for row in 0..6 {
                let monday = start + row * 7;
                let line = popup.element("week", "")?;
                if weeks {
                    let week = week_of(monday);
                    let number = format!("{}", week_of_year(week));
                    line.append_child(&popup.part("cell number", &number, &format!("u{week}"))?)?;
                }
                for day in monday..monday + 7 {
                    let class = if month_of(day) == month {
                        "cell"
                    } else {
                        "cell other"
                    };
                    let unit = if weeks { week_of(day) } else { day };
                    line.append_child(&cell(class, &day_date(day).2.to_string(), unit)?)?;
                }
                grid.append_child(&line)?;
            }
        }
        let foot = popup.element("foot", "")?;
        let command = |text: &str, part: &str, region: Region, gone: bool| {
            let mut class = "command".to_owned();
            if gone {
                class.push_str(" gone");
            } else if self.region.get() == region {
                class.push_str(" focus");
            }
            popup.part(&class, text, part)
        };
        foot.append_child(&command("Clear", "clear", Region::Clear, false)?)?;
        let name = match self.kind {
            Kind::Month => "This month",
            Kind::Week => "This week",
            _ => "Today",
        };
        let gone = self.allowed(popup, today, true)? != Some(today);
        foot.append_child(&command(name, "today", Region::Today, gone)?)?;
        grid.append_child(&foot)?;
        Ok(grid)
    }
}

impl Content for DatePicker {
    fn key(&self, popup: &Popup, key: &PopupKey<'_>) -> Result<After, Error> {
        if key.is(27, "Escape") {
            // Escape first takes back what the picker changed.
            if self.value(popup)? == self.original {
                return Ok(After::Close(Closing::Key));
            }
            self.apply(popup, &self.original)?;
            self.read(popup)?;
            self.draw(popup)?;
            return Ok(After::Stay);
        }
        if key.is(115, "F4") || key.alt() && (key.is(38, "ArrowUp") || key.is(40, "ArrowDown")) {
            return Ok(After::Close(Closing::Key));
        }
        if key.is(9, "Tab") {
            let regions = self.regions();
            let at = regions
                .iter()
                .position(|region| *region == self.region.get())
                .unwrap_or(0);
            let back = key.modifiers.contains(crate::Modifiers::SHIFT);
            let step = if back { regions.len() - 1 } else { 1 };
            self.region.set(regions[(at + step) % regions.len()]);
            self.draw(popup)?;
            return Ok(After::Stay);
        }
        if key.is(13, "Enter") {
            return match self.region.get() {
                Region::Clear => self.clear(popup),
                Region::Today => self.choose_today(popup),
                _ => {
                    self.apply_choice(popup)?;
                    Ok(After::Close(Closing::Chosen))
                }
            };
        }
        let used = match self.region.get() {
            Region::Grid => self.grid_key(popup, key)?,
            Region::Column(index) => self.column_key(popup, index, key)?,
            _ => None,
        };
        Ok(used.unwrap_or(After::Stay))
    }

    fn pointer(
        &self,
        popup: &Popup,
        kind: PointerInputKind,
        part: Option<&str>,
        _at: (f32, f32),
    ) -> Result<After, Error> {
        let Some(part) = part.filter(|_| kind == PointerInputKind::Up) else {
            return Ok(After::Stay);
        };
        match part {
            "previous" | "next" => {
                let page = if self.kind == Kind::Month { 12 } else { 1 };
                let step = if part == "next" { page } else { -page };
                self.month.set(self.month.get() + step);
                self.draw(popup)?;
                return Ok(After::Stay);
            }
            "clear" => return self.clear(popup),
            "today" => return self.choose_today(popup),
            _ => {}
        }
        if let Some(unit) = part.strip_prefix('u').and_then(|unit| unit.parse().ok()) {
            if self.allowed(popup, unit, true)? != Some(unit) {
                return Ok(After::Stay);
            }
            self.region.set(Region::Grid);
            self.go(popup, Some(unit))?;
            self.apply_choice(popup)?;
            return Ok(self.after_choice());
        }
        let row = part.strip_prefix('c').and_then(|part| part.split_once(':'));
        if let Some((column, row)) = row {
            if let (Ok(index), Ok(row)) = (column.parse::<usize>(), row.parse::<usize>()) {
                let column = self.columns.borrow()[index].clone();
                let mut time = self.time.get();
                column.put(column.values[row], &mut time);
                self.region.set(Region::Column(index));
                self.set_time(popup, index, time)?;
            }
        }
        Ok(After::Stay)
    }

    fn wheel(&self, popup: &Popup, part: Option<&str>, delta: f32) -> Result<bool, Error> {
        let index = part
            .and_then(|part| part.strip_prefix('c'))
            .and_then(|part| part.split(':').next())
            .and_then(|index| index.parse::<usize>().ok());
        if let Some(index) = index {
            if let Some(column) = self.columns.borrow_mut().get_mut(index) {
                column.turned += if delta > 0.0 { 1 } else { -1 };
            }
        } else if self.has_grid() {
            let page = if self.kind == Kind::Month { 12 } else { 1 };
            let step = if delta > 0.0 { page } else { -page };
            self.month.set(self.month.get() + step);
        }
        self.draw(popup)?;
        Ok(true)
    }

    fn closed(&self, popup: &Popup, why: Closing) -> Result<(), Error> {
        if why != Closing::Forgotten && self.value(popup)? != self.original {
            popup.tell_owner(&["change"])?;
        }
        Ok(())
    }
}

impl DatePicker {
    /// Take the field's value, or now where it is empty.
    fn read(&self, popup: &Popup) -> Result<(), Error> {
        let Some(owner) = popup.owner else {
            return Ok(());
        };
        let number = popup
            .page
            .with_engine(|engine| engine.field_number(owner))??;
        let day = match (self.kind, number) {
            (Kind::Time, Some(number)) => {
                self.time.set(Time::of_seconds(number));
                0
            }
            (Kind::DateTime, Some(number)) => {
                let day = (number / DAY).floor();
                self.time.set(Time::of_seconds(number - day * DAY));
                day as i64
            }
            (_, Some(number)) => number as i64,
            (_, None) => self.unit_of((self.now / DAY).floor() as i64),
        };
        if self.has_grid() {
            let limits = popup
                .page
                .with_engine(|engine| engine.field_limits(owner))??;
            let edge = |up: bool| {
                let limit = if up { limits.0 } else { limits.1 };
                let day = if self.kind == Kind::DateTime {
                    DAY
                } else {
                    1.0
                };
                limit.map(|limit| (limit / day).floor() as i64)
            };
            let at = match self.allowed(popup, day, true)? {
                Some(at) => at,
                None if edge(false).is_some_and(|most| day > most) => edge(false).unwrap_or(day),
                None => match self.allowed(popup, day, false)? {
                    Some(at) => at,
                    None => edge(true).unwrap_or(day),
                },
            };
            self.at.set(at);
            self.month.set(self.month_at(at));
        }
        Ok(())
    }
}

/// Now, in seconds since 1970 on the clock of this computer's time zone.
fn local_now() -> f64 {
    let utc = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |time| time.as_secs_f64());
    utc + f64::from(crate::shell::utc_offset_seconds())
}

impl Document {
    /// Open the picker of a date or time field.
    pub(super) fn open_date_picker(&self, field: NodeHandle) -> Result<(), Error> {
        self.update_all()?;
        let kind = match self.with_engine(|engine| engine.input_kind(field))?? {
            Some("date") => Kind::Date,
            Some("month") => Kind::Month,
            Some("week") => Kind::Week,
            Some("time") => Kind::Time,
            Some("datetime-local") => Kind::DateTime,
            _ => return Ok(()),
        };
        let Some(anchor) = self
            .with_engine_mut(|engine| engine.client_rects(field))?
            .first()
            .copied()
        else {
            return Ok(());
        };
        let (original, dark, (base, step), (least, _)) = self.with_engine(|engine| {
            Ok::<_, div_engine::EngineError>((
                engine.control_value(field)?.unwrap_or_default(),
                engine.is_dark(field)?,
                engine.field_steps(field)?,
                engine.field_limits(field)?,
            ))
        })??;
        let now = local_now();
        let time = Time {
            second: 0,
            milli: 0,
            ..Time::of_seconds(now.rem_euclid(DAY))
        };
        let seconds = original.matches(':').count() > 1;
        let has_time = matches!(kind, Kind::Time | Kind::DateTime);
        let columns = if has_time {
            // The value isn't where the columns start, only `min` is.
            Column::all(step, least.unwrap_or(0.0), seconds)
        } else {
            Vec::new()
        };
        let picker = Rc::new(DatePicker {
            kind,
            original,
            month: Cell::new(0),
            at: Cell::new(0),
            time: Cell::new(time),
            columns: RefCell::new(columns),
            region: Cell::new(if kind == Kind::Time {
                Region::Column(0)
            } else {
                Region::Grid
            }),
            now,
        });
        let content: Rc<dyn Content> = picker.clone();
        let anchor = Anchor::Below(crate::Rect {
            width: 0.0,
            ..anchor
        });
        self.open_popup(Some(field), anchor, dark, content, |popup| {
            picker.read(popup)?;
            picker.draw(popup)
        })?;
        Ok(())
    }
}
