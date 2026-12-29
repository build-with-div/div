//! Element and attribute names and namespaces, as the DOM Standard has them.
//!
//! The capture `tests/fidelity/fixtures/element-names-v1` records these
//! members in Chromium 147, and `tests/element_names_oracle.rs` compares.

use crate::document::Document;
use crate::element::{tag_definition, Element};
use crate::style::Error;
use div_dom::{AttributeNamespace, Namespace};
use div_engine::EngineError;

impl Element {
    /// Create an element in a namespace, as `document.createElementNS` does:
    /// `Element::create_ns(&document, Namespace::Svg, "clipPath")`.
    ///
    /// The name keeps its case and may have a prefix (`svg:clipPath`), which
    /// the [local name](Element::local_name) leaves out. Every SVG element has
    /// the kind [`ElementTag::Svg`](crate::ElementTag::Svg), and any valid
    /// name makes one, as in Chromium. An outer `svg`, one whose parent is not
    /// an SVG element, has a box; no other SVG element has one, and nothing
    /// inside an SVG element does. The outer `svg` paints what is in it.
    /// MathML elements are inline elements that keep their name.
    ///
    /// In the HTML namespace this makes what [`Element::create`] makes for a
    /// lowercase name, and rejects what it rejects. A name with an uppercase
    /// letter is no HTML element's name there, and makes an unknown inline
    /// element: `DIV` is not a `div`.
    ///
    /// Returns [`Error::UnknownTag`] for a name `createElementNS` rejects: one
    /// with a character a name may not have, or with the prefix `xml` or
    /// `xmlns`.
    pub fn create_ns(
        document: &Document,
        namespace: Namespace,
        qualified_name: &str,
    ) -> Result<Self, Error> {
        let (prefix, local_name) = div_dom::element_name_parts(qualified_name)
            .map_err(|_| Error::UnknownTag(qualified_name.to_owned()))?;
        let handle = if namespace == Namespace::Html {
            let (kind, display) = tag_definition(local_name)?;
            document.with_engine_mut(|engine| {
                let handle = if local_name.bytes().any(|byte| byte.is_ascii_uppercase()) {
                    engine.create_native_element(kind)?
                } else if let Some(display) = display {
                    engine.create_native_element_named_with_display_default(
                        kind, local_name, display,
                    )?
                } else {
                    engine.create_native_element_named(kind, local_name)?
                };
                engine.set_qualified_name(handle, prefix, local_name)?;
                Ok::<_, EngineError>(handle)
            })?
        } else {
            document.with_engine_mut(|engine| {
                engine.create_foreign_element(namespace, prefix, local_name)
            })?
        };
        Ok(Self::from_handle(document.clone(), handle))
    }

    /// The element's namespace. The viewport, which stands for the document
    /// as a document listener's current target, has none.
    pub fn namespace(&self) -> Result<Option<Namespace>, Error> {
        self.document
            .with_engine(|engine| engine.namespace(self.handle))?
            .map_err(Into::into)
    }

    /// The URI of the element's namespace, as DOM `Element.namespaceURI`.
    pub fn namespace_uri(&self) -> Result<Option<&'static str>, Error> {
        Ok(self.namespace()?.map(Namespace::uri))
    }

    /// The namespace prefix the element was created with, as DOM
    /// `Element.prefix`: `svg` for `svg:clipPath`.
    pub fn prefix(&self) -> Result<Option<String>, Error> {
        self.document
            .with_engine(|engine| {
                engine
                    .namespace_prefix(self.handle)
                    .map(|prefix| prefix.map(str::to_owned))
            })?
            .map_err(Into::into)
    }

    /// The element's qualified name, as DOM `Element.tagName`: its prefix, if
    /// it has one, and its local name. ASCII letters are uppercase for an
    /// element in the HTML namespace (`DIV`) and as written for any other
    /// (`clipPath`). The viewport has none.
    pub fn tag_name(&self) -> Result<Option<String>, Error> {
        let Some(mut name) = self.local_name()? else {
            return Ok(None);
        };
        if let Some(prefix) = self.prefix()? {
            name = format!("{prefix}:{name}");
        }
        if self.namespace()? == Some(Namespace::Html) {
            name.make_ascii_uppercase();
        }
        Ok(Some(name))
    }

    /// DOM `Node.nodeName`: the [tag name](Self::tag_name), or `#document` for
    /// the viewport, which stands for the document.
    pub fn node_name(&self) -> Result<String, Error> {
        Ok(self.tag_name()?.unwrap_or_else(|| "#document".to_owned()))
    }

    /// The value of the attribute with this namespace and local name, as
    /// `getAttributeNS` gives it. The local name is `href` for `xlink:href`,
    /// and its case counts on every element.
    pub fn get_attribute_ns(
        &self,
        namespace: AttributeNamespace,
        local_name: &str,
    ) -> Result<Option<String>, Error> {
        self.document
            .with_engine(|engine| {
                engine
                    .attribute_ns(self.handle, namespace, local_name)
                    .map(|value| value.map(str::to_owned))
            })?
            .map_err(Into::into)
    }

    /// Set an attribute in a namespace, as `setAttributeNS` does:
    /// `element.set_attribute_ns(AttributeNamespace::XLink, "xlink:href", "#a")`.
    /// The name keeps its case on every element. An attribute that already has
    /// this namespace and local name keeps its place and its prefix.
    ///
    /// Returns [`EngineError::InvalidInput`] for a name `setAttributeNS`
    /// rejects: one with a character a name may not have, or a prefix that
    /// does not go with the namespace.
    pub fn set_attribute_ns(
        &self,
        namespace: AttributeNamespace,
        qualified_name: &str,
        value: &str,
    ) -> Result<(), Error> {
        self.document.refuse_viewport(self.handle)?;
        let details = self.details_open_before(namespace, qualified_name)?;
        self.document.with_engine_mut(|engine| {
            engine.set_attribute_ns(self.handle, namespace, qualified_name, value)
        })?;
        self.follow_attribute_ns(namespace, qualified_name, Some(value), details)?;
        self.document.settle_focus_after_attribute(qualified_name)
    }

    /// Remove the attribute with this namespace and local name, as
    /// `removeAttributeNS` does. Returns whether there was one.
    pub fn remove_attribute_ns(
        &self,
        namespace: AttributeNamespace,
        local_name: &str,
    ) -> Result<bool, Error> {
        let details = self.details_open_before(namespace, local_name)?;
        let removed = self.document.with_engine_mut(|engine| {
            engine.remove_attribute_ns(self.handle, namespace, local_name)
        })?;
        if removed {
            self.follow_attribute_ns(namespace, local_name, None, details)?;
            self.document.settle_focus_after_attribute(local_name)?;
        }
        Ok(removed)
    }

    /// [`Document::details_open_before`] for an attribute with a namespace.
    fn details_open_before(
        &self,
        namespace: AttributeNamespace,
        name: &str,
    ) -> Result<Option<bool>, Error> {
        // A name with an uppercase letter is another attribute here.
        if namespace != AttributeNamespace::None || !matches!(name, "open" | "name") {
            return Ok(None);
        }
        self.document.details_open_before(self.handle, name)
    }

    /// Do what a change to an attribute means for a picture or a `details`.
    /// Without a namespace it is the attribute `set_attribute` writes, except
    /// that a name with an uppercase letter is another attribute here.
    fn follow_attribute_ns(
        &self,
        namespace: AttributeNamespace,
        local_name: &str,
        value: Option<&str>,
        details: Option<bool>,
    ) -> Result<(), Error> {
        if let Some(was_open) = details {
            return self
                .document
                .details_attribute_changed(self.handle, local_name, was_open);
        }
        // The name may be a qualified one.
        if namespace == AttributeNamespace::XLink && local_name.ends_with("href") {
            return self.document.follow_svg_image_link(self.handle);
        }
        if namespace != AttributeNamespace::None
            || local_name.bytes().any(|byte| byte.is_ascii_uppercase())
        {
            return Ok(());
        }
        self.document
            .follow_image_attribute(self.handle, local_name, value)
    }
}
