//! The picker of a colour input: an area of saturation and brightness, a
//! strip of hues, and the colour as text.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use div_engine::NodeHandle;

use super::{After, Anchor, Closing, Content, Popup, PopupKey};
use crate::document::Document;
use crate::pointer::PointerInputKind;
use crate::{Element, Error};

/// The area's and the strip's size, as in the style sheet.
const WIDTH: f32 = 200.0;
const HEIGHT: f32 = 130.0;
/// Where the area starts in the popup: its border and padding.
const INSET: f32 = 9.0;
/// Where the strip of hues starts, from the area's bottom.
const RING: f32 = 6.0;

/// A colour as the picker moves in it: a hue of 0 to 360 degrees, and
/// saturation and brightness of 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Hsv {
    hue: f32,
    saturation: f32,
    brightness: f32,
}

impl Hsv {
    fn of_text(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#')?;
        if digits.len() != 6 || !digits.is_ascii() {
            return None;
        }
        let channel = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
        let [red, green, blue] =
            [channel(0)?, channel(2)?, channel(4)?].map(|channel| f32::from(channel) / 255.0);
        let most = red.max(green).max(blue);
        let span = most - red.min(green).min(blue);
        let sixth = if span == 0.0 {
            0.0
        } else if most == red {
            ((green - blue) / span).rem_euclid(6.0)
        } else if most == green {
            (blue - red) / span + 2.0
        } else {
            (red - green) / span + 4.0
        };
        Some(Self {
            hue: sixth * 60.0,
            saturation: if most == 0.0 { 0.0 } else { span / most },
            brightness: most,
        })
    }

    fn text(self) -> String {
        let channel = |offset: f32| {
            let at = (offset + self.hue / 60.0).rem_euclid(6.0);
            let part = at.min(4.0 - at).clamp(0.0, 1.0);
            let value = self.brightness * (1.0 - self.saturation * part);
            (value * 255.0).round() as u8
        };
        format!(
            "#{:02x}{:02x}{:02x}",
            channel(5.0),
            channel(3.0),
            channel(1.0)
        )
    }
}

/// What of the picker has the keyboard, in the order of the Tab key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Region {
    Area,
    Hue,
    Text,
}

struct ColorPicker {
    original: String,
    color: Cell<Hsv>,
    region: Cell<Region>,
    /// The part the pressed pointer moves in.
    dragged: Cell<Option<Region>>,
    /// The digits typed in place of the colour's own.
    typed: RefCell<Option<String>>,
}

impl ColorPicker {
    fn value(&self, popup: &Popup) -> Result<String, Error> {
        let Some(owner) = popup.owner else {
            return Ok(String::new());
        };
        let value = popup
            .page
            .with_engine(|engine| engine.control_value(owner))??;
        Ok(value.unwrap_or_default())
    }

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

    fn set(&self, popup: &Popup, color: Hsv) -> Result<(), Error> {
        self.color.set(color);
        *self.typed.borrow_mut() = None;
        self.apply(popup, &color.text())?;
        self.draw(popup)
    }

    /// Move the colour to where the pointer is in the area or the strip.
    fn point(&self, popup: &Popup, region: Region, (x, y): (f32, f32)) -> Result<(), Error> {
        let across = ((x - INSET) / WIDTH).clamp(0.0, 1.0);
        let mut color = self.color.get();
        if region == Region::Hue {
            color.hue = across * 360.0;
        } else {
            color.saturation = across;
            color.brightness = 1.0 - ((y - INSET) / HEIGHT).clamp(0.0, 1.0);
        }
        self.set(popup, color)
    }

    fn draw(&self, popup: &Popup) -> Result<(), Error> {
        let color = self.color.get();
        let focused = |region| {
            if self.region.get() == region {
                " focus"
            } else {
                ""
            }
        };
        let colors = popup.element("colors", "")?;
        let hue = Hsv {
            saturation: 1.0,
            brightness: 1.0,
            ..color
        };
        let area = popup.part(&format!("area{}", focused(Region::Area)), "", "area")?;
        area.set_attribute(
            "style",
            &format!(
                "background-image: linear-gradient(to top, #000000, rgba(0, 0, 0, 0)), \
                 linear-gradient(to right, #ffffff, {})",
                hue.text()
            ),
        )?;
        let ring = |left: f32, top: f32| -> Result<Element, Error> {
            let ring = popup.element("ring", "")?;
            let place = format!("left: {}px; top: {}px", left - RING, top - RING);
            ring.set_attribute("style", &place)?;
            Ok(ring)
        };
        area.append_child(&ring(
            color.saturation * WIDTH,
            (1.0 - color.brightness) * HEIGHT,
        )?)?;
        let strip = popup.part(&format!("hue{}", focused(Region::Hue)), "", "hue")?;
        strip.append_child(&ring(color.hue / 360.0 * WIDTH, RING)?)?;
        let chosen = popup.element("chosen", "")?;
        let sample = popup.element("sample", "")?;
        sample.set_attribute("style", &format!("background-color: {}", color.text()))?;
        chosen.append_child(&sample)?;
        let text = match &*self.typed.borrow() {
            Some(typed) => format!("#{typed}"),
            None => color.text(),
        };
        chosen.append_child(&popup.part(
            &format!("hex{}", focused(Region::Text)),
            &text,
            "text",
        )?)?;
        for part in [area, strip, chosen] {
            colors.append_child(&part)?;
        }
        popup.show(&[colors])
    }

    fn type_digit(&self, popup: &Popup, character: Option<char>) -> Result<(), Error> {
        let mut digits = self
            .typed
            .borrow()
            .clone()
            .unwrap_or_else(|| match character {
                // The first digit replaces the colour, Backspace shortens it.
                Some(_) => String::new(),
                None => self.color.get().text()[1..].to_owned(),
            });
        match character {
            Some(digit) if digit.is_ascii_hexdigit() && digits.len() < 6 => {
                digits.push(digit.to_ascii_lowercase());
            }
            Some(_) => return Ok(()),
            None => {
                digits.pop();
            }
        }
        if let Some(color) = Hsv::of_text(&format!("#{digits}")) {
            return self.set(popup, color);
        }
        *self.typed.borrow_mut() = Some(digits);
        self.draw(popup)
    }
}

impl Content for ColorPicker {
    fn key(&self, popup: &Popup, key: &PopupKey<'_>) -> Result<After, Error> {
        if key.is(27, "Escape") {
            // Escape first takes back what the picker changed.
            if self.value(popup)? == self.original {
                return Ok(After::Close(Closing::Key));
            }
            self.apply(popup, &self.original)?;
            if let Some(color) = Hsv::of_text(&self.original) {
                self.color.set(color);
            }
            *self.typed.borrow_mut() = None;
            self.draw(popup)?;
            return Ok(After::Stay);
        }
        if key.is(13, "Enter") {
            return Ok(After::Close(Closing::Chosen));
        }
        if key.is(9, "Tab") {
            let forward = !key.modifiers.contains(crate::Modifiers::SHIFT);
            let next = match (self.region.get(), forward) {
                (Region::Area, true) | (Region::Text, false) => Region::Hue,
                (Region::Hue, true) | (Region::Area, false) => Region::Text,
                (Region::Text, true) | (Region::Hue, false) => Region::Area,
            };
            self.region.set(next);
            self.draw(popup)?;
            return Ok(After::Stay);
        }
        let step = if key.modifiers.contains(crate::Modifiers::SHIFT) {
            0.1
        } else {
            0.01
        };
        let across = match key {
            key if key.is(37, "ArrowLeft") => -step,
            key if key.is(39, "ArrowRight") => step,
            _ => 0.0,
        };
        let up = match key {
            key if key.is(38, "ArrowUp") => step,
            key if key.is(40, "ArrowDown") => -step,
            _ => 0.0,
        };
        let mut color = self.color.get();
        match self.region.get() {
            Region::Text if key.is(8, "Backspace") => self.type_digit(popup, None)?,
            Region::Text => {
                if let Some(character) = key.character() {
                    self.type_digit(popup, Some(character))?;
                }
            }
            _ if across == 0.0 && up == 0.0 => {}
            Region::Area => {
                color.saturation = (color.saturation + across).clamp(0.0, 1.0);
                color.brightness = (color.brightness + up).clamp(0.0, 1.0);
                self.set(popup, color)?;
            }
            Region::Hue => {
                color.hue = (color.hue + (across + up) * 360.0).clamp(0.0, 360.0);
                self.set(popup, color)?;
            }
        }
        Ok(After::Stay)
    }

    fn pointer(
        &self,
        popup: &Popup,
        kind: PointerInputKind,
        part: Option<&str>,
        at: (f32, f32),
    ) -> Result<After, Error> {
        if kind == PointerInputKind::Down {
            let region = match part {
                Some("area") => Some(Region::Area),
                Some("hue") => Some(Region::Hue),
                Some("text") => Some(Region::Text),
                _ => None,
            };
            if let Some(region) = region {
                self.region.set(region);
                self.dragged.set(Some(region));
            }
            if region == Some(Region::Text) {
                self.draw(popup)?;
            }
        }
        if let Some(region @ (Region::Area | Region::Hue)) = self.dragged.get() {
            self.point(popup, region, at)?;
        }
        if matches!(kind, PointerInputKind::Up | PointerInputKind::Cancel) {
            self.dragged.set(None);
        }
        Ok(After::Stay)
    }

    fn closed(&self, popup: &Popup, why: Closing) -> Result<(), Error> {
        if why != Closing::Forgotten && self.value(popup)? != self.original {
            popup.tell_owner(&["change"])?;
        }
        Ok(())
    }
}

impl Document {
    /// Open the picker of a colour field.
    pub(super) fn open_color_picker(&self, field: NodeHandle) -> Result<(), Error> {
        self.update_all()?;
        let Some(anchor) = self
            .with_engine_mut(|engine| engine.client_rects(field))?
            .first()
            .copied()
        else {
            return Ok(());
        };
        let (original, dark) = self.with_engine(|engine| {
            Ok::<_, div_engine::EngineError>((
                engine.control_value(field)?.unwrap_or_default(),
                engine.is_dark(field)?,
            ))
        })??;
        let color = Hsv::of_text(&original).unwrap_or(Hsv {
            hue: 0.0,
            saturation: 0.0,
            brightness: 0.0,
        });
        let picker = Rc::new(ColorPicker {
            original,
            color: Cell::new(color),
            region: Cell::new(Region::Area),
            dragged: Cell::new(None),
            typed: RefCell::default(),
        });
        let content: Rc<dyn Content> = picker.clone();
        let anchor = Anchor::Below(crate::Rect {
            width: 0.0,
            ..anchor
        });
        self.open_popup(Some(field), anchor, dark, content, |popup| {
            picker.draw(popup)
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::Hsv;

    #[test]
    fn colours_survive_the_way_through_hue_and_back() {
        for text in [
            "#000000", "#ffffff", "#ff0000", "#336699", "#12fe9a", "#7f007e",
        ] {
            assert_eq!(Hsv::of_text(text).unwrap().text(), text);
        }
        assert_eq!(Hsv::of_text("#33669"), None);
    }
}
