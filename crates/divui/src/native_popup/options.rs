//! The list a drop-down select opens, and typing to find an option.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use div_engine::{NodeHandle, SelectRow};

use super::{After, Anchor, Closing, Content, Popup, PopupKey};
use crate::document::Document;
use crate::pointer::PointerInputKind;
use crate::{Element, Error, Modifiers};

/// The most rows a list shows at once.
const ROWS: usize = 20;
/// How long after a key the next one still continues the same word.
const WORD_TIME: Duration = Duration::from_secs(1);

/// The letters typed to find an option.
#[derive(Default)]
pub(crate) struct Typeahead {
    text: String,
    last: Option<Instant>,
}

impl Typeahead {
    /// Whether a word is being typed, so that a space belongs to it.
    pub(super) fn is_typing(&self) -> bool {
        !self.text.is_empty() && self.last.is_some_and(|last| last.elapsed() < WORD_TIME)
    }

    /// Add `character` and find the option it leads to. The same letter again
    /// goes to the next option that starts with it.
    pub(super) fn find(
        &mut self,
        character: char,
        rows: &[SelectRow],
        current: Option<usize>,
    ) -> Option<usize> {
        if !self.is_typing() {
            self.text.clear();
        }
        self.last = Some(Instant::now());
        self.text.extend(character.to_lowercase());
        let first = self.text.chars().next()?;
        let repeated = self.text.chars().all(|other| other == first);
        let wanted = if repeated {
            first.to_string()
        } else {
            self.text.clone()
        };
        let at = rows
            .iter()
            .position(|row| row.index.is_some() && row.index == current);
        let options: Vec<_> = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.shown && !row.disabled)
            .collect();
        // The current option may be one that can't be chosen itself.
        let start = at
            .and_then(|at| {
                let first = at + usize::from(repeated);
                options.iter().position(|(place, _)| *place >= first)
            })
            .unwrap_or(0);
        (0..options.len())
            .map(|step| options[(start + step) % options.len()].1)
            .find(|row| row.label.to_lowercase().starts_with(&wanted))
            .and_then(|row| row.index)
    }
}

/// The option `count` places from `current`, over the ones that can't be
/// chosen. A longer jump that ends on one goes on, or else back.
pub(super) fn moved(rows: &[SelectRow], current: Option<usize>, count: isize) -> Option<usize> {
    let options: Vec<_> = rows.iter().filter(|row| row.index.is_some()).collect();
    let last = options.len().checked_sub(1)?;
    let at = options.iter().position(|row| row.index == current);
    let target = match at {
        Some(at) => (at as isize + count).clamp(0, last as isize) as usize,
        None if count > 0 => 0,
        None => last,
    };
    let enabled = |index: &usize| !options[*index].disabled;
    let found = if count > 0 {
        (target..=last)
            .find(enabled)
            .or_else(|| (0..target).rev().find(enabled))
    } else {
        (0..=target)
            .rev()
            .find(enabled)
            .or_else(|| (target..=last).find(enabled))
    }?;
    // A step never turns round.
    let turned = at.is_some_and(|at| if count > 0 { found < at } else { found > at });
    if turned {
        current
    } else {
        options[found].index
    }
}

/// The place `count` rows from the place `from` of an open list, over the
/// rows that can't be chosen. A longer jump that ends on one goes on, or else
/// back. `None` when nothing is that way.
fn stepped(rows: &[SelectRow], from: Option<usize>, count: isize) -> Option<usize> {
    let last = rows.len().checked_sub(1)?;
    // From nothing a step up goes to the last option, and everything else
    // counts from before the first.
    let start = match from {
        Some(from) => from as isize,
        None if count == -1 => last as isize + 1,
        None => -1,
    };
    let target = (start + count).clamp(0, last as isize) as usize;
    let found = if count > 0 {
        (target..=last)
            .find(|place| can_be_chosen(&rows[*place]))
            .or_else(|| (0..target).rev().find(|place| can_be_chosen(&rows[*place])))
    } else {
        (0..=target)
            .rev()
            .find(|place| can_be_chosen(&rows[*place]))
            .or_else(|| (target..=last).find(|place| can_be_chosen(&rows[*place])))
    }?;
    // A step never turns round.
    let onwards = match from {
        Some(from) if count > 0 => found > from,
        Some(from) => found < from,
        None => true,
    };
    onwards.then_some(found)
}

fn can_be_chosen(row: &SelectRow) -> bool {
    row.index.is_some() && row.shown && !row.disabled
}

/// How the text of a row looks.
#[derive(Debug, Clone, PartialEq)]
struct Look {
    family: div_style::FontFamilyList,
    size: f32,
    weight: div_style::FontWeight,
    style: div_style::FontStyleEnum,
    right_to_left: bool,
}

/// What a list shows of its select.
#[derive(Debug, Default, PartialEq)]
struct Shown {
    /// Every row, also the ones that aren't rendered. A place in the list is
    /// a place in this.
    rows: Vec<SelectRow>,
    looks: Vec<Look>,
}

impl Shown {
    fn of(page: &Document, select: NodeHandle) -> Result<Self, Error> {
        page.with_engine(|engine| {
            let rows = engine.select_items(select)?;
            let mut looks = Vec::with_capacity(rows.len());
            for row in &rows {
                let style = engine.computed_style(row.node)?;
                looks.push(Look {
                    family: style.font_family.clone(),
                    size: style.font_size,
                    weight: style.font_weight,
                    style: style.font_style,
                    right_to_left: style.direction == div_style::Direction::Rtl,
                });
            }
            Ok::<_, div_engine::EngineError>(Self { rows, looks })
        })?
        .map_err(Error::from)
    }
}

/// An open list of options. It follows its select: when the options change,
/// what is marked stays at its place in the list, whichever option that is
/// then (recorded in `native-popups-v1`, `lists-linux.json`).
struct OptionList {
    shown: RefCell<Shown>,
    /// The rendered rows, each with its place.
    elements: RefCell<Vec<(usize, Element)>>,
    /// The place the list opened at. Keys go on from there when the marked
    /// place is gone.
    opened: Option<usize>,
    /// The place that is marked.
    at: Cell<Option<usize>>,
    /// The place a key marked last. Closing the list chooses what is there.
    keyed: Cell<Option<usize>>,
    typeahead: RefCell<Typeahead>,
}

impl OptionList {
    fn show_highlight(&self, popup: &Popup, reveal: bool) -> Result<(), Error> {
        let at = self.at.get();
        for (place, element) in self.elements.borrow().iter() {
            let on = at == Some(*place);
            if on != element.get_attribute("data-on")?.is_some() {
                if on {
                    element.set_attribute("data-on", "")?;
                } else {
                    element.remove_attribute("data-on")?;
                }
            }
            if on && reveal {
                popup.reveal(element)?;
            }
        }
        Ok(())
    }

    fn key_move(&self, popup: &Popup, to: Option<usize>) -> Result<After, Error> {
        if to.is_some() && to != self.at.get() {
            self.keyed.set(to);
            self.at.set(to);
            self.show_highlight(popup, true)?;
        }
        Ok(After::Stay)
    }

    /// Whether there is an option at a place.
    fn has_option(&self, place: usize) -> bool {
        let shown = self.shown.borrow();
        shown.rows.get(place).is_some_and(|row| row.index.is_some())
    }

    /// Where keys go on from.
    fn from(&self) -> Option<usize> {
        self.at
            .get()
            .or(self.opened.filter(|place| self.has_option(*place)))
    }

    /// Make the rows.
    fn fill(&self, popup: &Popup) -> Result<(), Error> {
        let shown = self.shown.borrow();
        let mut elements = Vec::with_capacity(shown.rows.len());
        for (place, (row, look)) in shown.rows.iter().zip(&shown.looks).enumerate() {
            if !row.shown {
                continue;
            }
            let class = match row {
                SelectRow {
                    separator: true, ..
                } => "separator",
                SelectRow { index: None, .. } => "row group",
                SelectRow { disabled: true, .. } => "row off",
                _ => "row",
            };
            let indent = if row.grouped {
                "\u{a0}\u{a0}\u{a0}\u{a0}"
            } else {
                ""
            };
            let text = if row.separator {
                String::new()
            } else {
                // An empty label still has a line.
                format!("{indent}{}\u{200b}", row.label)
            };
            let element = popup.part(class, &text, &place.to_string())?;
            if !row.separator {
                element.set_font_family(look.family.clone())?;
                element.set_font_size(div_style::LengthValue::px(look.size))?;
                element.set_font_weight(look.weight)?;
                element.set_font_style(look.style)?;
                if look.right_to_left {
                    element.set_attribute("dir", "rtl")?;
                }
            }
            elements.push((place, element));
        }
        let rows: Vec<_> = elements
            .iter()
            .map(|(_, element)| element.clone())
            .collect();
        popup.show(&rows)?;
        if rows.len() > ROWS {
            popup.document.update_all()?;
            if let [Some(first), Some(after)] =
                [rows[0].bounding_rect()?, rows[ROWS].bounding_rect()?]
            {
                popup.most_height.set(after.y - first.y + 2.0);
            }
        }
        *self.elements.borrow_mut() = elements;
        Ok(())
    }
}

impl Popup {
    /// Scroll the panel until `element` is in sight.
    pub(crate) fn reveal(&self, element: &Element) -> Result<(), Error> {
        let (Some(row), Some(panel)) = (element.bounding_rect()?, self.panel.bounding_rect()?)
        else {
            return Ok(());
        };
        let top = self.panel.scroll_top()?;
        // Inside the panel's border of one pixel.
        let (above, below) = (
            panel.y + 1.0 - row.y,
            row.y + row.height - (panel.y + panel.height - 1.0),
        );
        if above > 0.0 {
            self.panel.scroll_to(0.0, top - f64::from(above))?;
        } else if below > 0.0 {
            self.panel.scroll_to(0.0, top + f64::from(below))?;
        }
        Ok(())
    }
}

impl Content for OptionList {
    fn key(&self, popup: &Popup, key: &PopupKey<'_>) -> Result<After, Error> {
        let page = ROWS as isize - 1;
        if key.is(27, "Escape")
            || key.is(115, "F4")
            || key.alt() && (key.is(38, "ArrowUp") || key.is(40, "ArrowDown"))
        {
            return Ok(After::Close(Closing::Key));
        }
        if key.is(13, "Enter") || key.is(9, "Tab") {
            return Ok(After::Close(Closing::Chosen));
        }
        let from = self.from();
        let to = {
            let rows = &self.shown.borrow().rows;
            if key.is(38, "ArrowUp") {
                stepped(rows, from, -1)
            } else if key.is(40, "ArrowDown") {
                stepped(rows, from, 1)
            } else if key.is(33, "PageUp") {
                stepped(rows, from, -page)
            } else if key.is(34, "PageDown") {
                stepped(rows, from, page)
            } else if key.is(36, "Home") {
                rows.iter().position(can_be_chosen)
            } else if key.is(35, "End") {
                rows.iter().rposition(can_be_chosen)
            } else if let Some(character) = key.character() {
                let mut typeahead = self.typeahead.borrow_mut();
                if character == ' ' && !typeahead.is_typing() {
                    return Ok(After::Stay);
                }
                let current = from.and_then(|place| rows[place].index);
                typeahead
                    .find(character, rows, current)
                    .and_then(|found| rows.iter().position(|row| row.index == Some(found)))
            } else {
                None
            }
        };
        self.key_move(popup, to)
    }

    fn pointer(
        &self,
        popup: &Popup,
        kind: PointerInputKind,
        part: Option<&str>,
        _at: (f32, f32),
    ) -> Result<After, Error> {
        let place = part
            .and_then(|part| part.parse().ok())
            .filter(|place: &usize| {
                let shown = self.shown.borrow();
                shown.rows.get(*place).is_some_and(can_be_chosen)
            });
        if place.is_some() && place != self.at.get() {
            self.keyed.set(None);
            self.at.set(place);
            self.show_highlight(popup, false)?;
        }
        Ok(match (kind, place) {
            (PointerInputKind::Up, Some(_)) => After::Close(Closing::Chosen),
            _ => After::Stay,
        })
    }

    /// Show the options as they are now.
    fn refresh(&self, popup: &Popup) -> Result<After, Error> {
        let Some(select) = popup.owner else {
            return Ok(After::Stay);
        };
        if !popup.page.target_is_live(select)? {
            return Ok(After::Stay);
        }
        popup.page.update_all()?;
        // A select that shows its options itself opens no list.
        if !popup
            .page
            .with_engine(|engine| engine.is_drop_down(select))?
        {
            return Ok(After::Close(Closing::Forgotten));
        }
        let now = Shown::of(&popup.page, select)?;
        if now == *self.shown.borrow() {
            return Ok(After::Stay);
        }
        self.shown.replace(now);
        self.at
            .set(self.at.get().filter(|place| self.has_option(*place)));
        popup.refill(|popup| self.fill(popup))?;
        self.show_highlight(popup, false)?;
        Ok(After::Stay)
    }

    fn closed(&self, popup: &Popup, why: Closing) -> Result<(), Error> {
        let Some(select) = popup.owner else {
            return Ok(());
        };
        let place = match why {
            Closing::Chosen => self.at.get(),
            Closing::Key | Closing::Dismissed => self.keyed.get(),
            Closing::Forgotten => None,
        };
        if let Some(place) = place {
            let rows = popup
                .page
                .with_engine(|engine| engine.select_items(select))??;
            let option = rows.get(place).and_then(|row| row.index);
            // A place that a key marked and that has no option any more
            // leaves nothing chosen.
            if option.is_some() || why != Closing::Chosen {
                popup.page.choose_as_user(select, option.as_slice())?;
            }
        }
        if why == Closing::Chosen && popup.page.target_is_live(select)? {
            popup
                .page
                .dispatch_keyboard_click(select, Modifiers::NONE)?;
        }
        Ok(())
    }
}

impl Document {
    /// Choose options as the user does, with `input` and `change` when that
    /// changes the select.
    pub(super) fn choose_as_user(&self, select: NodeHandle, at: &[usize]) -> Result<bool, Error> {
        let changed = self.with_engine_mut(|engine| engine.choose_options(select, at))?;
        if changed {
            self.notify_control_activation(select)?;
        }
        Ok(changed)
    }

    /// Open the list of a drop-down select.
    pub(super) fn open_select(&self, select: NodeHandle) -> Result<(), Error> {
        self.update_all()?;
        let Some(anchor) = self
            .with_engine_mut(|engine| engine.client_rects(select))?
            .first()
            .copied()
        else {
            return Ok(());
        };
        let (chosen, dark) = self.with_engine(|engine| {
            Ok::<_, div_engine::EngineError>((
                engine.selected_indices(select)?.first().copied(),
                engine.is_dark(select)?,
            ))
        })??;
        let shown = Shown::of(self, select)?;
        let at = chosen.and_then(|chosen| {
            let mut rows = shown.rows.iter();
            rows.position(|row| row.index == Some(chosen))
        });
        let list = Rc::new(OptionList {
            shown: RefCell::new(shown),
            elements: RefCell::default(),
            opened: at,
            at: Cell::new(at),
            keyed: Cell::new(None),
            typeahead: RefCell::default(),
        });
        let content: Rc<dyn Content> = list.clone();
        let popup = self.open_popup(
            Some(select),
            Anchor::Below(anchor),
            dark,
            content,
            |popup| list.fill(popup),
        )?;
        list.show_highlight(&popup, true)
    }
}
