//! Styles written while the application runs: CSS text, custom properties
//! and blocks (RFC 0014 step 5).

use crate::style::Error;
use crate::Element;
use div_style::{Declaration, Style, StyleProperty};

/// `name: value` as a block of its own: one declaration, or a shorthand's
/// longhands.
fn declaration(name: &str, value: &str) -> Result<Style, Error> {
    let name = name.trim();
    let invalid = |reason: &str| Error::InvalidStyle(format!("`{name}: {value}`: {reason}"));
    if let Some(text) = div_style::text_declaration(name, value.trim()) {
        let (custom, value) = text.map_err(|error| invalid(&error.0))?;
        return Ok(Style::default().with_custom_property(custom, value));
    }
    let longhands = div_style::expand_declaration(name, value.trim())
        .ok_or_else(|| invalid("Div has no such property"))?
        .map_err(|error| invalid(&error))?;
    Ok(longhands
        .into_iter()
        .map(|(property, value)| Declaration { property, value })
        .collect())
}

/// The longhands a property name stands for.
fn longhands(name: &str) -> Result<Vec<StyleProperty>, Error> {
    // Every property takes the CSS-wide keywords.
    Ok(declaration(name, "unset")?
        .declarations()
        .iter()
        .map(|declaration| declaration.property)
        .collect())
}

impl Element {
    /// Set a style property from CSS text: any property or shorthand Div
    /// has, a CSS-wide keyword, a value with `var()`, or a custom property.
    ///
    /// ```
    /// # use div::prelude::*;
    /// # let document = Document::new(200, 200).unwrap();
    /// # let element = Element::create(&document, "div").unwrap();
    /// element.set_style("padding", "8px 16px")?;
    /// element.set_style("color", "var(--accent, #2563eb)")?;
    /// element.set_style("--accent", "tomato")?;
    /// # Ok::<(), Error>(())
    /// ```
    ///
    /// It writes the same declarations as [`Self::set_property`] and
    /// [`Self::apply_style`]: the last write of a property wins, over the
    /// `style` attribute's value too, `!important` or not. Text that
    /// is not a value of the property is an [`Error::InvalidStyle`] and
    /// changes nothing. An empty value removes the property, as in the DOM.
    pub fn set_style(&self, name: &str, value: &str) -> Result<(), Error> {
        if value.is_empty() {
            return self.remove_style(name).map(drop);
        }
        self.apply_style(&declaration(name, value)?)
    }

    /// Remove what [`Self::set_style`], [`Self::set_property`],
    /// [`Self::apply_style`] or the `style` attribute set for a property, a
    /// shorthand or a custom property. Returns whether there was anything.
    pub fn remove_style(&self, name: &str) -> Result<bool, Error> {
        let kept_as_text = name.trim().to_ascii_lowercase();
        if name.trim().starts_with("--") {
            return self.remove_custom_property(name.trim());
        } else if div_style::is_text_declaration(&kept_as_text) {
            return self.remove_custom_property(&kept_as_text);
        }
        let properties = longhands(name)?;
        self.document
            .with_engine_mut(|engine| engine.remove_declarations(self.handle, &properties, &[]))
    }

    /// Set a custom property on this element, as
    /// `element.style.setProperty("--name", value)`. The element and what is
    /// inside it see the value in `var(--name)`. Set a theme's tokens in one
    /// go with [`Self::set_custom_properties`].
    pub fn set_custom_property(&self, name: &str, value: &str) -> Result<(), Error> {
        self.set_custom_properties([(name, value)])
    }

    /// Set several custom properties as one change, which restyles once.
    /// A light and dark switch sets them on
    /// [`Document::document_element`](crate::Document::document_element).
    /// One bad name or value is an error and nothing is set.
    pub fn set_custom_properties<N, V>(
        &self,
        properties: impl IntoIterator<Item = (N, V)>,
    ) -> Result<(), Error>
    where
        N: AsRef<str>,
        V: AsRef<str>,
    {
        let mut style = Style::default();
        for (name, value) in properties {
            let (name, value) = (name.as_ref(), value.as_ref());
            if !name.starts_with("--") {
                return Err(Error::InvalidStyle(format!(
                    "`{name}`: a custom property's name starts with `--`"
                )));
            }
            let block = declaration(name, value)?;
            for custom in block.custom_declarations() {
                style = style.with_custom_property(custom.name().clone(), custom.value().clone());
            }
        }
        self.apply_style(&style)
    }

    /// Remove this element's own value of a custom property; it then
    /// inherits its parent's. Returns whether there was one.
    pub fn remove_custom_property(&self, name: &str) -> Result<bool, Error> {
        self.document
            .with_engine_mut(|engine| engine.remove_custom_property(self.handle, name))
    }

    /// The computed value of a custom property, inherited ones included, as
    /// `getComputedStyle(element).getPropertyValue("--name")`. `None` when
    /// it has none, where the web gives an empty string.
    pub fn custom_property(&self, name: &str) -> Result<Option<String>, Error> {
        Ok(self
            .computed_style()?
            .custom_property(name)
            .map(str::to_owned))
    }

    /// Replace the block `previous` with `next`: what only `previous` has is
    /// removed.
    pub(crate) fn replace_style_block(&self, previous: &Style, next: &Style) -> Result<(), Error> {
        let properties: Vec<_> = previous
            .declarations()
            .iter()
            .map(|declaration| declaration.property)
            .filter(|property| {
                !next
                    .declarations()
                    .iter()
                    .any(|declaration| declaration.property == *property)
            })
            .collect();
        let custom: Vec<_> = previous
            .custom_declarations()
            .iter()
            .map(|declaration| declaration.name().as_str())
            .filter(|name| {
                !next
                    .custom_declarations()
                    .iter()
                    .any(|declaration| declaration.name().as_str() == *name)
            })
            .collect();
        if !properties.is_empty() || !custom.is_empty() {
            self.document.with_engine_mut(|engine| {
                engine.remove_declarations(self.handle, &properties, &custom)
            })?;
        }
        self.apply_style(next)
    }
}
