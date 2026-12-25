//! The state, text and size of the controls the browser preset draws.
//!
//! CSS Basic User Interface 4, section 7.2: a control keeps its native look
//! until the author sets a background or a border. HTML section 15.5 leaves
//! the rest to the browser; the sizes are measured from pinned Chromium 147
//! (cases `look-*` of `tests/fidelity/fixtures/ua-defaults-v1`).

use std::collections::HashSet;

use div_dom::{
    BrowserControl, ElementTag, FormControlRole, NodeId, ReplacedContent, ReplacedResourceKind,
};
use div_geometry::Length;
use div_layout::browser_control::{is_list_box, label_line, DROP_DOWN_SPACE};
use div_style::media_query::ColorScheme;
use div_style::{
    AuthoredStyleDeclarations, BorderStyle, ComputedStyle, InvalidationClass, StyleProperty,
};
use div_text::FontDescription;

use crate::{Engine, EngineError, NodeHandle};

/// Whether an author's `property` takes a control's native look away.
fn is_frame_property(property: StyleProperty) -> bool {
    let name = property.metadata().css_name;
    name.starts_with("background")
        || (name.starts_with("border") && !matches!(name, "border-collapse" | "border-spacing"))
}

/// Whether any of `declarations` sets a background or a border.
pub(crate) fn sets_frame(declarations: &AuthoredStyleDeclarations) -> bool {
    declarations
        .contributions()
        .iter()
        .any(|contribution| is_frame_property(contribution.property()))
}

/// The height of a line whose `line-height` is `normal`.
fn normal_line(document: &div_dom::Document, style: &ComputedStyle) -> f32 {
    let normal = style.derive(|style| style.line_height = div_style::LineHeight::Normal);
    label_line(document, &normal).1
}

fn content(width: f32, height: f32) -> ReplacedContent {
    ReplacedContent {
        resource: ReplacedResourceKind::TransparentCanvas,
        intrinsic_width: Some(width),
        intrinsic_height: Some(height),
        intrinsic_ratio: None,
    }
}

impl Engine {
    /// Record in a control's style whether the browser draws its frame.
    pub(crate) fn set_native_frame(
        &self,
        node: NodeId,
        author_frame: bool,
        style: &mut ComputedStyle,
    ) {
        let data = self.document.node(node);
        let native = self.browser_defaults()
            && !author_frame
            && data.form_control.is_some()
            && style.appearance != div_style::Appearance::None
            // An author's shadow counts on a field and a drop-down only.
            && (style.box_shadow.is_empty()
                || !matches!(
                    data.form_control,
                    Some(
                        FormControlRole::TextInput
                            | FormControlRole::TextArea
                            | FormControlRole::DateInput
                            | FormControlRole::Select
                    )
                ));
        let checkable = matches!(
            data.form_control,
            Some(FormControlRole::Checkbox | FormControlRole::Radio)
        ) && style.appearance != div_style::Appearance::None;
        // A drop-down, its options and a native push button that an `input`
        // makes don't take a line height (Chromium 147, measured).
        let fixed_line = self.browser_defaults()
            && match data.form_control {
                Some(FormControlRole::Select) => {
                    style.appearance != div_style::Appearance::None
                        && !is_list_box(&self.document, node)
                }
                Some(FormControlRole::Button) => native && data.tag == div_dom::ElementTag::Input,
                _ => matches!(data.local_name(), Some("option")),
            };
        if style.native_frame != native || checkable || fixed_line {
            style.update_derived(|style| {
                style.native_frame = native;
                if fixed_line {
                    style.line_height = div_style::LineHeight::Normal;
                }
                if checkable && self.browser_defaults() {
                    // Such a control computes to no border and no padding,
                    // whatever its author set.
                    style.border_top_style = BorderStyle::None;
                    style.border_right_style = BorderStyle::None;
                    style.border_bottom_style = BorderStyle::None;
                    style.border_left_style = BorderStyle::None;
                    style.border_top_color = div_style::StyleColor::CurrentColor;
                    style.border_right_color = div_style::StyleColor::CurrentColor;
                    style.border_bottom_color = div_style::StyleColor::CurrentColor;
                    style.border_left_color = div_style::StyleColor::CurrentColor;
                    style.padding_top = Length::zero();
                    style.padding_right = Length::zero();
                    style.padding_bottom = Length::zero();
                    style.padding_left = Length::zero();
                }
            });
        }
    }

    /// Tell the painter which canvas the root element's `color-scheme` wants.
    pub(crate) fn sync_canvas_scheme(&mut self) {
        let root = self
            .document
            .document_element()
            .unwrap_or(self.document.root());
        let scheme = self.document.node(root).style.color_scheme;
        let prefers_dark = self.color_scheme == ColorScheme::Dark;
        let dark = scheme.is_dark(prefers_dark);
        if (self.document.dark_canvas, self.document.prefers_dark) != (dark, prefers_dark) {
            self.document.dark_canvas = dark;
            self.document.prefers_dark = prefers_dark;
            self.mark_dirty(InvalidationClass::Paint);
        }
    }

    /// Bring every control's `BrowserControl` up to date before layout and
    /// paint. Without the browser preset no control has one.
    pub(crate) fn sync_browser_controls(&mut self) -> Result<(), EngineError> {
        let on = self.browser_defaults();
        if !on && !self.rule_set.browser_controls {
            return Ok(());
        }
        self.rule_set.browser_controls = on;
        let mut hovered = HashSet::new();
        for path in self.hover_paths.values() {
            self.collect_with_labeled(path, &mut hovered)?;
        }
        let mut pressed = HashSet::new();
        for active in self.active_chains.values() {
            self.collect_with_labeled(&self.path_to_root(*active)?, &mut pressed)?;
        }
        pressed.extend(self.window_focus.key_pressed);
        let mut changes = Vec::new();
        let mut appearances = Vec::new();
        let mut moving = std::collections::HashMap::new();
        if on {
            let bars: Vec<_> = self.controls.keys().copied().collect();
            for index in bars {
                let handle = self.handle_for_slot(index);
                if let Some(bar) = self.moving_bar(handle)? {
                    moving.insert(index, bar);
                }
            }
        }
        for (&index, control) in &self.controls {
            let Some(node) = self.slots[index as usize].node else {
                continue;
            };
            let handle = self.handle_for_slot(index);
            let wanted = if on {
                let (parts, picker) = self.date_control_parts(handle)?;
                let (label, choices) = self.control_label(handle, node, control.role)?;
                Some(Box::new(BrowserControl {
                    hovered: hovered.contains(&handle),
                    active: pressed.contains(&handle) && self.is_active(handle)?,
                    dark: self
                        .document
                        .node(node)
                        .style
                        .color_scheme
                        .is_dark(self.color_scheme == ColorScheme::Dark),
                    label,
                    choices,
                    parts,
                    picker,
                    moving: moving.get(&index).copied(),
                }))
            } else {
                None
            };
            let data = self.document.node(node);
            // `appearance` decides, but a file field has its button either way.
            let native = on
                && (control.role == FormControlRole::FileInput
                    || data.style.appearance != div_style::Appearance::None);
            if on && data.form_control_native_appearance != native {
                appearances.push((node, native));
            }
            if data.browser_control != wanted {
                changes.push((node, wanted));
            }
        }
        for (node, native) in appearances {
            self.document.node_mut(node).form_control_native_appearance = native;
            self.mark_dirty(InvalidationClass::Intrinsic);
        }
        for (node, wanted) in changes {
            let data = self.document.node_mut(node);
            let texts = |control: &Option<Box<BrowserControl>>| {
                control.as_ref().map(|control| {
                    (
                        control.label.clone(),
                        control.choices.clone(),
                        control.parts.len(),
                    )
                })
            };
            let resized = texts(&data.browser_control) != texts(&wanted);
            data.browser_control = wanted;
            self.mark_dirty(if resized {
                InvalidationClass::Intrinsic
            } else {
                InvalidationClass::Paint
            });
        }
        Ok(())
    }

    /// Add `path` and the controls its labels are for to `into`.
    fn collect_with_labeled(
        &self,
        path: &[NodeHandle],
        into: &mut HashSet<NodeHandle>,
    ) -> Result<(), EngineError> {
        for &handle in path {
            into.insert(handle);
            if self.is_label(handle)? {
                into.extend(self.labeled_control(handle)?);
            }
        }
        Ok(())
    }

    /// A control's own text, and every text it can have.
    fn control_label(
        &self,
        handle: NodeHandle,
        node: NodeId,
        role: FormControlRole,
    ) -> Result<(Option<String>, Vec<String>), EngineError> {
        Ok(match role {
            FormControlRole::Button if self.element_tag(handle)? == ElementTag::Input => {
                // HTML sections 4.10.5.1.18 to 4.10.5.1.21: `value`, or a
                // text of the browser's.
                let label = match self.attribute(handle, "value")? {
                    Some(value) => value,
                    None => match self.attribute(handle, "type")? {
                        Some(kind) if kind.eq_ignore_ascii_case("submit") => "Submit",
                        Some(kind) if kind.eq_ignore_ascii_case("reset") => "Reset",
                        _ => "",
                    },
                };
                (Some(label.replace("\r\n", "\n")), Vec::new())
            }
            FormControlRole::Select if !is_list_box(&self.document, node) => {
                let mut label = String::new();
                let mut choices = Vec::new();
                for option in self.list_of_options(handle)? {
                    let text = match self.attribute(option, "label")? {
                        Some(text) if !text.is_empty() => text.to_owned(),
                        _ => {
                            let text = self.text_content(option)?;
                            // HTML's "strip and collapse ASCII whitespace".
                            text.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
                        }
                    };
                    if self.option_selectedness(option)? {
                        label.clone_from(&text);
                    }
                    // The list indents a group's options by four spaces, for
                    // which the field keeps room.
                    let parent = self.document.node(self.resolve(option)?).parent;
                    let grouped = self.document.node(parent).tag == ElementTag::OptGroup;
                    choices.push(if grouped {
                        format!("\u{a0}\u{a0}\u{a0}\u{a0}{text}")
                    } else {
                        text
                    });
                }
                (Some(label), choices)
            }
            // Its parts give it its width; there is no text of its own.
            FormControlRole::DateInput => (Some(String::new()), Vec::new()),
            FormControlRole::FileInput => (Some("No file chosen".to_owned()), Vec::new()),
            _ => (None, Vec::new()),
        })
    }

    /// The natural size of a control that shows a label.
    pub(crate) fn browser_control_size(&self, node: NodeId) -> Option<ReplacedContent> {
        let data = self.document.node(node);
        let control = data.browser_control.as_ref()?;
        let role = data.form_control?;
        if matches!(role, FormControlRole::Checkbox | FormControlRole::Radio) {
            // Without its native look there is nothing to give it a size.
            let side = if data.form_control_native_appearance {
                self.document.zoomed(13.0)
            } else {
                0.0
            };
            return Some(content(side, side));
        }
        let label = control.label.as_ref()?;
        let style = data.computed_style();
        let font = self
            .document
            .resolve_font(FontDescription::from_computed_style(style));
        let line = label_line(&self.document, style).1;
        let widest = |texts: &mut dyn Iterator<Item = &str>| {
            texts
                .map(|text| {
                    div_text::TextShaper::new()
                        .shape(text, &font, div_text::TextDirection::Ltr)
                        .width()
                })
                .fold(0.0, f32::max)
        };
        let (width, height) = match role {
            FormControlRole::Select => {
                let text = widest(&mut control.choices.iter().map(String::as_str)).ceil();
                if data.form_control_native_appearance {
                    let (before, after, block) = DROP_DOWN_SPACE;
                    (
                        text + self.document.zoomed(before + after),
                        line + self.document.zoomed(2.0 * block),
                    )
                } else {
                    (text, line)
                }
            }
            FormControlRole::DateInput => {
                let handle = self.handle_for_slot(*self.node_slots.get(&node)?);
                let field = self.date_field(handle).ok().flatten()?;
                let picker = self.date_picker(handle)?;
                div_layout::date_control::natural_size(
                    &self.document,
                    node,
                    &field,
                    picker,
                    &font,
                    line,
                )
            }
            // A file field is as wide as 34 digits and as high as its button.
            FormControlRole::FileInput => (
                (font.width("0") * 34.0).ceil(),
                line.max(normal_line(&self.document, style) + self.document.zoomed(6.0)),
            ),
            _ => (
                // Rounded up to the layout grid, so the text always fits.
                (widest(&mut label.split('\n')) * 64.0).ceil() / 64.0,
                line * label.split('\n').count() as f32,
            ),
        };
        Some(content(width, height))
    }
}
