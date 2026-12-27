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
        let options: Vec<_> = rows.iter().filter(|row| !row.disabled).collect();
        let at = options
            .iter()
            .position(|row| row.index.is_some() && row.index == current);
        let start = match at {
            Some(at) if repeated => at + 1,
            Some(at) => at,
            None => 0,
        };
        (0..options.len())
            .map(|step| options[(start + step) % options.len()])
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

/// An open list of options.
struct OptionList {
    rows: Vec<SelectRow>,
    elements: RefCell<Vec<Element>>,
    /// The highlighted option.
    at: Cell<Option<usize>>,
    /// Whether a key highlighted it. Closing the list keeps such a choice.
    keyed: Cell<bool>,
    typeahead: RefCell<Typeahead>,
}

impl OptionList {
    fn highlight(&self, popup: &Popup, at: Option<usize>, reveal: bool) -> Result<(), Error> {
        if at == self.at.get() || at.is_none() {
            return Ok(());
        }
        self.at.set(at);
        self.show_highlight(popup, reveal)
    }

    fn show_highlight(&self, popup: &Popup, reveal: bool) -> Result<(), Error> {
        let at = self.at.get();
        for (row, element) in self.rows.iter().zip(self.elements.borrow().iter()) {
            let on = at.is_some() && row.index == at;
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
        if to.is_some() {
            self.keyed.set(true);
        }
        self.highlight(popup, to, true)?;
        Ok(After::Stay)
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

impl OptionList {
    /// Where the marked option is in the select's list of options now, which
    /// a program may have changed since the list opened. An option that was
    /// built again counts as the same when it is the only one with its text.
    /// `None` when it left the select or can't be chosen any more.
    fn chosen_now(&self, page: &Document, select: NodeHandle) -> Result<Option<usize>, Error> {
        let Some(marked) = self
            .at
            .get()
            .and_then(|at| self.rows.iter().find(|row| row.index == Some(at)))
        else {
            return Ok(None);
        };
        let rows = page.with_engine(|engine| engine.select_rows(select))??;
        let now = rows
            .iter()
            .find(|row| row.node == marked.node)
            .or_else(|| {
                let mut alike = rows
                    .iter()
                    .filter(|row| row.index.is_some() && row.label == marked.label);
                alike.next().filter(|_| alike.next().is_none())
            });
        Ok(now.filter(|row| !row.disabled).and_then(|row| row.index))
    }
}

impl Content for OptionList {
    fn key(&self, popup: &Popup, key: &PopupKey<'_>) -> Result<After, Error> {
        let at = self.at.get();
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
        let to = if key.is(38, "ArrowUp") {
            moved(&self.rows, at, -1)
        } else if key.is(40, "ArrowDown") {
            moved(&self.rows, at, 1)
        } else if key.is(33, "PageUp") {
            moved(&self.rows, at, -page)
        } else if key.is(34, "PageDown") {
            moved(&self.rows, at, page)
        } else if key.is(36, "Home") {
            moved(&self.rows, at, -(self.rows.len() as isize))
        } else if key.is(35, "End") {
            moved(&self.rows, at, self.rows.len() as isize)
        } else if let Some(character) = key.character() {
            let mut typeahead = self.typeahead.borrow_mut();
            if character == ' ' && !typeahead.is_typing() {
                return Ok(After::Stay);
            }
            typeahead.find(character, &self.rows, at)
        } else {
            None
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
        let option = part
            .and_then(|part| part.parse().ok())
            .and_then(|row: usize| self.rows.get(row))
            .filter(|row| !row.disabled)
            .and_then(|row| row.index);
        if option.is_some() && option != self.at.get() {
            self.keyed.set(false);
            self.highlight(popup, option, false)?;
        }
        Ok(match (kind, option) {
            (PointerInputKind::Up, Some(_)) => After::Close(Closing::Chosen),
            _ => After::Stay,
        })
    }

    fn closed(&self, popup: &Popup, why: Closing) -> Result<(), Error> {
        let Some(select) = popup.owner else {
            return Ok(());
        };
        let keeps = why == Closing::Chosen || why != Closing::Forgotten && self.keyed.get();
        if keeps {
            if let Some(at) = self.chosen_now(&popup.page, select)? {
                popup.page.choose_as_user(select, &[at])?;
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
        let (rows, at, dark) = self.with_engine(|engine| {
            Ok::<_, div_engine::EngineError>((
                engine.select_rows(select)?,
                engine.selected_indices(select)?.first().copied(),
                engine.is_dark(select)?,
            ))
        })??;
        let mut looks = Vec::with_capacity(rows.len());
        for row in &rows {
            looks.push(self.with_engine(|engine| engine.computed_style(row.node).cloned())??);
        }
        let list = Rc::new(OptionList {
            rows,
            elements: RefCell::default(),
            at: Cell::new(at),
            keyed: Cell::new(false),
            typeahead: RefCell::default(),
        });
        let content: Rc<dyn Content> = list.clone();
        let popup = self.open_popup(
            Some(select),
            Anchor::Below(anchor),
            dark,
            content,
            |popup| {
                let mut elements = Vec::with_capacity(list.rows.len());
                for (index, (row, look)) in list.rows.iter().zip(&looks).enumerate() {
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
                    let element = popup.part(class, &text, &index.to_string())?;
                    if !row.separator {
                        element.set_font_family(look.font_family.clone())?;
                        element.set_font_size(div_style::LengthValue::px(look.font_size))?;
                        element.set_font_weight(look.font_weight)?;
                        element.set_font_style(look.font_style)?;
                        if look.direction == div_style::Direction::Rtl {
                            element.set_attribute("dir", "rtl")?;
                        }
                    }
                    elements.push(element);
                }
                popup.show(&elements)?;
                if elements.len() > ROWS {
                    popup.document.update_all()?;
                    let rows = [&elements[0], &elements[ROWS]];
                    if let [Some(first), Some(after)] =
                        [rows[0].bounding_rect()?, rows[1].bounding_rect()?]
                    {
                        popup.most_height.set(after.y - first.y + 2.0);
                    }
                }
                *list.elements.borrow_mut() = elements;
                Ok(())
            },
        )?;
        list.show_highlight(&popup, true)
    }
}
