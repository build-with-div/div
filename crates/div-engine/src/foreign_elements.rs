//! Elements outside the HTML namespace, and namespaced attributes.
//!
//! `createElementNS` and the `...AttributeNS` methods follow the DOM
//! Standard. The capture `tests/fidelity/fixtures/element-names-v1` holds
//! Chromium 147's names, attributes, computed languages and boxes, and
//! `crates/divui/tests/element_names_oracle.rs` compares Div with it.
//!
//! Every SVG element has the one kind [`ElementTag::Svg`]; its local name
//! tells `path` from `clipPath`. Code that treats an SVG element specially
//! asks for the namespace, not the kind: an `svg` made by `createElement` has
//! the kind too, but is an HTML element.

use div_dom::{
    attribute_name_parts, AttributeNamespace, ElementTag, LocalName, NameError, Namespace, NodeId,
};
use div_style::{Display, RendererStyleValue, StyleProperty, StyleValue};

use crate::{Engine, EngineError, NodeHandle};

impl Engine {
    /// Create an element in the SVG or MathML namespace. The local name keeps
    /// its case; the caller has checked it
    /// ([`div_dom::element_name_parts`]). HTML elements have native kinds and
    /// come from [`Engine::create_native_element_named`]; asking for one here
    /// is an error.
    pub fn create_foreign_element(
        &mut self,
        namespace: Namespace,
        prefix: Option<&str>,
        local_name: &str,
    ) -> Result<NodeHandle, EngineError> {
        let (tag, display) = match (namespace, local_name) {
            (Namespace::Html, _) => {
                return Err(EngineError::InvalidInput(
                    "an HTML element needs its native kind",
                ))
            }
            // An outer `svg` keeps the inline-block box of the `Svg` kind.
            (Namespace::Svg, "svg") => (ElementTag::Svg, Display::InlineBlock),
            (Namespace::Svg, "text" | "foreignObject") => (ElementTag::Svg, Display::Block),
            (Namespace::Svg, _) => (ElementTag::Svg, Display::Inline),
            (Namespace::MathMl, _) => (ElementTag::Span, Display::Inline),
        };
        let handle = self.create_native_element_with_display_default(tag, display)?;
        self.set_qualified_name(handle, prefix, local_name)?;
        let node = self.resolve(handle)?;
        self.document.node_mut(node).namespace = namespace;
        self.document.node_mut(node).is_svg_foreign_object =
            namespace == Namespace::Svg && local_name == "foreignObject";
        if namespace == Namespace::Svg {
            self.initialize_svg_element(handle, local_name, display)?;
        }
        Ok(handle)
    }

    /// Give an element just created its namespace prefix and its local name
    /// as written, as `createElementNS` does.
    #[doc(hidden)]
    pub fn set_qualified_name(
        &mut self,
        handle: NodeHandle,
        prefix: Option<&str>,
        local_name: &str,
    ) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        let data = self.document.node_mut(node);
        data.prefix = prefix.map(LocalName::new);
        data.created_name =
            (data.tag.default_local_name() != Some(local_name)).then(|| LocalName::new(local_name));
        Ok(())
    }

    /// An authored element's namespace. Text, the viewport root and generated
    /// pseudo-elements have none.
    pub fn namespace(&self, handle: NodeHandle) -> Result<Option<Namespace>, EngineError> {
        let data = self.document.node(self.resolve(handle)?);
        Ok(self.local_name(handle)?.map(|_| data.namespace))
    }

    /// The namespace prefix an element was created with, as DOM
    /// `Element.prefix` reports it.
    pub fn namespace_prefix(&self, handle: NodeHandle) -> Result<Option<&str>, EngineError> {
        let data = self.document.node(self.resolve(handle)?);
        Ok(data.prefix.as_ref().map(LocalName::as_str))
    }

    /// The value of the attribute with this namespace and local name, as
    /// `getAttributeNS` gives it. The local name's case counts on every
    /// element.
    pub fn attribute_ns(
        &self,
        handle: NodeHandle,
        namespace: AttributeNamespace,
        local_name: &str,
    ) -> Result<Option<&str>, EngineError> {
        let data = self.document.node(self.resolve(handle)?);
        Ok(data
            .attributes
            .get_ns(namespace, local_name)
            .map(String::as_str))
    }

    /// Set an attribute in a namespace, as `setAttributeNS` does. The name
    /// may have a prefix, as in `xlink:href`, and keeps its case on every
    /// element. An attribute that exists keeps its place and its prefix.
    pub fn set_attribute_ns(
        &mut self,
        handle: NodeHandle,
        namespace: AttributeNamespace,
        qualified_name: &str,
        value: impl Into<String>,
    ) -> Result<(), EngineError> {
        let (prefix, local_name) =
            attribute_name_parts(namespace, qualified_name).map_err(|error| {
                EngineError::InvalidInput(match error {
                    NameError::InvalidCharacter => "the attribute name is not valid",
                    NameError::Namespace => "the attribute's prefix does not fit its namespace",
                })
            })?;
        self.store_attribute(handle, namespace, prefix, local_name, value.into())
    }

    /// Remove the attribute with this namespace and local name, as
    /// `removeAttributeNS` does. Returns whether there was one.
    pub fn remove_attribute_ns(
        &mut self,
        handle: NodeHandle,
        namespace: AttributeNamespace,
        local_name: &str,
    ) -> Result<bool, EngineError> {
        self.erase_attribute(handle, namespace, local_name)
    }

    /// What follows from a change to an attribute that has a namespace. No
    /// selector Div parses names one, and only `xml:lang` has an effect.
    pub(crate) fn namespaced_attribute_changed(
        &mut self,
        handle: NodeHandle,
        namespace: AttributeNamespace,
        local_name: &str,
    ) -> Result<(), EngineError> {
        if namespace == AttributeNamespace::Xml && local_name == "lang" {
            self.sync_language(handle)?;
        }
        if namespace == AttributeNamespace::XLink {
            // `xlink:href` names what an SVG element paints with.
            self.mark_dirty(crate::InvalidationClass::Paint);
        }
        Ok(())
    }

    /// Set the element's language from its attributes: `xml:lang` in the XML
    /// namespace, else `lang`. MathML elements take none from either.
    pub(crate) fn sync_language(&mut self, handle: NodeHandle) -> Result<(), EngineError> {
        let data = self.document.node(self.resolve(handle)?);
        if data.namespace == Namespace::MathMl {
            return Ok(());
        }
        let language = data
            .attributes
            .get_ns(AttributeNamespace::Xml, "lang")
            .map(String::as_str)
            .or_else(|| data.plain_attribute("lang"))
            .map(str::to_owned);
        self.set_property(
            handle,
            StyleProperty::Locale,
            StyleValue::Renderer(RendererStyleValue::Locale(language)),
        )
    }

    /// Whether a node is, or is inside, HTML or MathML content of an SVG
    /// element other than a rendered `foreignObject`. Such content has no box,
    /// so it takes no focus and is not in the accessibility tree. SVG's own elements are not counted: they are
    /// rendered without a CSS box.
    pub(crate) fn is_unboxed_svg_content(&self, node: NodeId) -> bool {
        let mut other_content = false;
        let mut current = node;
        while !current.is_none() {
            let data = self.document.node(current);
            if data.namespace == Namespace::Svg {
                if other_content && !self.has_svg_html_box(current) {
                    return true;
                }
                other_content = false;
            } else if data.local_name().is_some() {
                other_content = true;
            }
            current = data.parent;
        }
        false
    }

    /// Take the content that SVG gives no CSS box out of layout, and return
    /// what [`Engine::restore_unboxed_svg_content`] needs to put it back.
    ///
    /// An SVG element has no box unless it is an outer `svg`. That one is a
    /// replaced box, so layout does not look at what is in it, and paint reads
    /// the SVG elements' own styles there. As with a closed `details`, the
    /// computed style is restored after layout and paint. `svg` nodes without
    /// the SVG namespace, which static pages build, keep their children's
    /// boxes.
    pub(crate) fn hide_unboxed_svg_content(&mut self) -> Vec<(NodeId, Display)> {
        let mut unboxed = Vec::new();
        let mut html = Vec::new();
        for node in self.slots.iter().filter_map(|slot| slot.node) {
            let data = self.document.node(node);
            if data.namespace != Namespace::Svg || data.parent.is_none() {
                continue;
            }
            let parent = self.document.node(data.parent);
            if data.local_name() == Some("foreignObject") && parent.namespace == Namespace::Svg {
                html.push(node);
            }
            if data.local_name() != Some("svg") && parent.namespace != Namespace::Svg {
                unboxed.push(node);
            }
        }
        self.set_svg_html_nodes(html);
        let mut hidden = Vec::new();
        for node in unboxed {
            let display = self.document.node(node).style.display;
            if display != Display::None {
                hidden.push((node, display));
                self.document
                    .update_resolved_style(node, |style| style.display = Display::None);
            }
        }
        hidden
    }

    /// Undo [`Engine::hide_unboxed_svg_content`].
    pub(crate) fn restore_unboxed_svg_content(&mut self, hidden: Vec<(NodeId, Display)>) {
        for (node, display) in hidden {
            self.document
                .update_resolved_style(node, |style| style.display = display);
        }
    }
}
