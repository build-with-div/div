//! Intrinsic geometry owned by native text controls.
//!
//! Font metrics and attributes supply natural dimensions before flex, grid,
//! positioning, hit testing and painting share the retained layout. Explicit
//! resource/renderer metadata keeps its own dimensions.

mod text_area_style;
mod text_control_natural_size;

use crate::{Engine, EngineError, NodeHandle};
use div_dom::{ElementTag, FormControlRole, NodeId, ReplacedContent, ReplacedResourceKind};
use div_style::{
    CanonicalStyleField, ComputedStyle, Display, InvalidationClass, Overflow, RendererStyleValue,
    ScrollbarWidth, StyleProperty, StyleValue,
};
use div_text::FontDescription;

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
            .unwrap_or_else(|_| slot.authored.editable());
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
        text_area_style::adjust_text_area_style(style);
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
        let field_content = (style.field_sizing == div_style::FieldSizing::Content).then(|| {
            div_layout::field_content_size::measure(&self.document, node, style, role, None)
        });
        let (width, height) = text_control_natural_size::natural_size(
            &text_control_natural_size::NaturalSizeInputs {
                role,
                style,
                font: &font,
                size: self.document.attribute(node, "size"),
                cols: self.document.attribute(node, "cols"),
                rows: self.document.attribute(node, "rows"),
                scrollbar_look: self.document.scroll_bar_look(),
                scrollbar_width: self.intrinsic_scrollbar_width(node),
                zoom: self.document.zoom(),
                field_content,
            },
        );
        Some(ReplacedContent {
            resource: ReplacedResourceKind::TransparentCanvas,
            intrinsic_width: Some(width),
            intrinsic_height: Some(height),
            intrinsic_ratio: None,
        })
    }
}
