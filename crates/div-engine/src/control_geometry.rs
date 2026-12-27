//! Intrinsic geometry owned by native text controls.
//!
//! Font metrics and attributes supply natural dimensions before flex, grid,
//! positioning, hit testing and painting share the retained layout. Explicit
//! resource/renderer metadata keeps its own dimensions.

use crate::{Engine, EngineError, NodeHandle};
use div_dom::{ElementTag, FormControlRole, NodeId, ReplacedContent, ReplacedResourceKind};
use div_geometry::LayoutUnit;
use div_style::{
    CanonicalStyleField, ComputedStyle, Display, FontFamily, InvalidationClass, LineHeight,
    Overflow, RendererStyleValue, ScrollbarWidth, StyleProperty, StyleValue,
};
use div_text::{Font, FontDescription};

impl Engine {
    /// Request the existing native intrinsic kernel with an owned standard
    /// scrollbar-width operand from a static capture adapter. This never
    /// replaces explicit renderer/resource geometry or reenables its ownership.
    #[doc(hidden)]
    pub fn request_native_control_geometry(
        &mut self,
        handle: NodeHandle,
        expected_role: FormControlRole,
        scrollbar_width: ScrollbarWidth,
    ) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        let control = self
            .controls
            .get(&handle.index)
            .ok_or(EngineError::NotAControl)?;
        if !matches!(
            expected_role,
            FormControlRole::TextInput | FormControlRole::TextArea
        ) || self.document.node(node).form_control != Some(expected_role)
            || control.role != expected_role
            || !control.native_intrinsic_sizing
        {
            return Err(EngineError::InvalidInput(
                "native geometry requires an owned text-control role",
            ));
        }
        if control.intrinsic_capture_scrollbar_width == Some(scrollbar_width) {
            return Ok(());
        }
        self.controls
            .get_mut(&handle.index)
            .unwrap()
            .intrinsic_capture_scrollbar_width = Some(scrollbar_width);
        self.mark_dirty(div_style::InvalidationClass::Intrinsic);
        Ok(())
    }

    /// Metadata reads the standard source independently of pseudo-hidden
    /// painting. Canonical mutation/removal and effects retain their shared
    /// publication order; no animated computed snapshot becomes the baseline.
    fn intrinsic_scrollbar_width(&self, node: NodeId) -> ScrollbarWidth {
        let data = self.document.node(node);
        let Some(index) = self.node_slots.get(&node).copied() else {
            return data.style.scrollbar_width;
        };
        let Some(source) = self
            .controls
            .get(&index)
            .and_then(|state| state.intrinsic_capture_scrollbar_width)
        else {
            return data.style.scrollbar_width;
        };
        let slot = &self.slots[index as usize];
        let mut style = data.computed_style().clone();
        style.update_derived(|fields| fields.scrollbar_width = source);
        let viewport = self.css_viewport();
        let cascaded = self
            .cascaded_declarations(index)
            .map(|cascaded| cascaded.declarations.into_owned())
            .unwrap_or_else(|_| slot.authored.clone());
        for contribution in cascaded.contributions() {
            // A value with `var()` or a CSS-wide keyword is typed only by the
            // full cascade, which this scrollbar probe does not run.
            if contribution
                .fields()
                .contains(CanonicalStyleField::ScrollbarWidth)
                && !matches!(
                    contribution.value(),
                    div_style::StyleValue::Wide(_) | div_style::StyleValue::Unparsed(_)
                )
            {
                contribution
                    .project_resolved(&mut style, contribution.value(), viewport)
                    .expect("validated scrollbar-width contribution");
            }
        }
        let parent = if data.parent.is_none() {
            ComputedStyle::initial()
        } else {
            self.document.node(data.parent).computed_style().clone()
        };
        let root_font = self.root_font_size();
        for (property, value) in
            self.animation_values_for_node(index, &style, &parent, root_font, viewport, false)
        {
            if property == StyleProperty::ScrollbarWidth {
                div_style::apply_to_computed(&mut style, property, &value, viewport)
                    .expect("validated scrollbar-width effect");
            }
        }
        style.scrollbar_width
    }

    pub(crate) fn commit_intrinsic_capture_width(&mut self, index: u32, value: &StyleValue) {
        if let StyleValue::Renderer(RendererStyleValue::ScrollbarWidth(width)) = value {
            if let Some(control) = self.controls.get_mut(&index) {
                if control.intrinsic_capture_scrollbar_width.is_some() {
                    control.intrinsic_capture_scrollbar_width = Some(*width);
                }
            }
        }
    }

    pub(crate) fn intrinsic_capture_width_matches(&self, index: u32, value: &StyleValue) -> bool {
        match value {
            StyleValue::Renderer(RendererStyleValue::ScrollbarWidth(width)) => self
                .controls
                .get(&index)
                .and_then(|control| control.intrinsic_capture_scrollbar_width)
                .is_none_or(|source| source == *width),
            _ => true,
        }
    }

    pub(crate) fn control_attribute_changes_geometry(&self, node: NodeId, name: &str) -> bool {
        let data = self.document.node(node);
        // The text a control shows is laid out with the page, as after
        // `set_control_value`.
        if data.form_control.is_some() && matches!(name, "value" | "placeholder") {
            return true;
        }
        match data.tag {
            ElementTag::Input => matches!(name, "size" | "type"),
            ElementTag::TextArea => matches!(name, "rows" | "cols" | "wrap"),
            _ => false,
        }
    }

    /// Whether `node` is an `<input type="hidden">`, which has no box.
    fn is_hidden_input(&self, node: NodeId) -> bool {
        self.document.node(node).tag == ElementTag::Input
            && self
                .document
                .attribute(node, "type")
                .is_some_and(|kind| kind.eq_ignore_ascii_case("hidden"))
    }

    /// The box of an `input` can come or go with its `type`.
    pub(crate) fn input_type_changed(&mut self, node: NodeId) -> Result<(), EngineError> {
        if self.document.node(node).tag != ElementTag::Input
            || self.is_hidden_input(node)
                == (self.document.node(node).style.display == Display::None)
        {
            return Ok(());
        }
        self.publish_native_cascade(node)?;
        self.mark_dirty(InvalidationClass::Subtree);
        Ok(())
    }

    pub(crate) fn adjust_native_control_style(
        &self,
        index: u32,
        node: NodeId,
        style: &mut ComputedStyle,
    ) {
        if self.is_hidden_input(node) {
            // HTML Standard, 15.3.1 "Hidden elements": `display: none
            // !important`, with every style preset.
            if style.display != Display::None {
                style.update_derived(|style| {
                    style.display = Display::None;
                    style.original_display = None;
                });
            }
            return;
        }
        if self.document.node(node).tag != ElementTag::TextArea
            || !self
                .controls
                .get(&index)
                .is_some_and(|state| state.native_intrinsic_sizing)
        {
            return;
        }
        style.update_derived(|style| {
            // Blink's text-area style adjustment treats visible overflow as
            // auto, including after an author reset. Contents has no box.
            if style.overflow_x == Overflow::Visible {
                style.overflow_x = Overflow::Auto;
            }
            if style.overflow_y == Overflow::Visible {
                style.overflow_y = Overflow::Auto;
            }
            if style.display == Display::Contents {
                style.display = Display::None;
            }
        });
    }

    pub(crate) fn refresh_native_control_geometry(&mut self) {
        let nodes: Vec<_> = self
            .controls
            .iter()
            .filter_map(|(index, state)| {
                let node = self.slots[*index as usize].node?;
                let sized = state.native_intrinsic_sizing
                    || self.document.node(node).browser_control.is_some();
                sized.then_some((*index, node))
            })
            .collect();
        for (index, node) in nodes {
            let data = self.document.node(node);
            // Content without a box, such as that of a closed `details`, is
            // hidden for this update in the used style only.
            let hidden = data.style.display == Display::None;
            let mut style = data.computed_style().clone();
            self.adjust_native_control_style(index, node, &mut style);
            self.document.install_computed_style(node, style);
            if hidden {
                self.document
                    .update_resolved_style(node, |style| style.display = Display::None);
            }
            let metadata = self.native_control_metadata(node);
            self.release_overwritten_canvas_slot(node, metadata);
            self.document.set_used_replaced_content(node, metadata);
        }
    }

    fn native_control_metadata(&self, node: NodeId) -> Option<ReplacedContent> {
        if let Some(content) = self.browser_control_size(node) {
            return Some(content);
        }
        let data = self.document.node(node);
        let role = data.form_control?;
        if !matches!(role, FormControlRole::TextInput | FormControlRole::TextArea) {
            return None;
        }
        let style = &data.style;
        let font = self
            .document
            .resolve_font(FontDescription::from_computed_style(style));
        let (average, maximum) = character_widths(&font);
        let metrics = font.font_metrics().copied().unwrap_or_default();
        let normal = div_text::used_line_height(&metrics, &LineHeight::Normal, style.font_size);
        let mut line = div_text::used_line_height(&metrics, &style.line_height, style.font_size);
        let thickness = div_layout::scrollbar_thickness(
            self.intrinsic_scrollbar_width(node),
            self.document.zoom(),
        )
        .to_f32();
        let horizontal = style.writing_mode.is_horizontal();
        let (inline, block) = if role == FormControlRole::TextInput {
            // The anonymous single-line editor cannot be shorter than normal.
            // A tall fixed or percentage block size also uses normal leading.
            let height = if horizontal {
                &style.height
            } else {
                &style.width
            };
            if style.font_size >= line.trunc()
                || (height.is_percent() || (height.is_calculated() && height.value() != 0.0))
                || (height.is_fixed() && height.value() > line.trunc())
            {
                line = normal;
            }
            let count = positive_attribute(self.document.attribute(node, "size"), 20);
            (
                ((average * count as f32) + (maximum - average).max(0.0)).ceil(),
                line,
            )
        } else {
            let cols = positive_attribute(self.document.attribute(node, "cols"), 20);
            let rows = positive_attribute(self.document.attribute(node, "rows"), 2);
            let (overflow_inline, overflow_block) = if horizontal {
                (style.overflow_x, style.overflow_y)
            } else {
                (style.overflow_y, style.overflow_x)
            };
            let inline_bar = if matches!(overflow_block, Overflow::Auto | Overflow::Scroll) {
                thickness
            } else {
                0.0
            };
            let block_bar = if overflow_inline == Overflow::Scroll {
                thickness
            } else {
                0.0
            };
            let line = LayoutUnit::from_f32(line).to_f32();
            (
                (average * cols as f32).ceil() + inline_bar,
                line * rows as f32 + block_bar,
            )
        };
        let (inline, block) = if style.field_sizing == div_style::FieldSizing::Content {
            let (width, height) =
                div_layout::field_content_size::measure(&self.document, node, style, role, None);
            if role == FormControlRole::TextInput {
                (width.to_f32(), LayoutUnit::from_f32(line).to_f32())
            } else {
                (width.to_f32(), height.to_f32())
            }
        } else {
            (inline, block)
        };
        let (width, height) = if horizontal {
            (inline, block)
        } else {
            (block, inline)
        };
        Some(ReplacedContent {
            resource: ReplacedResourceKind::TransparentCanvas,
            intrinsic_width: Some(width),
            intrinsic_height: Some(height),
            intrinsic_ratio: None,
        })
    }
}

// HTML positive integer attributes accept an optional leading plus and stop at
// the first non-digit. Zero, negative and overflowing values use the default.
fn positive_attribute(value: Option<&str>, default: u32) -> u32 {
    let Some(value) = value else {
        return default;
    };
    let value = value.trim_start_matches([' ', '\t', '\n', '\r', '\x0c']);
    let value = value.strip_prefix('+').unwrap_or(value);
    let mut parsed = 0_u32;
    let mut digits = false;
    for byte in value.bytes().take_while(u8::is_ascii_digit) {
        digits = true;
        let Some(next) = parsed
            .checked_mul(10)
            .and_then(|n| n.checked_add((byte - b'0') as u32))
        else {
            return default;
        };
        parsed = next;
    }
    if !digits || parsed == 0 || parsed > i32::MAX as u32 {
        default
    } else {
        parsed
    }
}

// Linux Blink uses the primary face's OS/2 average and rounded outline extent,
// falling back to x/zero advances for missing or historically invalid metrics.
fn character_widths(font: &Font) -> (f32, f32) {
    let Some(primary) = font.primary_font() else {
        return (font.size() * 0.5, 0.0);
    };
    let (_, metrics) = primary.sk_font().metrics();
    let average = if metrics.avg_char_width != 0.0 {
        metrics.avg_char_width
    } else if primary.sk_font().unichar_to_glyph('x' as i32) != 0 {
        font.width("x")
    } else {
        primary.metrics().x_height
    };
    let zero = primary.metrics().zero_width;
    let family = font
        .description()
        .family
        .families
        .first()
        .map(|family| match family {
            FontFamily::Named(name) => name.as_str(),
            FontFamily::Generic(_) => "generic",
        })
        .unwrap_or("");
    let valid = !family.is_empty()
        && !(zero > 0.0 && average > zero * 1.7)
        && !INVALID_AVERAGE_FAMILIES.contains(&family);
    if valid {
        (
            average.max(average.round()),
            (metrics.x_max - metrics.x_min).round(),
        )
    } else {
        (font.width("0"), 0.0)
    }
}

const INVALID_AVERAGE_FAMILIES: &[&str] = &[
    "American Typewriter",
    "Arial Hebrew",
    "Chalkboard",
    "Cochin",
    "Corsiva Hebrew",
    "Courier",
    "Euphemia UCAS",
    "Geneva",
    "Gill Sans",
    "Hei",
    "Helvetica",
    "Hoefler Text",
    "InaiMathi",
    "Kai",
    "Lucida Grande",
    "Marker Felt",
    "Monaco",
    "Mshtakan",
    "New Peninim MT",
    "Osaka",
    "Raanana",
    "STHeiti",
    "Symbol",
    "Times",
    "Apple Braille",
    "Apple LiGothic",
    "Apple LiSung",
    "Apple Symbols",
    "AppleGothic",
    "AppleMyungjo",
    "#GungSeo",
    "#HeadLineA",
    "#PCMyungjo",
    "#PilGi",
];
