//! Style sheets for the rule cascade (CSS Cascade 5).
//!
//! A [`StyleSheet`] holds [`StyleRule`]s for one cascade origin. A rule pairs
//! a selector list with its normal and `!important` declarations, and may
//! belong to a named cascade layer. The engine adopts sheets and orders the
//! declarations that match an element as CSS Cascade 5 orders them: origin
//! and importance, then layer, then specificity, then order of appearance.

#[doc(hidden)]
pub mod font_files;
pub mod page_rule;

use crate::container_query::ContainerQuery;
use crate::media_query::MediaQueryListData;
use crate::selector::{Selector, StyleScope};
use crate::Style;

/// The origin of a style sheet. Div has no user origin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CascadeOrigin {
    /// The engine's own defaults, such as the user-agent stylesheet.
    UserAgent,
    /// The application's styles.
    Author,
}

/// A class name that a `stylesheet!` sheet uses, as a typed constant.
///
/// `stylesheet!` makes one for each class its selectors name, under
/// `<sheet>::classes`, so a misspelt class is a compile error rather than
/// a rule that never matches. It reads as the class name: `ClassId` derefs
/// to `str`, so `element.add_class(&sheet::classes::card)` works.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClassId(&'static str);

impl ClassId {
    /// For `stylesheet!` only: the name must be one the sheet uses.
    #[doc(hidden)]
    pub const fn __from_sheet(name: &'static str) -> Self {
        Self(name)
    }

    /// The class name, as the sheet writes it.
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl std::ops::Deref for ClassId {
    type Target = str;

    fn deref(&self) -> &str {
        self.0
    }
}

impl AsRef<str> for ClassId {
    fn as_ref(&self) -> &str {
        self.0
    }
}

impl std::fmt::Display for ClassId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0)
    }
}

/// One style rule: a selector list and the declarations it applies.
#[derive(Debug, Clone, PartialEq)]
pub struct StyleRule {
    selectors: Vec<Selector>,
    declarations: Style,
    important: Style,
    layer: Option<String>,
    media: Vec<MediaQueryListData>,
    containers: Vec<ContainerQuery>,
    scopes: Vec<StyleScope>,
    starting_style: bool,
}

impl StyleRule {
    /// A rule applying `declarations` to the elements `selectors` match.
    pub fn new(selectors: Vec<Selector>, declarations: Style) -> Self {
        Self {
            selectors,
            declarations,
            important: Style::default(),
            layer: None,
            media: Vec::new(),
            containers: Vec::new(),
            scopes: Vec::new(),
            starting_style: false,
        }
    }

    /// The rule's `!important` declarations.
    pub fn with_important(mut self, important: Style) -> Self {
        self.important = important;
        self
    }

    /// Put the rule in the named cascade layer. Layers are ordered by their
    /// first appearance among the adopted sheets of the same origin. Rules
    /// outside every layer rank above all layered rules, and below them for
    /// `!important`. A dotted name is a sublayer's: `a.b` is the layer `b`
    /// in the layer `a`.
    pub fn in_layer(mut self, layer: impl Into<String>) -> Self {
        self.layer = Some(layer.into());
        self
    }

    /// Apply the rule only while `media` matches, as `@media` does. Each
    /// call adds a list, as nested `@media` rules do: the rule applies while
    /// every list matches.
    pub fn with_media(mut self, media: MediaQueryListData) -> Self {
        self.media.push(media);
        self
    }

    /// Apply the rule only while `query` matches, as `@container` does. Each
    /// call adds a condition, and each finds its own container.
    pub fn with_container(mut self, query: ContainerQuery) -> Self {
        self.containers.push(query);
        self
    }

    /// Apply the rule only inside `scope`, as `@scope` does. Each call adds a
    /// scope in the one before it, and `:scope` in the rule's selectors is a
    /// root of the last one.
    pub fn with_scope(mut self, scope: StyleScope) -> Self {
        self.scopes.push(scope);
        self
    }

    /// Apply the rule only to the style an element's first transitions start
    /// from, as `@starting-style` does.
    pub fn as_starting_style(mut self) -> Self {
        self.starting_style = true;
        self
    }

    /// Whether the rule is a `@starting-style` one.
    pub fn is_starting_style(&self) -> bool {
        self.starting_style
    }

    pub fn selectors(&self) -> &[Selector] {
        &self.selectors
    }

    pub fn declarations(&self) -> &Style {
        &self.declarations
    }

    pub fn important(&self) -> &Style {
        &self.important
    }

    pub fn layer(&self) -> Option<&str> {
        self.layer.as_deref()
    }

    /// The media query lists the rule applies under, outermost first.
    pub fn media(&self) -> &[MediaQueryListData] {
        &self.media
    }

    /// The container conditions the rule applies under, outermost first.
    pub fn containers(&self) -> &[ContainerQuery] {
        &self.containers
    }

    /// The scopes the rule is in, outermost first.
    pub fn scopes(&self) -> &[StyleScope] {
        &self.scopes
    }
}

/// An ordered list of rules from one origin.
#[derive(Debug, Clone, PartialEq)]
pub struct StyleSheet {
    origin: CascadeOrigin,
    layers: Vec<String>,
    /// The places that declare a layer, as an index into `layers` and the
    /// media queries around it. One whose queries don't match does not count
    /// for the order.
    layer_order: Vec<(usize, Vec<MediaQueryListData>)>,
    rules: Vec<StyleRule>,
    keyframes: Vec<LayeredKeyframes>,
    font_faces: Vec<LayeredFontFace>,
    properties: Vec<LayeredProperty>,
    counter_styles: Vec<LayeredCounterStyle>,
    pages: Vec<LayeredPage>,
}

/// An `@property` rule of a sheet, with the layer and media queries it is in.
#[derive(Debug, Clone, PartialEq)]
pub struct LayeredProperty {
    pub rule: crate::registered_property::PropertyRegistration,
    pub layer: Option<String>,
    pub media: Vec<MediaQueryListData>,
}

/// An `@counter-style` rule of a sheet, with the layer and media queries it is
/// in.
#[derive(Debug, Clone, PartialEq)]
pub struct LayeredCounterStyle {
    pub rule: crate::counter_names::styles::CounterStyleRule,
    pub layer: Option<String>,
    pub media: Vec<MediaQueryListData>,
}

/// An `@page` rule of a sheet, with the layer and media queries it is in.
#[derive(Debug, Clone, PartialEq)]
pub struct LayeredPage {
    pub rule: page_rule::PageRule,
    pub layer: Option<String>,
    pub media: Vec<MediaQueryListData>,
}

/// An `@font-face` rule of a sheet, with the layer and media queries it is in.
#[derive(Debug, Clone, PartialEq)]
pub struct LayeredFontFace {
    pub rule: crate::font_face_rule::FontFaceRule,
    pub layer: Option<String>,
    pub media: Vec<MediaQueryListData>,
}

/// An `@keyframes` rule of a sheet, with the layer and media queries it is in.
#[derive(Debug, Clone, PartialEq)]
pub struct LayeredKeyframes {
    pub rule: crate::KeyframesRule,
    pub layer: Option<String>,
    pub media: Vec<MediaQueryListData>,
}

impl StyleSheet {
    pub fn new(origin: CascadeOrigin) -> Self {
        Self {
            origin,
            layers: Vec::new(),
            layer_order: Vec::new(),
            rules: Vec::new(),
            keyframes: Vec::new(),
            font_faces: Vec::new(),
            properties: Vec::new(),
            counter_styles: Vec::new(),
            pages: Vec::new(),
        }
    }

    /// Append an `@keyframes` rule. Of the rules with one name, the last in
    /// cascade order is used.
    pub fn push_keyframes(&mut self, rule: crate::KeyframesRule) {
        self.push_layered_keyframes(LayeredKeyframes {
            rule,
            layer: None,
            media: Vec::new(),
        });
    }

    /// Append an `@keyframes` rule inside `@layer` or `@media`.
    pub fn push_layered_keyframes(&mut self, keyframes: LayeredKeyframes) {
        if let Some(layer) = &keyframes.layer {
            self.declare_layers_in([layer.clone()], &keyframes.media);
        }
        self.keyframes.push(keyframes);
    }

    /// The sheet's `@keyframes` rules, in order.
    pub fn keyframes(&self) -> &[LayeredKeyframes] {
        &self.keyframes
    }

    /// Append an `@font-face` rule. Adopting the sheet makes its font
    /// available. Of the rules for the same characters of one family, weight,
    /// width and style, the last in cascade order is used.
    pub fn push_font_face(&mut self, rule: crate::font_face_rule::FontFaceRule) {
        self.push_layered_font_face(LayeredFontFace {
            rule,
            layer: None,
            media: Vec::new(),
        });
    }

    /// Append an `@font-face` rule inside `@layer` or `@media`.
    pub fn push_layered_font_face(&mut self, font_face: LayeredFontFace) {
        if let Some(layer) = &font_face.layer {
            self.declare_layers_in([layer.clone()], &font_face.media);
        }
        self.font_faces.push(font_face);
    }

    /// The sheet's `@font-face` rules, in order.
    pub fn font_faces(&self) -> &[LayeredFontFace] {
        &self.font_faces
    }

    /// Declare layers in order without adding rules, as `@layer a, b;` does.
    pub fn declare_layers<I, S>(&mut self, names: I)
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.declare_layers_in(names, &[]);
    }

    /// Declare layers inside `@media`: they count for the order of layers
    /// only while every list of `media` matches.
    pub fn declare_layers_in<I, S>(&mut self, names: I, media: &[MediaQueryListData])
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        for name in names {
            let name = name.into();
            let index = match self.layers.iter().position(|layer| *layer == name) {
                Some(index) => index,
                None => {
                    self.layers.push(name);
                    self.layers.len() - 1
                }
            };
            let known = self
                .layer_order
                .iter()
                .any(|(layer, under)| *layer == index && (under.is_empty() || under == media));
            if !known {
                self.layer_order.push((index, media.to_vec()));
            }
        }
    }

    /// The places that declare a layer, in order: an index into
    /// [`StyleSheet::layers`] and the media queries around it.
    #[doc(hidden)]
    pub fn layer_order(&self) -> &[(usize, Vec<MediaQueryListData>)] {
        &self.layer_order
    }

    /// Append an `@property` rule. Of the rules for one name, the last in
    /// cascade order is used.
    pub fn push_property(&mut self, property: LayeredProperty) {
        if let Some(layer) = &property.layer {
            self.declare_layers_in([layer.clone()], &property.media);
        }
        self.properties.push(property);
    }

    /// Append an `@counter-style` rule. Of the rules for one name, the last in
    /// cascade order is used.
    pub fn push_counter_style(&mut self, counter_style: LayeredCounterStyle) {
        if let Some(layer) = &counter_style.layer {
            self.declare_layers_in([layer.clone()], &counter_style.media);
        }
        self.counter_styles.push(counter_style);
    }

    /// The sheet's `@counter-style` rules, in order.
    pub fn counter_styles(&self) -> &[LayeredCounterStyle] {
        &self.counter_styles
    }

    /// Append an `@page` rule, which applies when the document is printed.
    pub fn push_page(&mut self, page: LayeredPage) {
        if let Some(layer) = &page.layer {
            self.declare_layers_in([layer.clone()], &page.media);
        }
        self.pages.push(page);
    }

    /// The sheet's `@page` rules, in order.
    pub fn pages(&self) -> &[LayeredPage] {
        &self.pages
    }

    /// The sheet's `@property` rules, in order.
    pub fn properties(&self) -> &[LayeredProperty] {
        &self.properties
    }

    /// Append a rule. Its layer, if new, is declared at this point.
    pub fn push(&mut self, rule: StyleRule) {
        if let Some(layer) = rule.layer() {
            self.declare_layers_in([layer.to_owned()], rule.media());
        }
        self.rules.push(rule);
    }

    pub fn with_rule(mut self, rule: StyleRule) -> Self {
        self.push(rule);
        self
    }

    pub fn origin(&self) -> CascadeOrigin {
        self.origin
    }

    /// The sheet's layers, in order of first appearance.
    pub fn layers(&self) -> &[String] {
        &self.layers
    }

    pub fn rules(&self) -> &[StyleRule] {
        &self.rules
    }
}
