//! A form's entry list and constraint validation (HTML Standard,
//! "Constructing the entry list" and "Constraints").
//!
//! What the standard leaves to the browser, the messages above all, is
//! Chromium 147's in English, recorded in
//! `tests/fidelity/fixtures/form-data-v1/chromium-linux.json`.
//!
//! Not modelled: `pattern`, which needs JavaScript's regular expressions;
//! a file input's files; the click position an `<input type="image">`
//! submits; and `dirname`.

use crate::selector_match::TEXT_FIELD_TYPES;
use crate::{Engine, EngineError, NodeHandle};
use div_dom::ElementTag;

/// Which constraints a control breaks, as the DOM's `ValidityState`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Validity {
    /// `required`, and nothing filled in, checked or chosen.
    pub value_missing: bool,
    /// Not an email address or a URL, in a field of that type.
    pub type_mismatch: bool,
    /// The user's edit left more than `maxlength` characters.
    pub too_long: bool,
    /// The user's edit left fewer than `minlength` characters, but some.
    pub too_short: bool,
    /// Below `min`.
    pub range_underflow: bool,
    /// Above `max`.
    pub range_overflow: bool,
    /// Not on a `step`.
    pub step_mismatch: bool,
    /// Typed text that the type can't read, such as `-` in a number field.
    pub bad_input: bool,
    /// The application set a message of its own.
    pub custom_error: bool,
}

impl Validity {
    /// Whether the control breaks no constraint.
    pub fn valid(self) -> bool {
        self == Self::default()
    }
}

/// The numbers that a number, date or time field compares.
struct Scale {
    /// The input's type.
    kind: &'static str,
    value: f64,
    min: Option<f64>,
    max: Option<f64>,
    base: f64,
    /// `None` for `step="any"`.
    step: Option<f64>,
}

impl Scale {
    /// The allowed values just below and above, where `min` and `max` leave
    /// one, when the value itself isn't allowed.
    fn nearest(&self) -> Option<(Option<f64>, Option<f64>)> {
        let step = self.step?;
        let steps = (self.value - self.base) / step;
        // `0.3` with a step of `0.1` is allowed: decimals aren't exact.
        if (steps - steps.round()).abs() <= 1e-9 * steps.abs().max(1.0) {
            return None;
        }
        let below = self.base + steps.floor() * step;
        let above = self.base + (steps.floor() + 1.0) * step;
        Some((
            Some(below).filter(|below| self.min.is_none_or(|min| *below >= min)),
            Some(above).filter(|above| self.max.is_none_or(|max| *above <= max)),
        ))
    }
}

impl Engine {
    /// The names of `form`'s enabled file inputs, each with a chosen file.
    pub fn form_files(
        &self,
        form: NodeHandle,
    ) -> Result<Vec<(String, std::path::PathBuf)>, EngineError> {
        let mut files = Vec::new();
        for control in self.form_controls(form)? {
            let chosen = self.chosen_files(control)?;
            if chosen.is_empty() || self.is_effectively_disabled(control)? {
                continue;
            }
            let Some(name) = self
                .attribute(control, "name")?
                .filter(|name| !name.is_empty())
            else {
                continue;
            };
            files.extend(chosen.iter().map(|file| (name.to_owned(), file.clone())));
        }
        Ok(files)
    }

    /// What submitting `form` with `submitter` sends: the names and values of
    /// its controls in tree order. Disabled controls, controls without a
    /// name, buttons other than `submitter`, and unchecked boxes send
    /// nothing.
    pub fn form_entries(
        &self,
        form: NodeHandle,
        submitter: Option<NodeHandle>,
    ) -> Result<Vec<(String, String)>, EngineError> {
        let mut entries = Vec::new();
        for control in self.form_controls(form)? {
            let Some(name) = self
                .attribute(control, "name")?
                .filter(|name| !name.is_empty())
            else {
                continue;
            };
            let name = name.to_owned();
            if self.is_effectively_disabled(control)? {
                continue;
            }
            let authored = |default: &str| {
                Ok::<_, EngineError>(
                    self.attribute(control, "value")?
                        .unwrap_or(default)
                        .to_owned(),
                )
            };
            let value = match self.element_tag(control)? {
                ElementTag::Button if submitter == Some(control) => authored("")?,
                ElementTag::Select => {
                    for option in self.chosen_options(control)? {
                        if !self.is_effectively_disabled(option)? {
                            entries.push((name.clone(), self.option_value(option)?));
                        }
                    }
                    continue;
                }
                ElementTag::Input => match self.input_type(control)?.unwrap_or("text") {
                    "checkbox" | "radio" if self.controls[&control.index].checked => {
                        authored("on")?
                    }
                    "submit" if submitter == Some(control) => authored("Submit")?,
                    "file" => {
                        // A file stands for its name where only text goes.
                        let files = self.chosen_files(control)?;
                        if files.is_empty() {
                            entries.push((name.clone(), String::new()));
                        }
                        for file in files {
                            let file = file.file_name().unwrap_or_default();
                            entries.push((name.clone(), file.to_string_lossy().into_owned()));
                        }
                        continue;
                    }
                    "checkbox" | "radio" | "submit" | "button" | "reset" | "image" => continue,
                    "hidden" if name.eq_ignore_ascii_case("_charset_") => "UTF-8".to_owned(),
                    kind => self.sent_value(control, kind)?,
                },
                ElementTag::TextArea => self.control_value(control)?.unwrap_or_default(),
                _ => continue,
            };
            entries.push((name, value));
        }
        Ok(entries)
    }

    /// A field's value after HTML's value sanitization for its type, as far
    /// as [`Self::control_value`] leaves that open.
    fn sent_value(&self, control: NodeHandle, kind: &str) -> Result<String, EngineError> {
        let value = self.control_value(control)?.unwrap_or_default();
        let state = &self.controls[&control.index];
        Ok(match kind {
            "email" if self.attribute(control, "multiple")?.is_some() => value
                .split(',')
                .map(|address| address.trim_matches(|c: char| c.is_ascii_whitespace()))
                .collect::<Vec<_>>()
                .join(","),
            "color" if value.is_empty() => "#000000".to_owned(),
            "range" => match value.parse::<f64>() {
                Ok(number) if number > state.max.max(state.min) => {
                    show_number("number", state.max.max(state.min))
                }
                Ok(number) if number < state.min => show_number("number", state.min),
                _ => value,
            },
            _ => value,
        })
    }

    /// An option's `value`, else its text with single spaces.
    pub(crate) fn option_value(&self, option: NodeHandle) -> Result<String, EngineError> {
        Ok(match self.attribute(option, "value")? {
            Some(value) => value.to_owned(),
            None => self
                .text_content(option)?
                .split_ascii_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
        })
    }

    /// The options of `select` that are chosen. One the application or the
    /// user chose by value wins over the authored `selected`.
    pub(crate) fn chosen_options(
        &self,
        select: NodeHandle,
    ) -> Result<Vec<NodeHandle>, EngineError> {
        let options = self.list_of_options(select)?;
        if self.attribute(select, "multiple")?.is_none() {
            let control = &self.controls[&select.index];
            if control.value_dirty || control.default_value.is_some() {
                // Of options that share the value, the one the user chose.
                let mut first = None;
                for &option in &options {
                    if self.option_value(option)? == control.value {
                        if self
                            .controls
                            .get(&option.index)
                            .is_some_and(|it| it.selected)
                        {
                            return Ok(vec![option]);
                        }
                        first = first.or(Some(option));
                    }
                }
                // A value that no option has leaves none chosen.
                if first.is_some() || control.value_dirty {
                    return Ok(first.into_iter().collect());
                }
            }
        }
        self.selected_options(select)
    }

    /// Whether `control` takes part in constraint validation: a field, box,
    /// select or submit button that the user can change.
    pub fn will_validate(&self, control: NodeHandle) -> Result<bool, EngineError> {
        let read_only = self.attribute(control, "readonly")?.is_some();
        let candidate = match self.element_tag(control)? {
            ElementTag::Input => match self.input_type(control)?.unwrap_or("text") {
                "hidden" | "button" | "reset" => false,
                "checkbox" | "radio" | "file" | "range" | "color" | "submit" | "image" => true,
                _ => !read_only,
            },
            ElementTag::TextArea => !read_only,
            ElementTag::Button => self.is_submit_button(control)?,
            ElementTag::Select => true,
            _ => false,
        };
        // A control in a `datalist` is barred (form-data-v1,
        // `entries_disabled`).
        Ok(candidate && !self.is_effectively_disabled(control)? && !self.in_datalist(control)?)
    }

    /// Set the application's own error message on `control`; an empty one
    /// clears it.
    pub fn set_custom_validity(
        &mut self,
        control: NodeHandle,
        message: &str,
    ) -> Result<(), EngineError> {
        self.resolve(control)?;
        self.controls
            .get_mut(&control.index)
            .ok_or(EngineError::NotAControl)?
            .custom_validity = message.to_owned();
        self.mark_dirty(div_style::InvalidationClass::Accessibility);
        Ok(())
    }

    /// Which constraints `control` breaks. A control that takes no part in
    /// validation breaks none but the application's own.
    pub fn validity(&self, control: NodeHandle) -> Result<Validity, EngineError> {
        let state = self
            .control_state(control)?
            .ok_or(EngineError::NotAControl)?;
        let mut validity = Validity {
            custom_error: !state.custom_validity.is_empty(),
            ..Validity::default()
        };
        if !self.will_validate(control)? {
            return Ok(validity);
        }
        let kind = self.input_type(control)?;
        let value = self.control_value(control)?.unwrap_or_default();
        validity.value_missing = self.value_missing(control, kind, &value)?;
        let is_text = match kind {
            Some(kind) => TEXT_FIELD_TYPES.contains(&kind) && kind != "number",
            None => self.element_tag(control)? == ElementTag::TextArea,
        };
        if is_text && state.user_edited {
            let length = value.encode_utf16().count();
            validity.too_long = self
                .length_limit(control, "maxlength")?
                .is_some_and(|max| length > max);
            validity.too_short = length > 0
                && self
                    .length_limit(control, "minlength")?
                    .is_some_and(|min| length < min);
        }
        match kind {
            Some("email") => {
                validity.type_mismatch = self.email_error(control, &value)?.is_some();
            }
            Some("url") => validity.type_mismatch = !value.is_empty() && !is_absolute_url(&value),
            Some("number") => validity.bad_input = value.is_empty() && !state.value.is_empty(),
            _ => {
                // A date with some parts but no value.
                validity.bad_input = value.is_empty()
                    && self
                        .date_field(control)?
                        .is_some_and(|field| field.parts.iter().any(|part| part.is_filled()));
            }
        }
        if let Some(scale) = self.scale(control)? {
            let below = scale.min.is_some_and(|min| scale.value < min);
            let above = scale.max.is_some_and(|max| scale.value > max);
            // Times wrap around midnight, so a `min` after `max` allows both
            // ends of the day.
            let wraps = scale.kind == "time"
                && matches!((scale.min, scale.max), (Some(min), Some(max)) if min > max);
            validity.range_underflow = below && (!wraps || above);
            validity.range_overflow = above && (!wraps || below);
            validity.step_mismatch = scale.nearest().is_some();
        }
        Ok(validity)
    }

    /// Whether the control's value is before `min` or after `max`. A time
    /// range over midnight has no other rule here, unlike in its validity:
    /// Chrome 147 has every time in it `:out-of-range`
    /// (`selectors-cascade-v1`).
    pub(crate) fn is_beyond_limits(&self, control: NodeHandle) -> Result<bool, EngineError> {
        Ok(self.scale(control)?.is_some_and(|scale| {
            scale.min.is_some_and(|min| scale.value < min)
                || scale.max.is_some_and(|max| scale.value > max)
        }))
    }

    fn value_missing(
        &self,
        control: NodeHandle,
        kind: Option<&str>,
        value: &str,
    ) -> Result<bool, EngineError> {
        let required = |node| Ok::<_, EngineError>(self.attribute(node, "required")?.is_some());
        match kind {
            // One required radio makes its whole group required.
            Some("radio") => {
                let mut any_required = false;
                for member in self.radio_group_members(control)? {
                    if self.controls[&member.index].checked {
                        return Ok(false);
                    }
                    any_required |= required(member)?;
                }
                Ok(any_required)
            }
            Some("checkbox") => Ok(required(control)? && !self.controls[&control.index].checked),
            Some("range" | "color" | "submit" | "image") => Ok(false),
            Some(_) => Ok(required(control)? && value.is_empty()),
            None => match self.element_tag(control)? {
                ElementTag::TextArea => Ok(required(control)? && value.is_empty()),
                ElementTag::Select if required(control)? => {
                    let chosen = self.chosen_options(control)?;
                    let Some(&first) = chosen.first() else {
                        return Ok(true);
                    };
                    // The placeholder: a first option with an empty value.
                    Ok(self.attribute(control, "multiple")?.is_none()
                        && self
                            .attribute(control, "size")?
                            .is_none_or(|size| size.trim() == "1")
                        && self.list_of_options(control)?.first() == Some(&first)
                        && self.parent(first)? == Some(control)
                        && self.option_value(first)?.is_empty())
                }
                _ => Ok(false),
            },
        }
    }

    fn length_limit(&self, control: NodeHandle, name: &str) -> Result<Option<usize>, EngineError> {
        Ok(self
            .attribute(control, name)?
            .and_then(|limit| limit.trim().parse().ok()))
    }

    fn scale(&self, control: NodeHandle) -> Result<Option<Scale>, EngineError> {
        let Some(kind @ ("number" | "date" | "month" | "week" | "time" | "datetime-local")) =
            self.input_type(control)?
        else {
            return Ok(None);
        };
        let value = self.control_value(control)?.unwrap_or_default();
        let Some(value) = to_number(kind, &value) else {
            return Ok(None);
        };
        let (min, max, base, step) = self.scale_limits(control, kind)?;
        Ok(Some(Scale {
            kind,
            value,
            min,
            max,
            base,
            step,
        }))
    }

    /// What `min`, `max` and `step` say about a control of the type `kind`:
    /// the limits, where the steps start and how far they go, which `any`
    /// leaves open.
    pub(crate) fn scale_limits(
        &self,
        control: NodeHandle,
        kind: &str,
    ) -> Result<(Option<f64>, Option<f64>, f64, Option<f64>), EngineError> {
        let limit = |name| {
            Ok::<_, EngineError>(
                self.attribute(control, name)?
                    .and_then(|text| to_number(kind, text)),
            )
        };
        let (min, max) = (limit("min")?, limit("max")?);
        let default_step = match kind {
            "time" | "datetime-local" => 60.0,
            _ => 1.0,
        };
        let step = match self.attribute(control, "step")? {
            Some(step) if step.trim().eq_ignore_ascii_case("any") => None,
            Some(step) => Some(
                to_number("number", step.trim())
                    .filter(|step| *step > 0.0)
                    .unwrap_or(default_step),
            ),
            None => Some(default_step),
        };
        let base = min
            .or_else(|| {
                let default = self.controls[&control.index].default_value.as_deref()?;
                to_number(kind, default)
            })
            .unwrap_or(0.0);
        Ok((min, max, base, step))
    }

    /// Chromium's message for what is wrong with an email field.
    fn email_error(&self, control: NodeHandle, value: &str) -> Result<Option<String>, EngineError> {
        if value.is_empty() {
            return Ok(None);
        }
        if self.attribute(control, "multiple")?.is_none() {
            return Ok(email_address_error(value));
        }
        Ok(value.split(',').find_map(|address| {
            let address = address.trim_matches(|character: char| character.is_ascii_whitespace());
            if address.is_empty() {
                Some("Please enter a non-empty email address.".to_owned())
            } else {
                email_address_error(address)
            }
        }))
    }

    /// The message a browser shows for `control`: the application's own, else
    /// Chromium's English one for the first broken constraint; empty when the
    /// control is valid or takes no part in validation.
    pub fn validation_message(&self, control: NodeHandle) -> Result<String, EngineError> {
        let validity = self.validity(control)?;
        if validity.valid() || !self.will_validate(control)? {
            return Ok(String::new());
        }
        if validity.custom_error {
            return Ok(self.controls[&control.index].custom_validity.clone());
        }
        if validity.bad_input {
            return Ok("Please enter a number.".to_owned());
        }
        let kind = self.input_type(control)?;
        if validity.value_missing {
            return Ok(match kind {
                Some("checkbox") => "Please check this box if you want to proceed.",
                Some("radio") => "Please select one of these options.",
                Some("file") => "Please select a file.",
                None if self.element_tag(control)? == ElementTag::Select => {
                    "Please select an item in the list."
                }
                _ => "Please fill out this field.",
            }
            .to_owned());
        }
        let value = self.control_value(control)?.unwrap_or_default();
        if validity.type_mismatch {
            return Ok(match kind {
                Some("email") => self.email_error(control, &value)?.unwrap_or_default(),
                _ => "Please enter a URL.".to_owned(),
            });
        }
        if validity.too_long || validity.too_short {
            let length = value.encode_utf16().count();
            let (verb, name, side) = if validity.too_long {
                ("shorten", "maxlength", "less")
            } else {
                ("lengthen", "minlength", "more")
            };
            let limit = self.length_limit(control, name)?.unwrap_or_default();
            let characters = if length == 1 {
                "character"
            } else {
                "characters"
            };
            return Ok(format!(
                "Please {verb} this text to {limit} characters or {side} \
                 (you are currently using {length} {characters})."
            ));
        }
        let Some(scale) = self.scale(control)? else {
            return Ok(String::new());
        };
        let show = |value: f64| show_number(scale.kind, value);
        let is_number = scale.kind == "number";
        Ok(match (scale.min, scale.max, scale.nearest()) {
            (Some(min), _, _) if validity.range_underflow && is_number => {
                format!("Value must be greater than or equal to {}.", show(min))
            }
            (Some(min), _, _) if validity.range_underflow => {
                format!("Value must be {} or later.", show(min))
            }
            (_, Some(max), _) if validity.range_overflow && is_number => {
                format!("Value must be less than or equal to {}.", show(max))
            }
            (_, Some(max), _) if validity.range_overflow => {
                format!("Value must be {} or earlier.", show(max))
            }
            (_, _, Some((Some(below), Some(above)))) => format!(
                "Please enter a valid value. The two nearest valid values are {} and {}.",
                show(below),
                show(above),
            ),
            (_, _, Some((Some(one), None) | (None, Some(one)))) => format!(
                "Please enter a valid value. The nearest valid value is {}.",
                show(one),
            ),
            _ => "Please enter a valid value.".to_owned(),
        })
    }

    /// The controls of `form` that break a constraint, in tree order.
    pub fn invalid_controls(&self, form: NodeHandle) -> Result<Vec<NodeHandle>, EngineError> {
        let mut invalid = Vec::new();
        for control in self.form_controls(form)? {
            if self.will_validate(control)? && !self.validity(control)?.valid() {
                invalid.push(control);
            }
        }
        Ok(invalid)
    }

    /// Whether a submission through `submitter` validates `form` first: not
    /// with `novalidate` on the form or `formnovalidate` on the submitter.
    pub fn submission_validates(
        &self,
        form: NodeHandle,
        submitter: Option<NodeHandle>,
    ) -> Result<bool, EngineError> {
        if self.attribute(form, "novalidate")?.is_some() {
            return Ok(false);
        }
        Ok(match submitter {
            Some(submitter) => self.attribute(submitter, "formnovalidate")?.is_none(),
            None => true,
        })
    }

    /// Whether `focus()` would focus the element now.
    pub fn can_take_focus(&self, handle: NodeHandle) -> bool {
        self.is_focusable(handle)
    }
}

/// Chromium's message for one address that isn't one by HTML's grammar.
fn email_address_error(address: &str) -> Option<String> {
    let Some((local, domain)) = address.split_once('@') else {
        return Some(format!(
            "Please include an '@' in the email address. '{address}' is missing an '@'."
        ));
    };
    if local.is_empty() {
        return Some(format!(
            "Please enter a part followed by '@'. '{address}' is incomplete."
        ));
    }
    if domain.is_empty() {
        return Some(format!(
            "Please enter a part following '@'. '{address}' is incomplete."
        ));
    }
    let local_symbol = |character: &char| {
        !character.is_ascii_alphanumeric() && !".!#$%&'*+/=?^_`{|}~-".contains(*character)
    };
    if let Some(symbol) = local.chars().find(local_symbol) {
        return Some(format!(
            "A part followed by '@' should not contain the symbol '{symbol}'."
        ));
    }
    // An international domain is turned into ASCII first, so its letters
    // are allowed.
    let domain_symbol = |character: &char| {
        character.is_ascii() && !character.is_ascii_alphanumeric() && !".-".contains(*character)
    };
    if let Some(symbol) = domain.chars().find(domain_symbol) {
        return Some(format!(
            "A part following '@' should not contain the symbol '{symbol}'."
        ));
    }
    if domain.starts_with('.') || domain.ends_with('.') || domain.contains("..") {
        return Some(format!("'.' is used at a wrong position in '{domain}'."));
    }
    domain
        .split('.')
        .any(|label| label.len() > 63 || label.starts_with('-') || label.ends_with('-'))
        .then(|| "Please enter an email address.".to_owned())
}

/// Whether the URL Standard's parser takes `text` without a base URL. This
/// checks the scheme, and for the schemes with a host the host and port; it
/// doesn't check IPv4 numbers or an IPv6 address's inside.
fn is_absolute_url(text: &str) -> bool {
    let Some((scheme, rest)) = text.split_once(':') else {
        return false;
    };
    if !scheme.starts_with(|first: char| first.is_ascii_alphabetic())
        || !scheme
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "+-.".contains(character))
    {
        return false;
    }
    let special = ["http", "https", "ws", "wss", "ftp"]
        .iter()
        .any(|known| scheme.eq_ignore_ascii_case(known));
    let authority = if special {
        rest.trim_start_matches(['/', '\\'])
    } else if let Some(rest) = rest.strip_prefix("//") {
        rest
    } else {
        return true;
    };
    let end = authority
        .find(|character| "/?#".contains(character) || (special && character == '\\'))
        .unwrap_or(authority.len());
    let authority = &authority[..end];
    let host_and_port = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let (host, port) = match host_and_port.strip_prefix('[') {
        Some(rest) => match rest.split_once(']') {
            Some((address, "")) => (address, ""),
            Some((address, port)) if port.starts_with(':') => (address, &port[1..]),
            _ => return false,
        },
        None => host_and_port.split_once(':').unwrap_or((host_and_port, "")),
    };
    let port_is_valid = port.is_empty()
        || (port.bytes().all(|byte| byte.is_ascii_digit()) && port.parse::<u16>().is_ok());
    let host_is_valid = if host.is_empty() {
        !special && port.is_empty()
    } else {
        !host.contains(['<', '>', '^', '|', '[', ']'])
    };
    port_is_valid && host_is_valid
}

/// A field's value as the number its limits compare: a date in days since
/// 1970, a month and a week in months and weeks since then, and times in
/// seconds. `None` when `text` isn't a value of that type.
pub(crate) fn to_number(kind: &str, text: &str) -> Option<f64> {
    match kind {
        "number" => text
            .trim_start_matches('-')
            .starts_with(|first: char| first.is_ascii_digit() || first == '.')
            .then(|| text.parse::<f64>().ok())
            .flatten()
            .filter(|number| number.is_finite()),
        "date" => parse_date(text).map(|days| days as f64),
        "month" => {
            let (year, month) = parse_month(text)?;
            Some(((year - 1970) * 12 + month - 1) as f64)
        }
        "week" => {
            let (year, week) = text.split_once("-W")?;
            let (year, week) = (digits(year, 4)?, digits(week, 2)?);
            if year == 0 {
                return None;
            }
            let first = first_week(year);
            let weeks = first_week(year + 1) - first;
            (1..=weeks)
                .contains(&week)
                .then_some((first + week - 1) as f64)
        }
        "time" => parse_time(text),
        "datetime-local" => {
            let (date, time) = text.split_once(['T', ' '])?;
            Some(parse_date(date)? as f64 * 86400.0 + parse_time(time)?)
        }
        _ => None,
    }
}

/// `value` as Chromium's English messages show it. Seconds other than zero
/// aren't in the capture.
fn show_number(kind: &str, value: f64) -> String {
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
    let date = |days: f64| {
        let (year, month, day) = civil(days as i64);
        format!("{month}/{day}/{year}")
    };
    let time = |seconds: f64| {
        let whole = seconds as i64;
        let (hour, minute, second) = (whole / 3600, whole / 60 % 60, whole % 60);
        let half = if hour < 12 { "AM" } else { "PM" };
        let hour = (hour + 11) % 12 + 1;
        let second = if second == 0 {
            String::new()
        } else {
            format!(":{second:02}")
        };
        format!("{hour}:{minute:02}{second}\u{202f}{half}")
    };
    match kind {
        "date" => date(value),
        "time" => time(value),
        "datetime-local" => {
            let days = (value / 86400.0).floor();
            format!("{}, {}", date(days), time(value - days * 86400.0))
        }
        "month" => {
            let months = value as i64;
            let name = MONTHS[months.rem_euclid(12) as usize];
            format!("{name} {}", 1970 + months.div_euclid(12))
        }
        "week" => {
            let weeks = value as i64;
            // A week belongs to the year of its Thursday.
            let (year, _, _) = civil(weeks * 7);
            format!("Week {:02}, {year}", weeks - first_week(year) + 1)
        }
        _ => {
            // Without the digits that only binary fractions have.
            let rounded = (value * 1e10).round() / 1e10;
            format!("{rounded}")
        }
    }
}

/// `text` as a number: exactly two digits, or at least the four of a year.
fn digits(text: &str, least: usize) -> Option<i64> {
    let length_is_valid = if least == 2 {
        text.len() == 2
    } else {
        (least..=6).contains(&text.len())
    };
    (length_is_valid && text.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

fn parse_month(text: &str) -> Option<(i64, i64)> {
    let (year, month) = text.split_once('-')?;
    let (year, month) = (digits(year, 4)?, digits(month, 2)?);
    (year > 0 && (1..=12).contains(&month)).then_some((year, month))
}

fn parse_date(text: &str) -> Option<i64> {
    let (year_month, day) = text.rsplit_once('-')?;
    let (year, month) = parse_month(year_month)?;
    let day = digits(day, 2)?;
    let days = days_since_1970(year, month, day);
    // A day the month doesn't have lands in another month.
    (civil(days) == (year, month, day) && days <= LAST_DAY).then_some(days)
}

/// The last day a `Date` can hold: 8.64e15 milliseconds (ECMAScript, "Time
/// Values and Time Range").
const LAST_DAY: i64 = 100_000_000;

/// The most days from 1970 that [`civil`] counts, far beyond what any field
/// holds. A number from a program can ask for any of them, and more would
/// overflow.
const MOST_DAYS: i64 = 1_000_000_000_000_000_000;

/// A valid local date and time as the "normalized" string of HTML: with `T`
/// and without seconds that are zero.
pub(crate) fn normalized_local_time(text: &str) -> String {
    let text = text.replacen(' ', "T", 1);
    let (minutes, seconds) = text.split_at(text.len().min(text.find(':').unwrap_or(0) + 3));
    let zero = seconds
        .bytes()
        .all(|byte| matches!(byte, b':' | b'.' | b'0'));
    if zero {
        return minutes.to_owned();
    }
    let seconds = match seconds.split_once('.') {
        Some(_) => seconds.trim_end_matches('0').trim_end_matches('.'),
        None => seconds,
    };
    format!("{minutes}{seconds}")
}

fn parse_time(text: &str) -> Option<f64> {
    let mut parts = text.splitn(3, ':');
    let (hour, minute) = (digits(parts.next()?, 2)?, digits(parts.next()?, 2)?);
    let seconds = match parts.next() {
        None => 0.0,
        Some(seconds) => {
            let (whole, fraction) = seconds.split_once('.').unwrap_or((seconds, "0"));
            // At most milliseconds (HTML, "parse a time component").
            if fraction.is_empty()
                || fraction.len() > 3
                || !fraction.bytes().all(|byte| byte.is_ascii_digit())
            {
                return None;
            }
            digits(whole, 2)?;
            seconds.parse::<f64>().ok()?
        }
    };
    (hour < 24 && minute < 60 && seconds < 60.0)
        .then_some((hour * 3600 + minute * 60) as f64 + seconds)
}

/// Days from 1970-01-01 to a date of the Gregorian calendar.
pub(crate) fn days_since_1970(year: i64, month: i64, day: i64) -> i64 {
    const BEFORE: [i64; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let leap_days = |year: i64| year / 4 - year / 100 + year / 400;
    let is_leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    (year - 1970) * 365 + leap_days(year - 1) - leap_days(1969)
        + BEFORE[(month - 1) as usize]
        + i64::from(is_leap && month > 2)
        + day
        - 1
}

/// The year, month and day that is `days` after 1970-01-01, which count up to
/// [`MOST_DAYS`] either way.
pub(crate) fn civil(days: i64) -> (i64, i64, i64) {
    let days = days.clamp(-MOST_DAYS, MOST_DAYS);
    let mut year = 1970 + (days as f64 / 365.2425).floor() as i64;
    while days_since_1970(year + 1, 1, 1) <= days {
        year += 1;
    }
    while days_since_1970(year, 1, 1) > days {
        year -= 1;
    }
    let month = (1..=12)
        .rev()
        .find(|month| days_since_1970(year, *month, 1) <= days)
        .unwrap_or(1);
    (year, month, days - days_since_1970(year, month, 1) + 1)
}

/// The number of the ISO week 1 of `year`, counted from the week of
/// 1970-01-01: the week that holds January 4.
pub(crate) fn first_week(year: i64) -> i64 {
    // 1970-01-01 is a Thursday, so its week starts three days before it.
    (days_since_1970(year, 1, 4) + 3).div_euclid(7)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_weeks_follow_the_calendar() {
        // 2000 is a leap year, 1900 is not.
        assert_eq!(to_number("date", "2000-03-01"), Some(11017.0));
        assert_eq!(to_number("date", "1900-02-29"), None);
        assert_eq!(to_number("date", "2026-04-31"), None);
        for days in [-25567, -1, 0, 59, 10956, 11016, 20812] {
            let (year, month, day) = civil(days);
            assert_eq!(days_since_1970(year, month, day), days);
        }
        // ISO 8601: 2020 has 53 weeks, 2025 has 52.
        assert_eq!(
            show_number("week", to_number("week", "2020-W53").unwrap()),
            "Week 53, 2020"
        );
        assert_eq!(to_number("week", "2025-W53"), None);
        assert_eq!(to_number("time", "24:00"), None);
    }

    #[test]
    fn every_number_of_days_has_a_date() {
        assert_eq!(civil(LAST_DAY), (275_760, 9, 13));
        // As far as it counts, and no further.
        for days in [MOST_DAYS - 1, MOST_DAYS, 1 - MOST_DAYS, -MOST_DAYS] {
            let (year, month, day) = civil(days);
            assert_eq!(days_since_1970(year, month, day), days);
        }
        for days in [MOST_DAYS + 1, i64::MAX] {
            assert_eq!(civil(days), civil(MOST_DAYS));
        }
        for days in [-MOST_DAYS - 1, i64::MIN] {
            assert_eq!(civil(days), civil(-MOST_DAYS));
        }
    }

    #[test]
    fn urls_need_a_scheme_and_a_host() {
        for good in [
            "https://a.b",
            "http:a",
            "data:,x",
            "file:///a",
            "https://[::1]:80/",
        ] {
            assert!(is_absolute_url(good), "{good}");
        }
        for bad in [
            "a.b",
            "1a://b",
            "https://:80",
            "https://a:b",
            "https://a:70000",
            "https://[::1",
        ] {
            assert!(!is_absolute_url(bad), "{bad}");
        }
    }
}
