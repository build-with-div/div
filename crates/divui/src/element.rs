//! Generation-checked element handles for the native retained engine.

use crate::document::{Document, DocumentInner};
use crate::events::{Event, Listener, ListenerHandle, ListenerOptions};
use crate::node::Node;
use crate::style::{Error, Rect};
use crate::FocusOptions;
use div_dom::ElementTag;
use div_engine::{
    AccessibilityAction, AccessibilityLive, AccessibilityRelation, AccessibilityRole, AnimationId,
    AnimationTimeline, AnimationTimelineSource, NodeHandle, ScrollAnimationId, WeakNode,
};
use div_style::{
    AnimationAttachmentRange, AnimationOptions, ComputedStyle, Display, Keyframes,
    PropertyKeyframes, Style, StyleProperty, StyleValue, TimelineAxis, TimelineRange,
    ViewTimelineInset,
};
use std::rc::{Rc, Weak};

/// A handle to an element owned by a [`Document`]. Cloning the handle refers to the same node.
#[derive(Clone)]
pub struct Element {
    pub(crate) document: Document,
    pub(crate) handle: NodeHandle,
}

impl std::fmt::Debug for Element {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Element")
            .field("document", &self.handle.document_id())
            .field("index", &self.handle.index())
            .field("generation", &self.handle.generation())
            .finish()
    }
}

/// A non-owning handle to an element and its document.
#[derive(Debug, Clone)]
pub struct WeakElement {
    document: Weak<DocumentInner>,
    handle: WeakNode,
}

impl WeakElement {
    /// Get a strong handle if both the document and element still exist.
    pub fn upgrade(&self) -> Option<Element> {
        let inner = self.document.upgrade()?;
        let document = Document { inner };
        let handle = document
            .read_tree(|engine| self.handle.upgrade(engine))
            .ok()?
            .ok()?;
        Some(Element { document, handle })
    }
}

impl Element {
    /// Create a native retained element, as `document.createElement` does in
    /// an HTML document. The tag is ASCII-lowercased and kept as the element's
    /// [local name](Element::local_name), which type selectors match; its
    /// native [kind](Element::kind) decides layout and paint. Every element
    /// GitHub's HTML sanitizer allows has its HTML kind and display. Any other
    /// valid element name creates an inline element that keeps its name, as
    /// Blink's `HTMLUnknownElement`. [`Error::UnknownTag`] is returned for a
    /// name that is not a valid element name, for `html` and `body` (the
    /// document has its own), and for elements whose behavior Div does not
    /// have yet: `script`, `style`, `template`, `head`, `title`, `meta`,
    /// `link`, `base`, `area` and `noscript`.
    ///
    /// The element is in the HTML namespace, `svg` included:
    /// [`Element::create_ns`] makes SVG elements. `foreignObject` creates an
    /// SVG viewport for native UI children; like `div`, it has container kind
    /// [`ElementTag::Div`]. No document scripts execute.
    pub fn create(document: &Document, tag: &str) -> Result<Self, Error> {
        if tag.eq_ignore_ascii_case("foreignobject") {
            return Self::create_svg_foreign_object(document);
        }
        let name = tag.to_ascii_lowercase();
        let (tag_kind, display) = tag_definition(&name)?;
        let handle = document.build_with_engine(|engine| {
            if let Some(display) = display {
                engine.create_native_element_named_with_display_default(tag_kind, &name, display)
            } else {
                engine.create_native_element_named(tag_kind, &name)
            }
        })?;
        Ok(Self::from_handle(document.clone(), handle))
    }

    /// Create an SVG viewport containing native retained UI elements.
    /// Width and height specify the viewport bounds, including decoration.
    /// Child mutation, events and ownership use the ordinary native API.
    /// The container's native kind is [`ElementTag::Div`].
    pub fn create_svg_foreign_object(document: &Document) -> Result<Self, Error> {
        let handle = document.with_engine_mut(|engine| engine.create_svg_foreign_object())?;
        Ok(Self::from_handle(document.clone(), handle))
    }

    pub(crate) fn from_handle(document: Document, handle: NodeHandle) -> Self {
        Self { document, handle }
    }

    /// Return a weak handle that does not keep the document alive.
    pub fn downgrade(&self) -> WeakElement {
        WeakElement {
            document: Rc::downgrade(&self.document.inner),
            handle: self.handle.downgrade(),
        }
    }

    /// Return this element's native kind. Several authored tag names can
    /// share a kind; for example, `div` and `main` are both [`ElementTag::Div`].
    pub fn kind(&self) -> Result<ElementTag, Error> {
        self.document
            .with_engine(|engine| engine.element_tag(self.handle))?
            .map_err(Into::into)
    }

    /// Return this element's local name, as DOM `Element.localName` does:
    /// `h1`, `blockquote`, `html`, `body`, or any other name it was created
    /// with. The viewport, which stands for the document as a document
    /// listener's current target, has none.
    pub fn local_name(&self) -> Result<Option<String>, Error> {
        self.document
            .read_tree(|engine| {
                engine
                    .local_name(self.handle)
                    .map(|name| name.map(str::to_owned))
            })?
            .map_err(Into::into)
    }

    /// Reflected column span for td/th, or span for col/colgroup. Values are
    /// clamped to 1..=1000; other element kinds return an error.
    pub fn column_span(&self) -> Result<u32, Error> {
        self.document
            .with_engine(|engine| engine.column_span(self.handle))?
            .map_err(Into::into)
    }

    /// Set colspan (td/th) or span (col/colgroup) through the shared native
    /// attribute/layout path. Zero reflects as one. Values above i32::MAX
    /// store the default one, matching the pinned unsigned reflection rule.
    /// [`Self::set_column_span`] controls CSS multicolumn spanning.
    pub fn set_table_column_span(&self, value: u32) -> Result<(), Error> {
        self.document
            .with_engine_mut(|engine| engine.set_column_span(self.handle, value))
    }

    /// Reflected row span for td/th, clamped to 0..=65534. Zero extends to the
    /// end of the containing row group; it never crosses into the next group.
    pub fn row_span(&self) -> Result<u32, Error> {
        self.document
            .with_engine(|engine| engine.row_span(self.handle))?
            .map_err(Into::into)
    }

    /// Set rowspan through the same path used by generic attribute changes.
    /// Values above i32::MAX store the default one. Other element kinds fail.
    pub fn set_row_span(&self, value: u32) -> Result<(), Error> {
        self.document
            .with_engine_mut(|engine| engine.set_row_span(self.handle, value))
    }

    /// Append an element, moving it from its present parent if it has one.
    /// Such a move takes the focus out of it and returns the scroll offsets
    /// inside it to zero; [`Self::move_before`] keeps both.
    pub fn append_child(&self, child: &Element) -> Result<(), Error> {
        if !Rc::ptr_eq(&self.document.inner, &child.document.inner) {
            return Err(div_engine::EngineError::WrongDocument.into());
        }
        self.document.refuse_viewport(self.handle)?;
        self.document
            .append_element_child(self.handle, child.handle)
    }

    /// Copy this element and its authored descendants into a detached tree.
    /// The returned tree can be attached with [`Self::append_child`] or
    /// [`Self::insert_before`]. Event listeners and running animations stay on
    /// the original elements.
    ///
    /// The document's `html` and `body`, and the viewport, refuse with
    /// [`div_engine::EngineError::InvalidInput`]: a copy would be a second
    /// `html` or `body`.
    pub fn clone_subtree(&self) -> Result<Element, Error> {
        self.document.validate_clone(self.handle)?;
        let handle = self
            .document
            .with_engine_mut(|engine| engine.clone_subtree(self.handle))?;
        self.document.load_cloned_images(handle)?;
        Ok(Self::from_handle(self.document.clone(), handle))
    }

    /// Insert an element before `before`, a child of this element, moving it
    /// from its present parent if it has one. Such a move takes the focus out
    /// of it and returns the scroll offsets inside it to zero;
    /// [`Self::move_before`] keeps both.
    pub fn insert_before(&self, child: &Element, before: &Element) -> Result<(), Error> {
        if !Rc::ptr_eq(&self.document.inner, &child.document.inner)
            || !Rc::ptr_eq(&self.document.inner, &before.document.inner)
        {
            return Err(div_engine::EngineError::WrongDocument.into());
        }
        self.document.refuse_viewport(self.handle)?;
        self.document
            .insert_element_before(self.handle, child.handle, before.handle)
    }

    /// Remove `child` from this element. The child must belong to this document and have this
    /// element as its parent.
    pub fn remove_child(&self, child: &Element) -> Result<(), Error> {
        if !Rc::ptr_eq(&self.document.inner, &child.document.inner) {
            return Err(div_engine::EngineError::WrongDocument.into());
        }
        let parent = self
            .document
            .with_engine(|engine| engine.parent(child.handle))??;
        if parent != Some(self.handle) {
            return Err(div_engine::EngineError::InvalidSibling.into());
        }
        self.document.remove_node(child.handle)
    }

    /// Detach this element from its parent, like DOM `Element.remove()`.
    pub fn remove(&self) -> Result<(), Error> {
        self.document.remove_node(self.handle)
    }

    /// Detach this element while keeping its handle, descendants, state, and
    /// Rust event listeners. Scroll offsets inside it return to zero. Attach it
    /// again with [`Self::append_child`] or [`Self::insert_before`]. Use
    /// [`Self::remove`] to destroy it instead.
    ///
    /// A detached element is the caller's: the end of the scope that built
    /// it does not remove it.
    pub fn detach(&self) -> Result<(), Error> {
        self.document.detach_node(self.handle)
    }

    /// Return the first authored element child, skipping text nodes.
    pub fn first_child(&self) -> Result<Option<Element>, Error> {
        let first = self
            .document
            .with_engine(|engine| engine.first_child(self.handle))??;
        crate::node::element_along(&self.document, first, div_engine::Engine::next_sibling)
    }

    /// Return the next authored element sibling, skipping text nodes.
    pub fn next_sibling(&self) -> Result<Option<Element>, Error> {
        let next = self
            .document
            .with_engine(|engine| engine.next_sibling(self.handle))??;
        crate::node::element_along(&self.document, next, div_engine::Engine::next_sibling)
    }

    /// Query this native control's current associated form. The returned owned
    /// element shares this document and remains usable across detach/reattach.
    /// A non-associated native kind or a control without an owner returns None.
    /// This query does not run layout, enqueue events, or execute scripts.
    pub fn associated_form(&self) -> Result<Option<Element>, Error> {
        let form = self
            .document
            .with_engine(|engine| engine.associated_form(self.handle))??;
        Ok(form.map(|handle| Self::from_handle(self.document.clone(), handle)))
    }

    /// The parent element (DOM `parentElement`). The document element has
    /// none: its parent is the viewport, which is not an element.
    pub fn parent(&self) -> Result<Option<Element>, Error> {
        let parent = self
            .document
            .with_engine(|engine| engine.parent(self.handle))??;
        Ok(parent
            .filter(|&parent| !self.document.is_hidden_viewport(parent))
            .map(|handle| Self::from_handle(self.document.clone(), handle)))
    }

    /// Create and append a text node containing `text`.
    pub fn append_text_node(&self, text: &str) -> Result<(), Error> {
        let handle = self
            .document
            .build_with_engine(|engine| engine.create_text(text))?;
        self.document.append_new_text(self.handle, handle)
    }

    /// Attach or move an existing text node under this element.
    pub fn append_text_child(&self, child: &crate::TextNode) -> Result<(), Error> {
        if !Rc::ptr_eq(&self.document.inner, &child.document.inner) {
            return Err(div_engine::EngineError::WrongDocument.into());
        }
        self.document
            .append_element_child(self.handle, child.handle)
    }

    /// Insert or move a text node immediately before an element child.
    pub fn insert_text_before(
        &self,
        child: &crate::TextNode,
        before: &Element,
    ) -> Result<(), Error> {
        if !Rc::ptr_eq(&self.document.inner, &child.document.inner)
            || !Rc::ptr_eq(&self.document.inner, &before.document.inner)
        {
            return Err(div_engine::EngineError::WrongDocument.into());
        }
        self.document
            .insert_element_before(self.handle, child.handle, before.handle)
    }

    /// Create a text node with `text` and append it to this element. The
    /// returned handle edits it; dropping the handle leaves the node in the
    /// document, as dropping an [`Element`] does.
    pub fn create_text_child(&self, text: &str) -> Result<crate::TextNode, Error> {
        let handle = self
            .document
            .build_with_engine(|engine| engine.create_text(text))?;
        self.document.append_new_text(self.handle, handle)?;
        Ok(crate::TextNode::from_handle(self.document.clone(), handle))
    }

    /// Set an inline property from a typed value. The value must be valid for the selected
    /// property.
    pub fn set_property(&self, property: StyleProperty, value: StyleValue) -> Result<(), Error> {
        self.document.refuse_viewport(self.handle)?;
        let set =
            |engine: &mut div_engine::Engine| engine.set_property(self.handle, property, value);
        // The engine compares the transform with the one before.
        if property == StyleProperty::Transform {
            return self.document.with_engine_mut(set);
        }
        self.document.build_with_engine(set)
    }

    /// Remove the authored fields represented by this property. Native
    /// constructor defaults and explicit snapshot inputs remain; removing a
    /// longhand does not revive a field overwritten from an older shorthand.
    /// Returns false without work when no live declaration owns those fields.
    pub fn remove_property(&self, property: StyleProperty) -> Result<bool, Error> {
        let remove =
            |engine: &mut div_engine::Engine| engine.remove_property(self.handle, property);
        if property == StyleProperty::Transform {
            return self.document.with_engine_mut(remove);
        }
        self.document.build_with_engine(remove)
    }

    /// Reflect the computed source length of one native radius axis. Percent
    /// and calc retain their coefficients; selected font/viewport units resolve
    /// through the same Engine declarations used by the typed setters.
    pub fn radius_axis_length(
        &self,
        property: StyleProperty,
    ) -> Result<div_style::LengthValue, Error> {
        Ok(self
            .document
            .with_engine(|engine| engine.radius_axis_length(self.handle, property))??)
    }

    /// Set a numeric color or retain own-color currentcolor inheritance.
    pub fn set_color_value(&self, value: div_style::StyleColor) -> Result<(), Error> {
        self.set_property(StyleProperty::Color, value.into())
    }

    /// Retain background currentcolor until the final own color is published.
    pub fn set_background_color_value(&self, value: div_style::StyleColor) -> Result<(), Error> {
        self.set_property(StyleProperty::BackgroundColor, value.into())
    }

    /// Retain a length-valued line height, including `em`, `rem`, `ch`, `ex`,
    /// `lh`, percentages and viewport units. The Engine resolves it after the
    /// final font context is known and refreshes it after native mutations.
    /// `lh` in line-height uses the parent's line height (the initial style
    /// for the root), avoiding a circular dependency on this element.
    /// Use `set_line_height` for `normal` or a unitless multiplier.
    pub fn set_line_height_length(&self, value: div_style::LengthValue) -> Result<(), Error> {
        self.set_property(StyleProperty::LineHeight, value.into())
    }

    /// Return an owned snapshot of this element's resolved style.
    /// Subsequent mutations do not change the returned value.
    pub fn computed_style(&self) -> Result<ComputedStyle, Error> {
        self.document.with_engine_mut(|engine| {
            engine.flush_style()?;
            engine.computed_style(self.handle).cloned()
        })
    }

    /// The element's computed `cursor`, which [`ComputedStyle`] doesn't hold.
    pub fn computed_cursor(&self) -> Result<div_style::Cursor, Error> {
        Ok(self
            .document
            .with_engine(|engine| engine.cursor(self.handle))??)
    }

    /// Set the language used to resolve language-dependent text behavior.
    pub fn set_language(&self, language: &div_style::LanguageTag) -> Result<(), Error> {
        self.set_attribute("lang", language.as_str())
    }

    /// Apply `style`'s declarations to this element, in order: custom
    /// properties, CSS-wide keywords and `var()` included. It is one change,
    /// so a block of theme tokens restyles once.
    pub fn apply_style(&self, style: &Style) -> Result<(), Error> {
        self.document.refuse_viewport(self.handle)?;
        self.document
            .build_with_engine(|engine| engine.apply_style(self.handle, style))
            .map(|_| ())
    }

    /// Select native control decoration or fully authored decoration.
    /// The control retains its role, events, focus and shared default action.
    pub fn set_native_appearance(&self, enabled: bool) -> Result<(), Error> {
        self.document
            .build_with_engine(|engine| engine.set_native_control_appearance(self.handle, enabled))
    }

    /// Atomically replace a supported pseudo-element declaration list.
    pub fn set_pseudo_style(
        &self,
        target: div_style::PseudoStyleTarget,
        style: &Style,
    ) -> Result<(), Error> {
        self.document
            .with_engine_mut(|engine| engine.set_pseudo_style(self.handle, target, style))
    }

    /// Animate a property's typed value over keyframes on the document timeline.
    pub fn animate<T>(
        &self,
        property: StyleProperty,
        keyframes: Keyframes<T>,
        options: AnimationOptions,
    ) -> Result<AnimationId, Error>
    where
        T: Into<StyleValue>,
    {
        let keyframes = PropertyKeyframes::typed(property, keyframes)?;
        self.document.with_engine_mut(|engine| {
            engine.animate(self.handle, keyframes, options, AnimationTimeline::Document)
        })
    }

    /// Retain browser attachment endpoints on a document animation. The range
    /// is inert on this source, as in Chromium, and is returned as owned data.
    pub fn animate_with_attachment_range<T>(
        &self,
        property: StyleProperty,
        keyframes: Keyframes<T>,
        options: AnimationOptions,
        range: AnimationAttachmentRange,
    ) -> Result<AnimationId, Error>
    where
        T: Into<StyleValue>,
    {
        let keyframes = PropertyKeyframes::typed(property, keyframes)?;
        self.document.with_engine_mut(|engine| {
            engine.animate_with_attachment_range(
                self.handle,
                keyframes,
                options,
                AnimationTimelineSource::Document,
                range,
            )
        })
    }

    /// Native browser-style scroll attachment, including named and relative offsets.
    pub fn animate_on_scroll_range<T>(
        &self,
        property: StyleProperty,
        keyframes: Keyframes<T>,
        options: AnimationOptions,
        source: &Element,
        axis: TimelineAxis,
        range: AnimationAttachmentRange,
    ) -> Result<AnimationId, Error>
    where
        T: Into<StyleValue>,
    {
        self.ensure_same_document(source)?;
        let keyframes = PropertyKeyframes::typed(property, keyframes)?;
        self.document.with_engine_mut(|engine| {
            engine.animate_with_attachment_range(
                self.handle,
                keyframes,
                options,
                AnimationTimelineSource::Scroll {
                    source: source.handle,
                    axis,
                },
                range,
            )
        })
    }

    /// Native browser-style view attachment resolved from the nearest owned scrollport.
    pub fn animate_on_view_range<T>(
        &self,
        property: StyleProperty,
        keyframes: Keyframes<T>,
        options: AnimationOptions,
        subject: &Element,
        axis: TimelineAxis,
        range: AnimationAttachmentRange,
    ) -> Result<AnimationId, Error>
    where
        T: Into<StyleValue>,
    {
        self.ensure_same_document(subject)?;
        let keyframes = PropertyKeyframes::typed(property, keyframes)?;
        self.document.with_engine_mut(|engine| {
            engine.animate_with_attachment_range(
                self.handle,
                keyframes,
                options,
                AnimationTimelineSource::View {
                    subject: subject.handle,
                    axis,
                },
                range,
            )
        })
    }

    /// Animate keyframes over a subject's progress through a scrollport, with a named range and
    /// explicit inset.
    pub fn animate_on_view_range_with_inset<T>(
        &self,
        property: StyleProperty,
        keyframes: Keyframes<T>,
        options: AnimationOptions,
        subject: &Element,
        axis: TimelineAxis,
        inset: ViewTimelineInset,
        range: AnimationAttachmentRange,
    ) -> Result<AnimationId, Error>
    where
        T: Into<StyleValue>,
    {
        self.ensure_same_document(subject)?;
        let keyframes = PropertyKeyframes::typed(property, keyframes)?;
        self.document.with_engine_mut(|engine| {
            engine.animate_with_attachment_range(
                self.handle,
                keyframes,
                options,
                AnimationTimelineSource::ViewWithInset {
                    subject: subject.handle,
                    axis,
                    inset,
                },
                range,
            )
        })
    }

    /// Animate keyframes against the progress of a scroller on the selected axis.
    pub fn animate_on_scroll<T>(
        &self,
        property: StyleProperty,
        keyframes: Keyframes<T>,
        options: AnimationOptions,
        source: &Element,
        axis: TimelineAxis,
        range: TimelineRange,
    ) -> Result<AnimationId, Error>
    where
        T: Into<StyleValue>,
    {
        self.ensure_same_document(source)?;
        let keyframes = PropertyKeyframes::typed(property, keyframes)?;
        self.document.with_engine_mut(|engine| {
            engine.animate(
                self.handle,
                keyframes,
                options,
                AnimationTimeline::Scroll {
                    source: source.handle,
                    axis,
                    range,
                },
            )
        })
    }

    /// Animate keyframes against a subject's progress through a scrollport.
    pub fn animate_on_view<T>(
        &self,
        property: StyleProperty,
        keyframes: Keyframes<T>,
        options: AnimationOptions,
        subject: &Element,
        axis: TimelineAxis,
        range: TimelineRange,
    ) -> Result<AnimationId, Error>
    where
        T: Into<StyleValue>,
    {
        self.ensure_same_document(subject)?;
        let keyframes = PropertyKeyframes::typed(property, keyframes)?;
        self.document.with_engine_mut(|engine| {
            engine.animate(
                self.handle,
                keyframes,
                options,
                AnimationTimeline::View {
                    subject: subject.handle,
                    axis,
                    range,
                },
            )
        })
    }

    /// Transition a property from its current value to a new typed value.
    pub fn transition<T>(
        &self,
        property: StyleProperty,
        to: T,
        options: AnimationOptions,
    ) -> Result<AnimationId, Error>
    where
        T: Into<StyleValue>,
    {
        self.document
            .with_engine_mut(|engine| engine.transition(self.handle, property, to, options))
    }

    /// Smoothly scroll this element to a position in CSS pixels and return the animation ID.
    pub fn smooth_scroll_to(
        &self,
        x: f64,
        y: f64,
        duration_ms: f64,
        easing: div_style::Easing,
    ) -> Result<ScrollAnimationId, Error> {
        let node = self.document.scroll_node(self.handle)?;
        self.document
            .with_engine_mut(|engine| engine.smooth_scroll_to(node, x, y, duration_ms, easing))
    }

    /// Settle the current scroll position toward the supplied x and y snap points, if it needs to
    /// move.
    pub fn settle_scroll_snap(
        &self,
        snap_points_x: &[f64],
        snap_points_y: &[f64],
        duration_ms: f64,
        easing: div_style::Easing,
    ) -> Result<Option<ScrollAnimationId>, Error> {
        let node = self.document.scroll_node(self.handle)?;
        self.document.with_engine_mut(|engine| {
            engine.settle_scroll_snap(node, snap_points_x, snap_points_y, duration_ms, easing)
        })
    }

    fn ensure_same_document(&self, other: &Element) -> Result<(), Error> {
        if Rc::ptr_eq(&self.document.inner, &other.document.inner) {
            Ok(())
        } else {
            Err(div_engine::EngineError::WrongDocument.into())
        }
    }

    /// Set an attribute, as the DOM's `setAttribute` does. On an HTML element
    /// the name's ASCII letters are lowercased; on an SVG or MathML element
    /// the name keeps its case, as in `viewBox`. An attribute that already has
    /// this qualified name gets the new value.
    pub fn set_attribute(&self, name: &str, value: &str) -> Result<(), Error> {
        self.document.refuse_viewport(self.handle)?;
        self.document
            .set_element_attribute(self.handle, name, value)
    }

    /// Remove the first attribute with this qualified name, and return whether
    /// there was one. The name's case counts as in [`Self::set_attribute`].
    pub fn remove_attribute(&self, name: &str) -> Result<bool, Error> {
        self.document.remove_element_attribute(self.handle, name)
    }

    /// Reflected own disabled state, without inheritance from an ancestor group.
    /// Use [`Self::is_effectively_disabled`] to determine interaction eligibility.
    pub fn is_own_disabled(&self) -> Result<bool, Error> {
        Ok(self
            .document
            .with_engine(|engine| engine.is_own_disabled(self.handle))??)
    }

    /// Whether this control is disabled by its own state or an ancestor group.
    /// This includes the first-legend exception and direct option-group rules.
    /// The query does not run layout or change reflected attributes.
    pub fn is_effectively_disabled(&self) -> Result<bool, Error> {
        Ok(self
            .document
            .with_engine(|engine| engine.is_effectively_disabled(self.handle))??)
    }

    /// Whether this node is attached to its retained document, without layout.
    pub fn is_connected(&self) -> Result<bool, Error> {
        Ok(self
            .document
            .with_engine(|engine| engine.is_connected(self.handle))??)
    }

    /// Compare live native node identity, including independently owned aliases.
    pub fn is_same_node(&self, other: &Element) -> Result<bool, Error> {
        Node::from(self).is_same_node(&other.into())
    }

    /// Whether `other` is this element or one of its descendants, as the
    /// DOM's `Node.contains`. An element of another document is never
    /// contained. Detached subtrees answer the same way, and the query runs
    /// no layout. Either element being removed is a `StaleHandle` error.
    pub fn contains(&self, other: &Element) -> Result<bool, Error> {
        Node::from(self).contains(&other.into())
    }

    /// The value of the first attribute with this qualified name, prefix
    /// included. The name's case counts as in [`Self::set_attribute`].
    pub fn get_attribute(&self, name: &str) -> Result<Option<String>, Error> {
        self.document
            .read_tree(|engine| {
                engine
                    .attribute(self.handle, name)
                    .map(|value| value.map(str::to_owned))
            })?
            .map_err(Into::into)
    }

    /// The names of this element's attributes, in order, as the DOM's
    /// `getAttributeNames()`. The order is the DOM Standard's attribute list:
    /// setting an attribute that exists keeps its place, a new attribute
    /// comes last, and an attribute removed and set again comes last. On an
    /// HTML element, a name set with [`Self::set_attribute`] is lowercase;
    /// one set with [`Self::set_attribute_ns`] keeps its case. On SVG and
    /// MathML elements every name is as written. The query runs no layout.
    ///
    /// Div's own marker attributes are not listed. A form control's `value`,
    /// and the `open` and `selected` Div mirrors, are listed as attributes.
    pub fn attribute_names(&self) -> Result<Vec<String>, Error> {
        Ok(self
            .attributes()?
            .into_iter()
            .map(|(name, _)| name)
            .collect())
    }

    /// This element's attributes as `(name, value)` pairs, in the order of
    /// [`Self::attribute_names`], as the DOM's `Element.attributes` lists
    /// them. The query runs no layout.
    pub fn attributes(&self) -> Result<Vec<(String, String)>, Error> {
        self.document
            .with_engine(|engine| engine.attributes(self.handle))?
            .map_err(Into::into)
    }

    /// Set the element's `id` attribute.
    pub fn set_id(&self, id: &str) -> Result<(), Error> {
        self.set_attribute("id", id)
    }

    /// Replace the element's space-separated `class` attribute.
    pub fn set_class(&self, classes: &str) -> Result<(), Error> {
        self.set_attribute("class", classes)
    }

    /// Check whether this element has a class token.
    pub fn has_class(&self, class: &str) -> Result<bool, Error> {
        validate_class_token(class)?;
        Ok(self
            .get_attribute("class")?
            .is_some_and(|classes| class_tokens(&classes).any(|token| token == class)))
    }

    /// Add a class token, returning whether the attribute changed.
    pub fn add_class(&self, class: &str) -> Result<bool, Error> {
        self.document.refuse_viewport(self.handle)?;
        validate_class_token(class)?;
        let classes = self.get_attribute("class")?.unwrap_or_default();
        let mut tokens: Vec<_> = class_tokens(&classes).collect();
        if tokens.contains(&class) {
            return Ok(false);
        }
        tokens.push(class);
        self.set_class(&tokens.join(" "))?;
        Ok(true)
    }

    /// Remove a class token, returning whether the attribute changed.
    pub fn remove_class(&self, class: &str) -> Result<bool, Error> {
        validate_class_token(class)?;
        let Some(classes) = self.get_attribute("class")? else {
            return Ok(false);
        };
        let tokens: Vec<_> = class_tokens(&classes).collect();
        if !tokens.contains(&class) {
            return Ok(false);
        }
        self.set_class(
            &tokens
                .into_iter()
                .filter(|token| *token != class)
                .collect::<Vec<_>>()
                .join(" "),
        )?;
        Ok(true)
    }

    /// Replace this element's children with one text node. The document
    /// element, and the viewport a document listener's event names, refuse
    /// with [`div_engine::EngineError::RootRemoval`], because replacing their
    /// children would remove `body` or `html`.
    pub fn set_text(&self, text: &str) -> Result<(), Error> {
        self.document.replace_element_text(self.handle, text)
    }

    /// Return this element's authored text and descendant text in tree order.
    pub fn text_content(&self) -> Result<String, Error> {
        Ok(self
            .document
            .with_engine(|engine| engine.text_content(self.handle))??)
    }

    /// Use a resource registered with this document as this element's image.
    pub fn set_image_resource(
        &self,
        resource: div_style::ImageResourceId,
        intrinsic_size: Option<(f32, f32)>,
    ) -> Result<(), Error> {
        self.document.with_engine_mut(|engine| {
            engine.set_image_resource(self.handle, resource, intrinsic_size)
        })
    }

    /// Override the role exposed to accessibility clients.
    pub fn set_accessibility_role(&self, role: AccessibilityRole) -> Result<(), Error> {
        self.document
            .with_engine_mut(|engine| engine.set_accessibility_role(self.handle, role))
    }

    /// Override the accessible name, not the element's visible text.
    pub fn set_accessibility_label(&self, label: &str) -> Result<(), Error> {
        self.document
            .with_engine_mut(|engine| engine.set_accessibility_label(self.handle, label))
    }

    /// The label [`set_accessibility_label`](Self::set_accessibility_label) set.
    #[cfg(feature = "testing")]
    pub(crate) fn accessibility_label(&self) -> Result<Option<String>, Error> {
        Ok(self.document.with_engine(|engine| {
            engine
                .accessibility_label(self.handle)
                .map(|label| label.map(str::to_owned))
        })??)
    }

    /// The element's node in the accessibility tree.
    #[cfg(feature = "testing")]
    pub(crate) fn accessibility_node_id(&self) -> Result<crate::AccessibilityNodeId, Error> {
        Ok(self
            .document
            .with_engine(|engine| engine.accessibility_node_id(self.handle))??)
    }

    /// Set the description exposed to accessibility clients.
    pub fn set_accessibility_description(&self, description: &str) -> Result<(), Error> {
        self.document.with_engine_mut(|engine| {
            engine.set_accessibility_description(self.handle, description)
        })
    }

    /// Override the value exposed to accessibility clients.
    pub fn set_accessibility_value(&self, value: &str) -> Result<(), Error> {
        self.document
            .with_engine_mut(|engine| engine.set_accessibility_value(self.handle, value))
    }

    /// Set the live-region politeness exposed to accessibility clients.
    pub fn set_accessibility_live(&self, live: AccessibilityLive) -> Result<(), Error> {
        self.document
            .with_engine_mut(|engine| engine.set_accessibility_live(self.handle, live))
    }

    /// Control whether this element is hidden from accessibility clients.
    pub fn set_accessibility_hidden(&self, hidden: bool) -> Result<(), Error> {
        self.document
            .with_engine_mut(|engine| engine.set_accessibility_hidden(self.handle, hidden))
    }

    /// Set an accessibility relation to targets in this document.
    pub fn set_accessibility_relation(
        &self,
        relation: AccessibilityRelation,
        targets: &[Element],
    ) -> Result<(), Error> {
        if targets
            .iter()
            .any(|target| !Rc::ptr_eq(&self.document.inner, &target.document.inner))
        {
            return Err(div_engine::EngineError::WrongDocument.into());
        }
        let handles: Vec<_> = targets.iter().map(|target| target.handle).collect();
        self.document.with_engine_mut(|engine| {
            engine.set_accessibility_relation(self.handle, relation, &handles)
        })
    }

    /// Invoke a supported accessibility action, such as clicking or focusing the element.
    pub fn perform_accessibility_action(&self, action: AccessibilityAction) -> Result<(), Error> {
        self.document
            .perform_accessibility_action(self.handle, action)
    }

    /// Owned border-box rectangles for every layout fragment, in logical
    /// viewport coordinates after scrolling and transforms. Includes empty,
    /// hidden, clipped, and pointer-ineligible boxes. Detached elements and
    /// `display: none` elements return an empty list. Reading flushes layout.
    pub fn client_rects(&self) -> Result<Vec<Rect>, Error> {
        self.document
            .with_engine_mut(|engine| engine.client_rects(self.handle))
    }

    /// Bounds of all nonempty layout fragments in logical viewport
    /// coordinates. Returns the final rectangle when every fragment is
    /// empty, and `None` when the element has no layout box.
    pub fn bounding_rect(&self) -> Result<Option<Rect>, Error> {
        self.document
            .with_engine_mut(|engine| engine.bounds(self.handle))
    }

    /// Read the width of the element's bounding rectangle in CSS pixels, or zero without a layout
    /// box.
    pub fn width(&self) -> Result<f32, Error> {
        Ok(self.bounding_rect()?.map_or(0.0, |rect| rect.width))
    }

    /// Read the height of the element's bounding rectangle in CSS pixels, or zero without a
    /// layout box.
    pub fn height(&self) -> Result<f32, Error> {
        Ok(self.bounding_rect()?.map_or(0.0, |rect| rect.height))
    }

    /// Read the horizontal scroll offset in CSS pixels, like DOM `scrollLeft`.
    pub fn scroll_left(&self) -> Result<f64, Error> {
        let node = self.document.scroll_node(self.handle)?;
        Ok(self
            .document
            .with_engine_mut(|engine| {
                engine.update()?;
                engine.scroll_offset(node)
            })?
            .0)
    }

    /// Owned client and content dimensions after resolving pending layout.
    pub fn scroll_metrics(&self) -> Result<Option<crate::ScrollMetrics>, Error> {
        let node = self.document.scroll_node(self.handle)?;
        self.document
            .with_engine_mut(|engine| engine.scroll_metrics(node))
    }

    /// Integer width of the layout padding box, excluding classic scrollbar
    /// gutters. Inline text boxes and elements without a layout box return
    /// zero. Tables include their grid borders and captions. Transforms do not
    /// change this dimension; use `bounding_rect` for visual geometry.
    pub fn client_width(&self) -> Result<i32, Error> {
        self.document
            .with_engine_mut(|engine| engine.client_width(self.handle))
    }

    /// Integer height of the layout padding box, with the same ownership and
    /// rounding rules as `client_width`. Reading flushes pending layout.
    pub fn client_height(&self) -> Result<i32, Error> {
        self.document
            .with_engine_mut(|engine| engine.client_height(self.handle))
    }

    /// Integer width of the reachable layout overflow, including padding.
    /// Descendant transforms can enlarge that overflow;
    /// this element's own visual transform does not change the result.
    pub fn scroll_width(&self) -> Result<i32, Error> {
        self.document
            .with_engine_mut(|engine| engine.scroll_width(self.handle))
    }

    /// Integer height of layout overflow. The raw, fractional scrolling-area
    /// snapshot remains available through `scroll_metrics`.
    pub fn scroll_height(&self) -> Result<i32, Error> {
        self.document
            .with_engine_mut(|engine| engine.scroll_height(self.handle))
    }

    /// The element that `offset_left` and `offset_top` are measured from
    /// (CSSOM View `offsetParent`): the nearest positioned ancestor, or one
    /// with a transform or layout or paint containment; for a static element
    /// also a `td`, `th` or `table`; otherwise the root. A fixed-position
    /// element has one only when an ancestor contains fixed descendants. The
    /// root, a detached element and an element without a layout box have
    /// none. Reading flushes pending layout.
    pub fn offset_parent(&self) -> Result<Option<Element>, Error> {
        let parent = self
            .document
            .with_engine_mut(|engine| engine.offset_metrics(self.handle))?
            .parent;
        // The engine names the viewport where CSSOM View names the body
        // element; the body itself has no offset parent.
        let parent = self.document.offset_parent_element(self.handle, parent)?;
        Ok(parent.map(|handle| Element::from_handle(self.document.clone(), handle)))
    }

    /// Integer distance from the offset parent's padding edge (its border
    /// edge for an inline parent or the root) to the left border edge of this
    /// element's first box, before transforms and scrolling (CSSOM View
    /// `offsetLeft`).
    pub fn offset_left(&self) -> Result<i32, Error> {
        Ok(self.offset_metrics()?.left)
    }

    /// Integer distance to the top border edge of this element's first box,
    /// measured as `offset_left` is (CSSOM View `offsetTop`).
    pub fn offset_top(&self) -> Result<i32, Error> {
        Ok(self.offset_metrics()?.top)
    }

    /// Integer width of the box bounding every layout fragment of the element,
    /// before transforms (CSSOM View `offsetWidth`). Zero without a layout box.
    pub fn offset_width(&self) -> Result<i32, Error> {
        Ok(self.offset_metrics()?.width)
    }

    /// Integer height of the box bounding every layout fragment of the element,
    /// before transforms (CSSOM View `offsetHeight`). Zero without a layout box.
    pub fn offset_height(&self) -> Result<i32, Error> {
        Ok(self.offset_metrics()?.height)
    }

    fn offset_metrics(&self) -> Result<div_engine::OffsetMetrics, Error> {
        let mut metrics = self
            .document
            .with_engine_mut(|engine| engine.offset_metrics(self.handle))?;
        // CSSOM View: the body element's `offsetLeft` and `offsetTop` are 0.
        if self.document.is_body(self.handle) {
            metrics.left = 0;
            metrics.top = 0;
        }
        Ok(metrics)
    }

    /// Read the vertical scroll offset in CSS pixels, like DOM `scrollTop`.
    pub fn scroll_top(&self) -> Result<f64, Error> {
        let node = self.document.scroll_node(self.handle)?;
        Ok(self
            .document
            .with_engine_mut(|engine| {
                engine.update()?;
                engine.scroll_offset(node)
            })?
            .1)
    }

    /// Set both scroll offsets in CSS pixels, like DOM `scrollTo()`: animated
    /// if the element's `scroll-behavior` is `smooth`.
    pub fn scroll_to(&self, x: f64, y: f64) -> Result<(), Error> {
        self.scroll_to_with(x, y, crate::ScrollToBehavior::Auto)
    }

    /// [`Self::scroll_to`] with DOM `scrollTo()`'s `behavior`.
    pub fn scroll_to_with(
        &self,
        x: f64,
        y: f64,
        behavior: crate::ScrollToBehavior,
    ) -> Result<(), Error> {
        let node = self.document.scroll_node(self.handle)?;
        self.document
            .with_engine_mut(|engine| engine.scroll_to_with(node, x, y, behavior))?;
        self.document.dispatch_animation_events()
    }

    /// Add to the current scroll offsets in CSS pixels, like DOM `scrollBy()`:
    /// animated if the element's `scroll-behavior` is `smooth`.
    pub fn scroll_by(&self, dx: f64, dy: f64) -> Result<(), Error> {
        self.scroll_by_with(dx, dy, crate::ScrollToBehavior::Auto)
    }

    /// [`Self::scroll_by`] with DOM `scrollBy()`'s `behavior`.
    pub fn scroll_by_with(
        &self,
        dx: f64,
        dy: f64,
        behavior: crate::ScrollToBehavior,
    ) -> Result<(), Error> {
        let node = self.document.scroll_node(self.handle)?;
        self.document
            .with_engine_mut(|engine| engine.scroll_by_with(node, dx, dy, behavior))?;
        self.document.dispatch_animation_events()
    }

    /// Reveal this element through enclosing scrollports and the native viewport.
    /// Logical alignment follows this element's writing mode and direction.
    /// Each scrollport moves as its own `scroll-behavior` says.
    pub fn scroll_into_view(&self, options: crate::ScrollIntoViewOptions) -> Result<(), Error> {
        self.scroll_into_view_with(options, crate::ScrollToBehavior::Auto)
    }

    /// [`Self::scroll_into_view`] with DOM `scrollIntoView()`'s `behavior`.
    pub fn scroll_into_view_with(
        &self,
        options: crate::ScrollIntoViewOptions,
        behavior: crate::ScrollToBehavior,
    ) -> Result<(), Error> {
        self.document
            .with_engine_mut(|engine| engine.scroll_into_view_with(self.handle, options, behavior))
    }

    /// Reveal using the retained animation clock and CSS ease curve. Zero
    /// duration and reduced motion settle immediately. No app callback runs
    /// while the engine is borrowed.
    pub fn smooth_scroll_into_view(
        &self,
        options: crate::ScrollIntoViewOptions,
        duration_ms: f64,
    ) -> Result<Vec<crate::ScrollAnimationId>, Error> {
        self.document.with_engine_mut(|engine| {
            engine.smooth_scroll_into_view(self.handle, options, duration_ms)
        })
    }

    /// Reveal through the same retained scroll plan with an owned native curve.
    /// All enclosing scrollports use this curve; no caller data is retained.
    pub fn smooth_scroll_into_view_with_easing(
        &self,
        options: crate::ScrollIntoViewOptions,
        duration_ms: f64,
        easing: div_style::Easing,
    ) -> Result<Vec<crate::ScrollAnimationId>, Error> {
        self.document.with_engine_mut(|engine| {
            engine.smooth_scroll_into_view_with_easing(self.handle, options, duration_ms, easing)
        })
    }

    /// Read the live value of a native control, or `None` when there is no value.
    /// The value of an `output` is its text.
    pub fn control_value(&self) -> Result<Option<String>, Error> {
        if self.document.is_output(self.handle)? {
            return self.text_content().map(Some);
        }
        self.document
            .with_engine(|engine| engine.control_value(self.handle))?
            .map_err(Into::into)
    }

    /// The place of a select's chosen option among its options, or `None` when
    /// none is chosen. Options may share a value, but not a place.
    pub fn selected_index(&self) -> Result<Option<usize>, Error> {
        self.document
            .with_engine(|engine| engine.selected_index(self.handle))?
            .map_err(Into::into)
    }

    /// Read the displayed value of a native control, which may differ from its submitted value.
    pub fn control_display_value(&self) -> Result<Option<String>, Error> {
        self.document
            .with_engine(|engine| {
                engine
                    .control_state(self.handle)
                    .map(|state| state.map(div_engine::ControlState::display_value))
            })?
            .map_err(Into::into)
    }

    /// Set a native control's live value without changing its initial `value` attribute.
    /// An `output` shows the value as its text, and gets the text it had
    /// before back when its form is reset ([`Self::default_value`]).
    pub fn set_control_value(&self, value: &str) -> Result<(), Error> {
        if self.document.is_output(self.handle)? {
            return self.document.set_output_value(self.handle, value);
        }
        self.document.set_control_value(self.handle, value)
    }

    /// Read the native text control's anchor and focus as UTF-8 byte offsets.
    pub fn selection(&self) -> Result<Option<(usize, usize)>, Error> {
        self.document
            .with_engine(|engine| {
                engine
                    .control_state(self.handle)
                    .map(|state| state.map(div_engine::ControlState::selection))
            })?
            .map_err(Into::into)
    }

    /// Set both ends of a native text selection using UTF-8 byte offsets.
    pub fn set_selection(&self, anchor: usize, focus: usize) -> Result<(), Error> {
        self.document.set_selection(self.handle, anchor, focus)
    }

    /// Retained native selection direction, or None for a non-text control.
    pub fn selection_direction(&self) -> Result<Option<crate::SelectionDirection>, Error> {
        self.document
            .with_engine(|engine| {
                engine.control_state(self.handle).map(|state| {
                    state
                        .filter(|state| {
                            matches!(
                                state.role,
                                div_dom::FormControlRole::TextInput
                                    | div_dom::FormControlRole::TextArea
                            )
                        })
                        .map(div_engine::ControlState::selection_direction)
                })
            })?
            .map_err(Into::into)
    }
    /// Set a native range in UTF-8 byte units, retaining explicit direction.
    pub fn set_selection_range(
        &self,
        start: usize,
        end: usize,
        direction: crate::SelectionDirection,
    ) -> Result<(), Error> {
        self.document
            .set_selection_range(self.handle, start, end, direction)
    }
    /// Programmatically replace a UTF-8 range without input/change notifications.
    /// Selection notifications are delivered by the native task barrier/event loop.
    pub fn replace_control_range(
        &self,
        replacement: &str,
        start: usize,
        end: usize,
        mode: crate::RangeSelectionMode,
    ) -> Result<(), Error> {
        self.document
            .replace_control_range(self.handle, replacement, start, end, mode)
    }

    /// Run a native editing command on an input or textarea.
    ///
    /// Uses the same engine and event path as keyboard editing. Value changes
    /// emit `input` after the engine borrow is released, so Rust callbacks can
    /// read or change the document. Selection commands emit no `input` event.
    /// Read-only controls allow selection commands; disabled controls reject
    /// every command. Invalid or removed elements return an error.
    pub fn edit_text(&self, command: crate::EditCommand) -> Result<(), Error> {
        self.document.edit_control(self.handle, command)
    }

    /// Return the native control's live checked state.
    pub fn is_checked(&self) -> Result<bool, Error> {
        self.control_flag(|state| state.checked)
    }

    /// Return the native control's live selected state.
    pub fn is_selected(&self) -> Result<bool, Error> {
        self.control_flag(|state| state.selected)
    }

    /// Read the native control's open state, or the `open` attribute of `<details>`. For
    /// `<dialog>`, read the `open` attribute directly.
    pub fn is_open(&self) -> Result<bool, Error> {
        if self
            .document
            .with_engine(|engine| engine.element_tag(self.handle))??
            == ElementTag::Details
        {
            return Ok(self.get_attribute("open")?.is_some());
        }
        self.control_flag(|state| state.open)
    }

    /// Set whether a native details element is expanded. A change fires
    /// `toggle` later, and opening it closes another open one with its
    /// `name`.
    pub fn set_open(&self, open: bool) -> Result<(), Error> {
        if self
            .document
            .with_engine(|engine| engine.element_tag(self.handle))??
            != ElementTag::Details
        {
            return Err(Error::InvalidArgument(
                "set_open requires a details element",
            ));
        }
        if open {
            self.set_attribute("open", "")
        } else {
            self.remove_attribute("open").map(|_| ())
        }
    }

    /// Read whether a native checkable control is indeterminate.
    pub fn is_indeterminate(&self) -> Result<bool, Error> {
        self.control_flag(|state| state.indeterminate)
    }

    /// Set the native control's live checked state.
    pub fn set_checked(&self, checked: bool) -> Result<(), Error> {
        self.document
            .with_engine_mut(|engine| engine.set_checked(self.handle, checked))
    }

    /// Set the native checkable control's indeterminate state.
    pub fn set_indeterminate(&self, indeterminate: bool) -> Result<(), Error> {
        self.document
            .with_engine_mut(|engine| engine.set_indeterminate(self.handle, indeterminate))
    }

    /// Return whether the element is in the hovered state used by `:hover`.
    pub fn is_hovered(&self) -> Result<bool, Error> {
        self.document
            .with_engine(|engine| engine.is_hovered(self.handle))?
            .map_err(Into::into)
    }

    /// Return whether the element is in the active state used by `:active`.
    pub fn is_active(&self) -> Result<bool, Error> {
        self.document
            .with_engine(|engine| engine.is_active(self.handle))?
            .map_err(Into::into)
    }

    /// Request focus for this element and scroll it into view, like DOM
    /// `focus()`. To preserve ancestor scroll positions, use
    /// [`Self::focus_with`] with [`FocusOptions::prevent_scroll`] set to `true`.
    /// While its window does not have the system's focus
    /// ([`Document::has_focus`]) no event fires. The `focus` event follows
    /// when the window gets it.
    pub fn focus(&self) -> Result<(), Error> {
        self.focus_with(FocusOptions::default())
    }

    /// Focus this element with options, like DOM `focus(options)`: it scrolls
    /// the element into view unless `prevent_scroll` is set, by the nearest
    /// edge when a part of it shows and to the centre when none does.
    pub fn focus_with(&self, options: FocusOptions) -> Result<(), Error> {
        self.document.with_engine_mut(|engine| {
            engine.request_focus_visible(options.focus_visible);
            Ok(())
        })?;
        let focused = self.document.focus_element(self.handle);
        self.document.with_engine_mut(|engine| {
            engine.request_focus_visible(None);
            Ok(())
        })?;
        focused?;
        if options.prevent_scroll || !self.has_focus()? {
            return Ok(());
        }
        self.scroll_into_view(crate::ScrollIntoViewOptions {
            block: div_engine::ScrollAlignment::CenterIfNeeded,
            inline: div_engine::ScrollAlignment::CenterIfNeeded,
            ..Default::default()
        })
    }

    /// Remove focus if this element has it, like DOM `blur()`.
    pub fn blur(&self) -> Result<(), Error> {
        self.document.blur_element(self.handle)
    }

    /// Return whether this element is the exposed target of the current focus.
    pub fn has_focus(&self) -> Result<bool, Error> {
        self.document.with_engine(|engine| {
            engine
                .focused()
                .is_some_and(|focused| engine.public_event_target(focused) == self.handle)
        })
    }

    /// Dispatch a native click and run the element's default activation unless canceled.
    pub fn click(&self) -> Result<(), Error> {
        // Only a click: the DOM's `click()` presses nothing
        // (`forms-activation-v1`, the `click()` steps).
        self.document.as_scripted_click(|| {
            self.document.dispatch_click(
                self.handle,
                &Event::keyboard("click", 0, None, crate::Modifiers::NONE),
            )
        })
    }

    /// Dispatch an owned, bubbling, cancelable left click event.
    ///
    /// Raw dispatch remains available on disabled controls. Checkable state
    /// changes before listeners; cancellation restores it. Returns false when
    /// a listener prevented the default action. Use Self::click for an
    /// ordinary simulated click that obeys disabled eligibility.
    pub fn dispatch_click_event(&self) -> Result<bool, Error> {
        let event = Event::pointer(
            "click",
            0,
            0.0,
            0.0,
            crate::MouseButton::Main,
            crate::Modifiers::NONE,
        );
        self.document
            .as_scripted_click(|| self.document.dispatch_click_event(self.handle, &event))
    }

    /// Capture `pointer` to this element, as the DOM's `setPointerCapture`.
    /// The capture takes effect at the pointer's next event, which
    /// `gotpointercapture` precedes, and ends after its `pointerup` or
    /// `pointercancel`. Fails with [`EngineError::PointerNotFound`] for an
    /// inactive pointer and [`EngineError::PointerCaptureDisconnected`] for
    /// an element outside the document; does nothing while no button of the
    /// pointer is pressed.
    ///
    /// [`EngineError::PointerNotFound`]: div_engine::EngineError::PointerNotFound
    /// [`EngineError::PointerCaptureDisconnected`]: div_engine::EngineError::PointerCaptureDisconnected
    pub fn set_pointer_capture(&self, pointer: crate::PointerId) -> Result<(), Error> {
        self.document
            .with_engine_mut(|engine| engine.set_pointer_capture(pointer.engine(), self.handle))
    }

    /// Release this element's capture of `pointer`, as the DOM's
    /// `releasePointerCapture`. Fails with
    /// [`EngineError::PointerNotFound`](div_engine::EngineError::PointerNotFound)
    /// for an inactive pointer.
    pub fn release_pointer_capture(&self, pointer: crate::PointerId) -> Result<(), Error> {
        self.document
            .with_engine_mut(|engine| engine.release_pointer_capture(pointer.engine(), self.handle))
    }

    /// Whether this element has captured `pointer`, or will at its next
    /// event, as the DOM's `hasPointerCapture`.
    pub fn has_pointer_capture(&self, pointer: crate::PointerId) -> Result<bool, Error> {
        self.document
            .with_engine(|engine| engine.has_pointer_capture(pointer.engine(), self.handle))
    }

    /// Listen for `event_type` in the target and bubble phases, as the DOM's
    /// `addEventListener` without options. The handle removes exactly this
    /// listener; dropping it leaves the listener in place.
    ///
    /// The callback runs with the element's document current, so
    /// [`current_document`](crate::current_document) and `view!` work in it,
    /// and the signals it reads subscribe no effect, even when an effect
    /// caused the event. It runs with no current scope:
    /// [`use_context`](crate::use_context) returns `None`, so read context in
    /// the component's body and move the value in.
    ///
    /// What the callback creates belongs to no scope either. Build a view with
    /// dynamic text (`{signal.get()}`) or components inside a
    /// [`create_scope`](crate::create_scope), and dispose that scope when the
    /// view goes away: outside a scope, their effects run until the window
    /// closes, and an element that is built and never mounted stays until then.
    ///
    /// The callback may hold elements and the document. The document holds the
    /// callback too, so they keep each other in memory until the listener or
    /// its element is removed or the window closes. For a [`Document`] made
    /// without an [`App`](crate::App), hold a [`WeakElement`] instead.
    pub fn on<F>(&self, event_type: &str, callback: F) -> Result<ListenerHandle, Error>
    where
        F: Fn(&Event) + 'static,
    {
        self.on_with(event_type, ListenerOptions::default(), callback)
    }

    /// Listen for `event_type` in the capture and target phases, as
    /// `addEventListener` with `capture: true`.
    pub fn on_capture<F>(&self, event_type: &str, callback: F) -> Result<ListenerHandle, Error>
    where
        F: Fn(&Event) + 'static,
    {
        self.on_with(
            event_type,
            ListenerOptions {
                capture: true,
                ..ListenerOptions::default()
            },
            callback,
        )
    }

    /// Listen for `event_type` with `options`, as `addEventListener` with
    /// `AddEventListenerOptions`: `capture`, `once` and `passive`. Each call
    /// adds a listener, since Rust closures have no identity to deduplicate;
    /// the handle is the listener's identity.
    pub fn on_with<F>(
        &self,
        event_type: &str,
        options: ListenerOptions,
        callback: F,
    ) -> Result<ListenerHandle, Error>
    where
        F: Fn(&Event) + 'static,
    {
        self.document.add_listener(
            self.handle,
            event_type,
            Listener {
                options,
                callback: Rc::new(callback),
            },
        )
    }

    /// Remove every listener of `event_type` on this element, in all phases.
    /// The web has no equivalent; [`ListenerHandle::remove`] removes one.
    pub fn remove_event(&self, event_type: &str) -> Result<(), Error> {
        self.document.remove_listeners(self.handle, event_type)
    }

    /// Remove every child of this element. Nothing is removed when one of
    /// them is the document's `html` or `body`, which refuse with
    /// [`div_engine::EngineError::RootRemoval`].
    pub fn remove_all_children(&self) -> Result<(), Error> {
        let children = self
            .document
            .with_engine(|engine| engine.children(self.handle))??;
        self.document.remove_nodes(&children)
    }

    fn control_flag(
        &self,
        get: impl FnOnce(&div_engine::ControlState) -> bool,
    ) -> Result<bool, Error> {
        self.document
            .with_engine(|engine| {
                engine
                    .control_state(self.handle)
                    .map(|state| state.is_some_and(get))
            })?
            .map_err(Into::into)
    }
}

pub(crate) fn class_tokens(classes: &str) -> impl Iterator<Item = &str> {
    classes
        .split(|ch| matches!(ch, ' ' | '\t' | '\n' | '\x0c' | '\r'))
        .filter(|token| !token.is_empty())
}

pub(crate) fn validate_class_token(class: &str) -> Result<(), Error> {
    if class.is_empty()
        || class
            .chars()
            .any(|ch| matches!(ch, ' ' | '\t' | '\n' | '\x0c' | '\r'))
    {
        Err(Error::InvalidArgument("class must be one nonempty token"))
    } else {
        Ok(())
    }
}

/// The native kind and constructor display of an HTML element, by its
/// lowercased local name.
///
/// It covers every tag GitHub's HTML sanitizer allows, as sample-markdown's
/// `markdown-tree/src/sanitize.rs` lists them (`tagNames` of hast-util-sanitize
/// 5.0.2's default schema, which follows GitHub's), and the elements the
/// browser style preset names (RFC 0004, `docs/architecture/
/// user-agent-stylesheet.md`). Flow elements are block `Div`s and phrasing
/// elements inline `Span`s, as the HTML Standard's rendering section displays
/// them; the style preset adds the rest of their default style. A valid
/// name not listed is an inline `Span`, as Blink's `HTMLUnknownElement`,
/// except the elements a browser hides by default, which stay rejected.
pub(crate) fn tag_definition(name: &str) -> Result<(ElementTag, Option<Display>), Error> {
    use ElementTag as T;
    let definition = match name {
        "div" | "main" | "nav" | "header" | "footer" | "section" | "article" | "aside" | "p"
        | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "hgroup" | "ul" | "ol" | "menu" | "hr"
        | "blockquote" | "pre" | "dl" | "dt" | "dd" | "figure" | "figcaption" | "address"
        | "search" | "center" => (T::Div, None),
        "li" => (T::Div, Some(Display::ListItem)),
        "span" | "a" | "label" | "strong" | "em" | "small" | "b" | "i" | "u" | "s" | "strike"
        | "tt" | "code" | "kbd" | "samp" | "var" | "sub" | "sup" | "q" | "del" | "ins" | "mark"
        | "abbr" | "cite" | "dfn" | "time" | "data" | "bdi" | "bdo" | "picture" | "source"
        | "output" => (T::Span, None),
        // Hidden by default (15.3.1 "Hidden elements"), with no behavior to
        // keep: Chromium 147's computed `display` for each is `none`.
        "rp" | "basefont" | "noembed" | "noframes" | "param" => (T::Span, Some(Display::None)),
        // Hidden, and the suggestions of the text fields whose `list` names
        // it (div-engine `datalist.rs`).
        "datalist" => (T::Span, Some(Display::None)),
        "br" => (T::Break, None),
        "wbr" => (T::WordBreak, None),
        "ruby" => (T::Ruby, None),
        "rt" => (T::RubyText, None),
        "table" => (T::Table, None),
        "caption" => (T::TableCaption, None),
        "colgroup" => (T::TableColumnGroup, None),
        "col" => (T::TableColumn, None),
        "thead" => (T::TableHead, None),
        "tbody" => (T::TableBody, None),
        "tfoot" => (T::TableFoot, None),
        "tr" => (T::TableRow, None),
        "td" => (T::TableCell, None),
        "th" => (T::TableHeaderCell, None),
        "img" => (T::Image, None),
        "canvas" => (T::Canvas, None),
        "svg" => (T::Svg, None),
        "iframe" => (T::IFrame, None),
        "object" => (T::Object, None),
        "audio" => (T::Audio, None),
        "video" => (T::Video, None),
        "input" => (T::Input, None),
        "button" => (T::Button, None),
        "meter" => (T::Meter, None),
        "progress" => (T::Progress, None),
        "fieldset" => (T::Fieldset, None),
        "legend" => (T::Legend, None),
        "details" => (T::Details, None),
        "summary" => (T::Summary, None),
        "textarea" => (T::TextArea, None),
        "select" => (T::Select, None),
        "option" => (T::Option, None),
        "optgroup" => (T::OptGroup, None),
        "form" => (T::Form, None),
        "embed" => (T::Embed, None),
        // A dialog is a `Div` the engine knows by its local name (RFC 0015):
        // its state, the top layer and its UA rules.
        "dialog" => (T::Div, None),
        // The HTML Standard hides these by default (15.3.1 "Hidden elements")
        // and gives them behavior Div does not have yet; they stay rejected
        // rather than become inert look-alikes.
        "area" | "base" | "head" | "link" | "meta" | "script" | "style" | "template" | "title"
        | "noscript" => return Err(Error::UnknownTag(name.to_owned())),
        // Every document is made with its `html` and `body` elements
        // ([`Document::document_element`], [`Document::body`]). Layout and
        // paint treat every `Html` and `Body` node as the document's, so
        // content cannot create another one.
        "html" | "body" => return Err(Error::UnknownTag(name.to_owned())),
        _ if div_dom::is_valid_element_name(name) => (T::Span, None),
        _ => return Err(Error::UnknownTag(name.to_owned())),
    };
    Ok(definition)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{EventPhase, Modifiers, MouseButton, MouseEventType};
    use div_style::{AnimationOptions, FillMode, Keyframes, Overflow, OverflowClipBox};
    use std::cell::{Cell, RefCell};

    /// `tagNames` of sample-markdown's sanitizer (`markdown-tree/src/
    /// sanitize.rs`, hast-util-sanitize 5.0.2's default schema, which follows
    /// GitHub's).
    const SANITIZER_TAGS: &[&str] = &[
        "a",
        "b",
        "blockquote",
        "br",
        "code",
        "dd",
        "del",
        "details",
        "div",
        "dl",
        "dt",
        "em",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "hr",
        "i",
        "img",
        "input",
        "ins",
        "kbd",
        "li",
        "ol",
        "p",
        "picture",
        "pre",
        "q",
        "rp",
        "rt",
        "ruby",
        "s",
        "samp",
        "section",
        "source",
        "span",
        "strike",
        "strong",
        "sub",
        "summary",
        "sup",
        "table",
        "tbody",
        "td",
        "tfoot",
        "th",
        "thead",
        "tr",
        "tt",
        "ul",
        "var",
    ];

    #[test]
    fn every_sanitizer_tag_is_created_with_its_local_name() {
        let document = Document::new(200, 100).unwrap();
        for &tag in SANITIZER_TAGS {
            let element = Element::create(&document, tag).unwrap_or_else(|e| panic!("{tag}: {e}"));
            assert_eq!(element.local_name().unwrap().as_deref(), Some(tag));
            // Names are kept in lowercase, as an HTML document's createElement keeps them.
            let upper = Element::create(&document, &tag.to_ascii_uppercase()).unwrap();
            assert_eq!(upper.local_name().unwrap().as_deref(), Some(tag));
        }
    }

    #[test]
    fn named_elements_keep_their_html_kind_and_display() {
        let document = Document::new(200, 100).unwrap();
        let display = |element: &Element| element.computed_style().unwrap().display;
        for tag in [
            "p",
            "h1",
            "blockquote",
            "pre",
            "dl",
            "dd",
            "figure",
            "address",
        ] {
            let element = Element::create(&document, tag).unwrap();
            document.body().append_child(&element).unwrap();
            assert_eq!(element.kind().unwrap(), ElementTag::Div, "{tag}");
            assert_eq!(display(&element), Display::Block, "{tag}");
        }
        for tag in [
            "code", "kbd", "sub", "sup", "del", "b", "i", "s", "mark", "abbr",
        ] {
            let element = Element::create(&document, tag).unwrap();
            document.body().append_child(&element).unwrap();
            assert_eq!(element.kind().unwrap(), ElementTag::Span, "{tag}");
            assert_eq!(display(&element), Display::Inline, "{tag}");
        }
        let item = Element::create(&document, "li").unwrap();
        document.body().append_child(&item).unwrap();
        assert_eq!(display(&item), Display::ListItem);
        // Hidden by default, as in Chromium 147, but an author can show them.
        for tag in ["rp", "basefont", "noembed", "noframes", "param"] {
            let element = Element::create(&document, tag).unwrap();
            document.body().append_child(&element).unwrap();
            assert_eq!(display(&element), Display::None, "{tag}");
            element.set_display(Display::Inline).unwrap();
            assert_eq!(display(&element), Display::Inline, "{tag}");
        }
    }

    #[test]
    fn other_valid_names_are_unknown_inline_elements() {
        let document = Document::new(200, 100).unwrap();
        // Chromium 147 accepts each of these names.
        for tag in [
            "x-widget",
            "acronym",
            "marquee",
            "x!",
            "_",
            ":",
            "_x-.:_9\u{e9}",
            "\u{e9}x",
        ] {
            let element = Element::create(&document, tag).unwrap();
            document.body().append_child(&element).unwrap();
            assert_eq!(element.kind().unwrap(), ElementTag::Span, "{tag}");
            assert_eq!(element.local_name().unwrap().as_deref(), Some(tag));
            assert_eq!(element.computed_style().unwrap().display, Display::Inline);
        }
        // Names Chromium 147 rejects, elements with behavior Div does not
        // have yet, and the document's own root and body.
        for tag in [
            "", "1x", "a b", "a/b", "x>", "x\0", "_x!", "_x y", "-x", "script", "style",
            "template", "head", "html", "body",
        ] {
            assert!(
                matches!(Element::create(&document, tag), Err(Error::UnknownTag(_))),
                "{tag:?}"
            );
        }
    }

    #[test]
    fn native_edit_commands_dispatch_after_borrows_and_preserve_graphemes() {
        use crate::{EditCommand, TextDirection, TextUnit};

        let document = Document::new(200, 100).unwrap();
        let input = Element::create(&document, "input").unwrap();
        let button = Element::create(&document, "button").unwrap();
        let label = Element::create(&document, "div").unwrap();
        document.body().append_child(&input).unwrap();
        document.body().append_child(&button).unwrap();
        document.body().append_child(&label).unwrap();
        input.set_control_value("á👩‍💻z").unwrap();
        let owned_value = input.control_value().unwrap();
        let observed = Rc::new(RefCell::new(Vec::new()));
        let callbacks = observed.clone();
        let weak_label = label.downgrade();
        input
            .on("input", move |event| {
                let target = event.target().unwrap();
                let value = target.control_value().unwrap().unwrap();
                weak_label.upgrade().unwrap().set_text(&value).unwrap();
                callbacks.borrow_mut().push(value);
            })
            .unwrap();
        let weak_input = input.downgrade();
        button
            .on("click", move |_| {
                weak_input
                    .upgrade()
                    .unwrap()
                    .edit_text(EditCommand::Delete {
                        direction: TextDirection::Backward,
                        unit: TextUnit::Grapheme,
                    })
                    .unwrap();
            })
            .unwrap();
        button.click().unwrap();
        assert_eq!(input.control_value().unwrap().as_deref(), Some("á👩‍💻"));
        input.edit_text(EditCommand::Undo).unwrap();
        input.edit_text(EditCommand::Redo).unwrap();
        assert_eq!(&*observed.borrow(), &["á👩‍💻", "á👩‍💻z", "á👩‍💻"]);
        assert_eq!(label.text_content().unwrap(), "á👩‍💻");
        assert_eq!(owned_value.as_deref(), Some("á👩‍💻z"));
        input.edit_text(EditCommand::SelectAll).unwrap();
        assert_eq!(input.selection().unwrap(), Some((0, "á👩‍💻".len())));
        input.set_selection(0, 0).unwrap();
        input
            .edit_text(EditCommand::Move {
                direction: TextDirection::Forward,
                unit: TextUnit::Grapheme,
                extend: true,
            })
            .unwrap();
        assert_eq!(input.selection().unwrap(), Some((0, "á".len())));
        assert_eq!(observed.borrow().len(), 3);
        let weak = input.downgrade();
        drop(input);
        drop(button);
        drop(label);
        drop(document);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn native_edit_commands_enforce_readonly_disabled_and_handle_lifetimes() {
        use crate::{EditCommand, TextDirection, TextUnit};

        let document = Document::new(100, 100).unwrap();
        let input = Element::create(&document, "input").unwrap();
        document.body().append_child(&input).unwrap();
        input.set_control_value("é👍z").unwrap();
        input.set_attribute("readonly", "").unwrap();
        input.edit_text(EditCommand::SelectAll).unwrap();
        assert_eq!(input.selection().unwrap(), Some((0, "é👍z".len())));
        let delete = EditCommand::Delete {
            direction: TextDirection::Backward,
            unit: TextUnit::Grapheme,
        };
        assert!(matches!(
            input.edit_text(delete),
            Err(Error::Engine(div_engine::EngineError::NotEditable))
        ));
        assert_eq!(input.control_value().unwrap().as_deref(), Some("é👍z"));
        input.set_attribute("disabled", "").unwrap();
        assert!(input.edit_text(EditCommand::SelectAll).is_err());
        let ordinary = Element::create(&document, "div").unwrap();
        assert!(ordinary.edit_text(delete).is_err());
        input.remove().unwrap();
        assert!(input.edit_text(delete).is_err());
    }

    #[test]
    fn native_edit_commands_and_keyboard_defaults_share_control_state_and_events() {
        use crate::{EditCommand, KeyEventType, TextDirection, TextUnit};

        let document = Document::new(200, 100).unwrap();
        for tag in ["input", "textarea"] {
            let direct = Element::create(&document, tag).unwrap();
            let keyboard = Element::create(&document, tag).unwrap();
            for element in [&direct, &keyboard] {
                document.body().append_child(element).unwrap();
                element.set_control_value("á👩‍💻z").unwrap();
            }
            let direct_events = Rc::new(Cell::new(0));
            let keyboard_events = Rc::new(Cell::new(0));
            for (element, counter) in [(&direct, &direct_events), (&keyboard, &keyboard_events)] {
                let counter = counter.clone();
                element
                    .on("input", move |_| counter.set(counter.get() + 1))
                    .unwrap();
            }
            keyboard.focus().unwrap();
            for (command, code, key, modifiers) in [
                (
                    EditCommand::Delete {
                        direction: TextDirection::Backward,
                        unit: TextUnit::Grapheme,
                    },
                    8,
                    "Backspace",
                    Modifiers::NONE,
                ),
                (EditCommand::Undo, 90, "z", Modifiers::CTRL),
                (EditCommand::Redo, 89, "y", Modifiers::CTRL),
                (EditCommand::SelectAll, 65, "a", Modifiers::CTRL),
            ] {
                direct.edit_text(command).unwrap();
                document
                    .dispatch_key_event(KeyEventType::Down, code, Some(key), modifiers)
                    .unwrap();
                assert_eq!(
                    direct.control_value().unwrap(),
                    keyboard.control_value().unwrap()
                );
                assert_eq!(direct.selection().unwrap(), keyboard.selection().unwrap());
                assert_eq!(direct_events.get(), keyboard_events.get());
            }
            assert_eq!(direct_events.get(), 3);
        }
    }

    #[test]
    fn native_replaced_elements_use_chromium_host_clip_defaults() {
        let document = Document::new(100, 100).unwrap();
        // Recorded in tests/fidelity/fixtures/replaced-and-textarea-computed-v1;
        // an `object` starts clipped with an image and with fallback content.
        for tag in ["img", "canvas", "video", "iframe", "embed", "object"] {
            let element = Element::create(&document, tag).unwrap();
            let style = element.computed_style().unwrap();
            assert_eq!(style.overflow_x, Overflow::Clip, "{tag}");
            assert_eq!(style.overflow_y, Overflow::Clip, "{tag}");
            assert_eq!(
                style.overflow_clip_box,
                OverflowClipBox::ContentBox,
                "{tag}"
            );
        }

        let image = Element::create(&document, "img").unwrap();
        image.set_overflow_x(Overflow::Scroll).unwrap();
        assert_eq!(image.computed_style().unwrap().overflow_x, Overflow::Scroll);
        // CSS Overflow 3, section 3.1: `clip` computes to `hidden` once the
        // other axis scrolls.
        assert_eq!(image.computed_style().unwrap().overflow_y, Overflow::Hidden);
        assert_eq!(
            Element::create(&document, "div")
                .unwrap()
                .computed_style()
                .unwrap()
                .overflow_x,
            Overflow::Visible
        );
    }

    #[test]
    fn native_svg_viewport_bounds_survive_decoration_mutation_and_cloning() {
        let document = Document::new(100, 100).unwrap();
        let svg = Element::create(&document, "svg").unwrap();
        svg.set_width(crate::typed_style::LengthValue::px(80.0))
            .unwrap();
        svg.set_height(crate::typed_style::LengthValue::px(60.0))
            .unwrap();
        document.body().append_child(&svg).unwrap();
        let foreign = Element::create(&document, "foreignObject").unwrap();
        foreign
            .set_width(crate::typed_style::LengthValue::px(1.0))
            .unwrap();
        foreign
            .set_height(crate::typed_style::LengthValue::px(1.0))
            .unwrap();
        svg.append_child(&foreign).unwrap();
        let bounds = foreign.bounding_rect().unwrap().unwrap();
        foreign.set_border_left_width(3).unwrap();
        foreign
            .set_border_left_style(div_style::BorderStyle::Double)
            .unwrap();
        foreign
            .set_padding(crate::typed_style::Edges::all(
                crate::typed_style::LengthValue::px(2.0),
            ))
            .unwrap();
        assert_eq!(foreign.bounding_rect().unwrap().unwrap(), bounds);
        foreign
            .set_box_sizing(div_style::BoxSizing::BorderBox)
            .unwrap();
        assert_eq!(foreign.bounding_rect().unwrap().unwrap(), bounds);
        let clone = foreign.clone_subtree().unwrap();
        foreign.detach().unwrap();
        svg.append_child(&clone).unwrap();
        assert_eq!(clone.bounding_rect().unwrap().unwrap(), bounds);
        clone
            .set_width(crate::typed_style::LengthValue::px(8.0))
            .unwrap();
        let changed = clone.bounding_rect().unwrap().unwrap();
        assert_eq!((changed.width, changed.height), (8.0, 1.0));
    }

    #[test]
    fn typed_animation_uses_manual_clock_and_dispatches_events() {
        let document = Document::new(100, 100).unwrap();
        let element = Element::create(&document, "div").unwrap();
        document.body().append_child(&element).unwrap();
        let ended = Rc::new(Cell::new(false));
        let observed = ended.clone();
        element
            .on("animationend", move |_| observed.set(true))
            .unwrap();
        let animation = element
            .animate(
                StyleProperty::Opacity,
                Keyframes::from_values(0.0_f32, 1.0_f32),
                AnimationOptions {
                    duration_ms: 100.0,
                    fill: FillMode::Both,
                    ..AnimationOptions::default()
                },
            )
            .unwrap();
        document.advance_time(50.0).unwrap();
        assert_eq!(
            document.animation_state(animation).unwrap().current_time_ms,
            50.0
        );
        document.advance_time(100.0).unwrap();
        assert!(ended.get());
        assert_eq!(document.drain_animation_events().unwrap().len(), 2);
    }

    #[test]
    fn animation_events_that_nobody_takes_are_bounded() {
        let document = Document::new(100, 100).unwrap();
        let element = Element::create(&document, "div").unwrap();
        document.body().append_child(&element).unwrap();
        element
            .animate(
                StyleProperty::Opacity,
                Keyframes::from_values(0.0_f32, 1.0_f32),
                AnimationOptions {
                    duration_ms: 1.0,
                    iterations: div_style::IterationCount::Infinite,
                    ..AnimationOptions::default()
                },
            )
            .unwrap();
        document.advance_time(1.0).unwrap();
        let events = document.drain_animation_events().unwrap();
        // As if the app had run for hours: one event for each frame.
        let earlier = events.iter().cycle().take(200_000).copied();
        document.inner.animation_events.borrow_mut().extend(earlier);
        document.advance_time(2.0).unwrap();
        let kept = document.drain_animation_events().unwrap();
        assert_eq!(kept.len(), div_engine::ANIMATION_EVENT_QUEUE_LIMIT);
        assert_eq!(kept.last().unwrap().iteration, 2);
    }

    #[test]
    fn stale_weak_and_cross_document_handles_are_safe() {
        let a = Document::new(100, 100).unwrap();
        let b = Document::new(100, 100).unwrap();
        let parent = a.body();
        let child = Element::create(&a, "div").unwrap();
        parent.append_child(&child).unwrap();
        let weak = child.downgrade();
        child.remove().unwrap();
        assert!(weak.upgrade().is_none());

        let foreign = Element::create(&b, "div").unwrap();
        assert!(parent.append_child(&foreign).is_err());
    }

    #[test]
    fn cloned_subtree_keeps_native_content_but_has_independent_handles() {
        let document = Document::new(100, 100).unwrap();
        let original = Element::create(&document, "div").unwrap();
        original.set_id("original").unwrap();
        original
            .set_property(
                StyleProperty::Width,
                div_style::LengthValue::px(42.0).into(),
            )
            .unwrap();
        let input = Element::create(&document, "input").unwrap();
        input.set_attribute("type", "text").unwrap();
        input.set_control_value("edited").unwrap();
        original.append_child(&input).unwrap();
        document.body().append_child(&original).unwrap();

        let clone = original.clone_subtree().unwrap();
        assert!(clone.parent().unwrap().is_none());
        assert_eq!(
            clone.get_attribute("id").unwrap().as_deref(),
            Some("original")
        );
        let cloned_input = clone.first_child().unwrap().unwrap();
        assert_eq!(
            cloned_input.control_value().unwrap().as_deref(),
            Some("edited")
        );
        assert_eq!(
            document
                .with_engine(|engine| engine.computed_style(clone.handle).unwrap().width)
                .unwrap(),
            document
                .with_engine(|engine| engine.computed_style(original.handle).unwrap().width)
                .unwrap()
        );

        cloned_input.set_control_value("copy").unwrap();
        clone
            .set_property(
                StyleProperty::Width,
                div_style::LengthValue::px(24.0).into(),
            )
            .unwrap();
        clone.set_id("copy").unwrap();
        document.body().append_child(&clone).unwrap();
        assert_eq!(input.control_value().unwrap().as_deref(), Some("edited"));
        assert_ne!(
            document
                .with_engine(|engine| engine.computed_style(clone.handle).unwrap().width)
                .unwrap(),
            document
                .with_engine(|engine| engine.computed_style(original.handle).unwrap().width)
                .unwrap()
        );
        assert_eq!(
            original.get_attribute("id").unwrap().as_deref(),
            Some("original")
        );
        assert!(document.element_by_id("copy").unwrap().is_some());
        original.remove().unwrap();
        assert!(original.clone_subtree().is_err());
        assert_eq!(
            cloned_input.control_value().unwrap().as_deref(),
            Some("copy")
        );
    }

    #[test]
    fn events_capture_target_and_bubble_without_reentrant_borrows() {
        let document = Document::new(100, 100).unwrap();
        let root = document.body();
        let button = Element::create(&document, "button").unwrap();
        root.append_child(&button).unwrap();
        button
            .set_property(
                StyleProperty::Width,
                div_style::LengthValue::px(40.0).into(),
            )
            .unwrap();
        button
            .set_property(
                StyleProperty::Height,
                div_style::LengthValue::px(40.0).into(),
            )
            .unwrap();

        let trace = Rc::new(RefCell::new(Vec::new()));
        let capture_trace = trace.clone();
        root.on_capture("click", move |event| {
            capture_trace.borrow_mut().push(event.phase().unwrap());
        })
        .unwrap();
        let target_trace = trace.clone();
        let button_for_callback = button.clone();
        button
            .on("click", move |event| {
                target_trace.borrow_mut().push(event.phase().unwrap());
                button_for_callback
                    .set_attribute("data-clicked", "true")
                    .unwrap();
            })
            .unwrap();
        let bubble_trace = trace.clone();
        root.on("click", move |event| {
            bubble_trace.borrow_mut().push(event.phase().unwrap());
        })
        .unwrap();

        for kind in [MouseEventType::Down, MouseEventType::Up] {
            document
                .dispatch_mouse_event(kind, 10.0, 10.0, MouseButton::Main, Modifiers::NONE)
                .unwrap();
        }
        assert_eq!(
            *trace.borrow(),
            vec![EventPhase::Capture, EventPhase::Target, EventPhase::Bubble]
        );
        assert_eq!(
            button.get_attribute("data-clicked").unwrap().as_deref(),
            Some("true")
        );
    }
}

#[cfg(test)]
mod native_node_query_guards {
    use super::*;
    #[cfg(feature = "ffi-integration")]
    use std::cell::RefCell;

    #[test]
    fn connectivity_checks_the_whole_ancestor_chain_without_layout_or_focus_work() {
        let document = Document::new(160, 100).unwrap();
        let root = document.body();
        let parent = Element::create(&document, "div").unwrap();
        let child = Element::create(&document, "input").unwrap();
        parent.append_child(&child).unwrap();
        assert!(root.is_connected().unwrap());
        assert!(!parent.is_connected().unwrap());
        assert!(!child.is_connected().unwrap());
        root.append_child(&parent).unwrap();
        child.focus().unwrap();
        document
            .with_engine_mut(|engine| {
                engine.scene()?;
                // Leave a pending Engine-only mutation. Pure node queries must
                // neither run layout nor settle focus on behalf of the app.
                engine.set_attribute(child.handle, "disabled", "")
            })
            .unwrap();
        let before = document
            .with_engine(|engine| (engine.stats(), engine.focused()))
            .unwrap();
        assert!(parent.is_connected().unwrap());
        assert!(child.is_connected().unwrap());
        assert!(child.is_same_node(&child.clone()).unwrap());
        assert_eq!(
            before,
            document
                .with_engine(|engine| (engine.stats(), engine.focused()))
                .unwrap()
        );
        parent.detach().unwrap();
        assert!(!parent.is_connected().unwrap());
        assert!(!child.is_connected().unwrap());
        root.append_child(&parent).unwrap();
        assert!(child.is_connected().unwrap());
    }

    #[test]
    fn native_node_identity_distinguishes_aliases_siblings_documents_and_stale_nodes() {
        let document = Document::new(64, 64).unwrap();
        let a = Element::create(&document, "div").unwrap();
        let b = Element::create(&document, "div").unwrap();
        let other = Document::new(64, 64).unwrap();
        assert!(a.is_same_node(&a.clone()).unwrap());
        assert!(!a.is_same_node(&b).unwrap());
        assert!(!document.body().is_same_node(&other.body()).unwrap());
        a.remove().unwrap();
        let replacement = Element::create(&document, "div").unwrap();
        for result in [
            a.is_connected(),
            a.is_same_node(&replacement),
            replacement.is_same_node(&a),
        ] {
            assert!(matches!(
                result,
                Err(Error::Engine(div_engine::EngineError::StaleHandle))
            ));
        }
    }

    #[test]
    fn contains_is_inclusive_and_follows_the_parent_chain() {
        let document = Document::new(64, 64).unwrap();
        let body = document.body();
        let outer = Element::create(&document, "div").unwrap();
        let inner = Element::create(&document, "span").unwrap();
        let sibling = Element::create(&document, "div").unwrap();
        body.append_child(&outer).unwrap();
        outer.append_child(&inner).unwrap();
        body.append_child(&sibling).unwrap();

        assert!(outer.contains(&outer).unwrap(), "inclusive, as the DOM");
        assert!(outer.contains(&inner.clone()).unwrap());
        assert!(body.contains(&inner).unwrap());
        assert!(!inner.contains(&outer).unwrap());
        assert!(!outer.contains(&sibling).unwrap());
        assert!(!sibling.contains(&inner).unwrap());

        // A detached subtree keeps its own relations.
        outer.detach().unwrap();
        assert!(outer.contains(&inner).unwrap());
        assert!(!body.contains(&inner).unwrap());

        let other = Document::new(64, 64).unwrap();
        assert!(!other.body().contains(&inner).unwrap());
        assert!(!inner.contains(&other.body()).unwrap());

        inner.remove().unwrap();
        for result in [outer.contains(&inner), inner.contains(&outer)] {
            assert!(matches!(
                result,
                Err(Error::Engine(div_engine::EngineError::StaleHandle))
            ));
        }
    }

    #[test]
    fn native_node_queries_reject_conflicting_engine_borrows() {
        let document = Document::new(64, 64).unwrap();
        let root = document.body();
        let held = document.inner.engine.borrow_mut();
        assert!(matches!(root.is_connected(), Err(Error::ReentrantMutation)));
        assert!(matches!(
            root.is_same_node(&root),
            Err(Error::ReentrantMutation)
        ));
        drop(held);
        assert!(root.is_connected().unwrap());
    }

    #[cfg(feature = "ffi-integration")]
    #[test]
    fn native_node_identity_survives_independent_facade_wrappers_of_one_engine() {
        let engine = Rc::new(RefCell::new(
            div_engine::Engine::new(
                crate::ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap(),
            )
            .unwrap(),
        ));
        let first = Document::from_shared_engine(engine.clone()).unwrap();
        let second = Document::from_shared_engine(engine).unwrap();
        assert!(first.body().is_same_node(&second.body()).unwrap());
        assert!(first
            .document_element()
            .is_same_node(&second.document_element())
            .unwrap());
    }

    /// A document over a shared engine (the C API's) has the same `html` and
    /// `body` as a native one, with the same guards (RFC 0022, "The C API").
    #[cfg(feature = "ffi-integration")]
    #[test]
    fn a_shared_engine_document_has_html_and_body() {
        let engine = Rc::new(RefCell::new(
            div_engine::Engine::new(
                crate::ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap(),
            )
            .unwrap(),
        ));
        let document = Document::from_shared_engine(engine).unwrap();
        let html = document.document_element();
        let body = document.body();
        assert_eq!(html.local_name().unwrap(), Some("html".to_owned()));
        assert_eq!(body.local_name().unwrap(), Some("body".to_owned()));
        assert!(html.parent().unwrap().is_none());
        assert!(body.parent().unwrap().unwrap().is_same_node(&html).unwrap());
        let child = Element::create(&document, "div").unwrap();
        body.append_child(&child).unwrap();
        assert!(child
            .parent()
            .unwrap()
            .unwrap()
            .is_same_node(&body)
            .unwrap());
        assert!(html.set_text("text").is_err());
        assert!(body.remove().is_err());
        assert!(body.clone_subtree().is_err());
        body.set_text("text").unwrap();
        assert_eq!(body.text_content().unwrap(), "text");
    }
}
