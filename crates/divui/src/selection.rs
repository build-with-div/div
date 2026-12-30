//! The selection of the page's text, as `getSelection()` gives it.
//!
//! The user selects with the mouse (a drag, a double or triple click,
//! Shift+click), with Ctrl+A and with Shift and the arrow keys, and copies
//! with Ctrl+C. `user-select` says what can be selected and `::selection`
//! rules colour it. The text of `<input>` and `<textarea>` has a selection of
//! its own ([`Element::set_selection`]).
//!
//! ```no_run
//! use div::prelude::*;
//!
//! # fn main() -> Result<(), Error> {
//! let app = App::builder().title("Selection").build()?;
//!
//! // What the user selects, as they select it.
//! let selection = app.document().selection();
//! let selected = create_signal(String::new());
//! let changed = selection.clone();
//! app.document().on("selectionchange", move |_| {
//!     selected.set(changed.text().unwrap_or_default());
//! })?;
//!
//! // A button that selects a whole paragraph.
//! let paragraph = create_node_ref();
//! app.run(move || view! {
//!     <div>
//!         <p ref={paragraph}>"Select me, with the mouse or the button."</p>
//!         <button on:click={move |_| {
//!             if let Some(paragraph) = paragraph.get() {
//!                 selection.select_all_children(&paragraph).unwrap();
//!             }
//!         }}>"Select the paragraph"</button>
//!         <p>{selected.get()}</p>
//!     </div>
//! })?;
//! # Ok(())
//! # }
//! ```
//!
//! Offsets in text are bytes, as everywhere in Div, and not the UTF-16 units
//! of the DOM.

use crate::clipboard::ClipboardContent;
use crate::document::Document;
use crate::element::Element;
use crate::events::{Event, Modifiers, MouseButton};
use crate::node::Node;
use crate::style::Error;
use div_dom::FormControlRole;
use div_engine::{
    EditCommand, Engine, FocusOrigin, HostMove, HostMovePlan, NodeHandle, PagePoint, SelectionMove,
};

/// What a [`Selection`] holds (DOM `Selection.type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionType {
    /// Nothing, not even a place.
    None,
    /// A place without text, as after a click.
    Caret,
    /// Text or elements.
    Range,
}

/// An end of a selection.
#[derive(Debug, Clone)]
pub struct SelectionPoint {
    /// The text node or element the end is in.
    pub node: Node,
    /// The byte offset in the text, or the number of the element's children
    /// before the end.
    pub offset: usize,
}

/// The selection of a document's text. See the [module](self).
#[derive(Clone)]
pub struct Selection {
    document: Document,
}

impl Document {
    /// The selection of the page's text (`document.getSelection()`).
    pub fn selection(&self) -> Selection {
        Selection {
            document: self.clone(),
        }
    }

    /// The focused `<input>` or `<textarea>` with text.
    pub(crate) fn focused_text_control(&self) -> Result<Option<NodeHandle>, Error> {
        self.with_engine(|engine| {
            engine
                .focused()
                .filter(|focused| is_text_control(engine, *focused))
        })
    }

    pub(crate) fn queue_page_selection_change(&self) -> Result<(), Error> {
        if self.with_engine_mut(|engine| Ok(engine.take_page_selection_change()))? {
            let document = self.with_engine(Engine::root)?;
            self.inner
                .selection_tasks
                .schedule(document, false, true, false)?;
        }
        Ok(())
    }

    /// Send `selectstart`. Whether the selection may begin.
    fn may_start_selection(&self, target: NodeHandle) -> Result<bool, Error> {
        let event = Event::keyboard("selectstart", 0, None, Modifiers::NONE);
        self.dispatch_to(target, &event)?;
        Ok(!event.default_prevented())
    }

    /// The default action of a mouse button's press on the page's text.
    pub(crate) fn press_page_text(
        &self,
        target: NodeHandle,
        point: (f32, f32),
        clicks: u32,
        modifiers: Modifiers,
        button: Option<MouseButton>,
    ) -> Result<(), Error> {
        if !self.target_is_live(target)? {
            return Ok(());
        }
        let extend = modifiers.contains(Modifiers::SHIFT);
        let primary = button == Some(MouseButton::Main);
        let press = self.with_engine_mut(|engine| {
            if button == Some(MouseButton::Secondary) {
                engine.context_page_press(target, point)
            } else {
                engine.page_press(target, point, clicks, extend, primary)
            }
        })?;
        let Some(press) = press else {
            // A field takes the selection to its own text.
            return self.with_engine_mut(|engine| {
                if is_text_control(engine, target) {
                    engine.clear_page_selection();
                }
                Ok(())
            });
        };
        if let Some(target) = press.select_start {
            if !self.may_start_selection(target)? {
                return Ok(());
            }
        }
        self.with_engine_mut(|engine| {
            engine.commit_page_press(&press);
            Ok(())
        })
    }

    pub(crate) fn drag_page_text(&self, x: f32, y: f32) -> Result<(), Error> {
        if self.with_engine(Engine::is_selecting_page)? {
            self.with_engine_mut(|engine| engine.drag_page_selection(x, y))?;
        }
        Ok(())
    }

    pub(crate) fn release_page_text(&self) -> Result<(), Error> {
        self.with_engine_mut(|engine| {
            engine.release_page_selection();
            Ok(())
        })
    }

    /// Ctrl+A: everything in the focused field or editing host, or else on
    /// the page.
    pub(crate) fn select_all(&self) -> Result<(), Error> {
        if self.focused_text_control()?.is_some() {
            return self.edit_focused(EditCommand::SelectAll);
        }
        if let Some(host) = self.focused_editing_host()? {
            let plan = self.with_engine_mut(|engine| engine.plan_select_host(host))?;
            // An empty host has nothing to select.
            return plan.map_or(Ok(()), |plan| self.select_in_host(plan).map(|_| ()));
        }
        let target = match self.with_engine(Engine::focused)? {
            Some(focused) => focused,
            None => self.body().handle,
        };
        if self.may_start_selection(target)? {
            self.with_engine_mut(Engine::select_page)?;
        }
        Ok(())
    }

    /// Select what a key found in an editing host, unless a `selectstart`
    /// listener refuses. Whether anything moved.
    fn select_in_host(&self, plan: HostMovePlan) -> Result<bool, Error> {
        if let Some(start) = plan.select_start {
            let target = self.with_engine(|engine| {
                Ok::<_, div_engine::EngineError>(if engine.is_authored_element(start)? {
                    start
                } else {
                    engine.parent(start)?.unwrap_or(start)
                })
            })??;
            if !self.may_start_selection(target)? {
                return Ok(false);
            }
        }
        self.with_engine_mut(|engine| engine.commit_host_move(&plan))?;
        Ok(plan.changes)
    }

    /// Arrows, Home, End, Page Up and Page Down in the focused editing host.
    /// They move its caret and leave the page alone, except that a page key
    /// with nowhere to go scrolls.
    pub(crate) fn host_caret_key(
        &self,
        host: NodeHandle,
        key_code: i32,
        key: &str,
        modifiers: Modifiers,
    ) -> Result<bool, Error> {
        if modifiers.contains(Modifiers::ALT) || modifiers.contains(Modifiers::META) {
            return Ok(false);
        }
        let control = modifiers.contains(Modifiers::CTRL);
        let with_control = |plain, other| if control { other } else { plain };
        let across = with_control(HostMove::Character, HostMove::Word);
        let down = with_control(HostMove::Line, HostMove::Paragraph);
        let edge = with_control(HostMove::LineEdge, HostMove::Document);
        let keys = [
            (37, "arrowleft", across, false),
            (39, "arrowright", across, true),
            (38, "arrowup", down, false),
            (40, "arrowdown", down, true),
            (36, "home", edge, false),
            (35, "end", edge, true),
            (33, "pageup", HostMove::Page, false),
            (34, "pagedown", HostMove::Page, true),
        ];
        let Some((_, _, to, forward)) = keys
            .into_iter()
            .find(|(code, name, ..)| key_code == *code || key.eq_ignore_ascii_case(name))
        else {
            return Ok(false);
        };
        let page = to == HostMove::Page;
        if page && control {
            return Ok(false);
        }
        let extend = modifiers.contains(Modifiers::SHIFT);
        let moved = self.move_in_host(host, to, forward, extend)?;
        Ok(moved || !page)
    }

    /// Move the caret of an editing host. Whether it moved.
    pub(crate) fn move_in_host(
        &self,
        host: NodeHandle,
        to: HostMove,
        forward: bool,
        extend: bool,
    ) -> Result<bool, Error> {
        let plan =
            self.with_engine_mut(|engine| engine.plan_host_move(host, to, forward, extend))?;
        match plan {
            Some(plan) => self.select_in_host(plan),
            None => Ok(false),
        }
    }

    /// Put the page's selected text on the clipboard, with its formatting.
    pub(crate) fn copy_page_text(&self) -> Result<(), Error> {
        if self.with_engine(Engine::page_selection)?.is_none() {
            return Ok(());
        }
        let content = self.selected_content()?;
        if content.is_empty() {
            return Ok(());
        }
        self.set_clipboard_content(content)
    }

    /// The page's selection as the clipboard takes it, or nothing.
    pub(crate) fn selected_content(&self) -> Result<ClipboardContent, Error> {
        let (text, html) = self.with_engine_mut(|engine| {
            Ok((
                engine.page_selection_text(true)?,
                engine.page_selection_html()?,
            ))
        })?;
        if text.is_empty() {
            return Ok(ClipboardContent::default());
        }
        Ok(ClipboardContent {
            text: Some(text),
            html,
            ..ClipboardContent::default()
        })
    }

    /// Shift with a caret key moves the end of a selection. Whether it did.
    pub(crate) fn extend_page_selection(
        &self,
        key_code: i32,
        key: &str,
        modifiers: Modifiers,
    ) -> Result<bool, Error> {
        let other = modifiers.contains(Modifiers::ALT) || modifiers.contains(Modifiers::META);
        if !modifiers.contains(Modifiers::SHIFT)
            || other
            || self.focused_text_control()?.is_some()
            || self.with_engine(Engine::page_selection)?.is_none()
        {
            return Ok(false);
        }
        let control = modifiers.contains(Modifiers::CTRL);
        let across = if control {
            SelectionMove::Word
        } else {
            SelectionMove::Character
        };
        let edge = if control {
            SelectionMove::Document
        } else {
            SelectionMove::LineEdge
        };
        let is = |code: i32, name: &str| key_code == code || key.eq_ignore_ascii_case(name);
        let keys = [
            (37, "arrowleft", across, false),
            (39, "arrowright", across, true),
            (38, "arrowup", SelectionMove::Line, false),
            (40, "arrowdown", SelectionMove::Line, true),
            (36, "home", edge, false),
            (35, "end", edge, true),
        ];
        let Some((_, _, step, forward)) =
            keys.into_iter().find(|(code, name, _, _)| is(*code, name))
        else {
            return Ok(false);
        };
        let moved = self.with_engine_mut(|engine| engine.extend_page_selection(step, forward))?;
        Ok(moved.is_some())
    }
}

fn is_text_control(engine: &Engine, handle: NodeHandle) -> bool {
    engine.control_state(handle).is_ok_and(|state| {
        state.is_some_and(|state| {
            matches!(
                state.role,
                FormControlRole::TextInput | FormControlRole::TextArea
            )
        })
    })
}

impl Selection {
    fn ends(&self) -> Result<Option<(SelectionPoint, SelectionPoint)>, Error> {
        self.document.with_engine(|engine| {
            let Some(selection) = engine.page_selection() else {
                return Ok(None);
            };
            let point = |point: PagePoint| {
                Ok::<_, Error>(SelectionPoint {
                    node: Node::from_handle(&self.document, engine, point.node)?,
                    offset: point.offset,
                })
            };
            Ok(Some((point(selection.anchor)?, point(selection.focus)?)))
        })?
    }

    /// Where the selection began, if there is one.
    pub fn anchor(&self) -> Result<Option<SelectionPoint>, Error> {
        Ok(self.ends()?.map(|(anchor, _)| anchor))
    }

    /// The end that the user moves, which can be before the anchor.
    pub fn focus(&self) -> Result<Option<SelectionPoint>, Error> {
        Ok(self.ends()?.map(|(_, focus)| focus))
    }

    /// Whether there is nothing, a place or a range.
    pub fn selection_type(&self) -> Result<SelectionType, Error> {
        let selection = self.document.with_engine(Engine::page_selection)?;
        Ok(match selection {
            None => SelectionType::None,
            Some(selection) if selection.is_collapsed() => SelectionType::Caret,
            Some(_) => SelectionType::Range,
        })
    }

    /// Whether no text is selected.
    pub fn is_collapsed(&self) -> Result<bool, Error> {
        Ok(self.selection_type()? != SelectionType::Range)
    }

    /// The selected text as it is shown, with line breaks between blocks
    /// (`Selection.toString()`).
    pub fn text(&self) -> Result<String, Error> {
        self.document
            .with_engine_mut(|engine| engine.page_selection_text(false))
    }

    /// Select from one place to another (`setBaseAndExtent`). An offset
    /// outside its node, or inside a character, is an error. A selection that
    /// begins in an element with `contenteditable` focuses that element.
    pub fn set_base_and_extent(
        &self,
        anchor: impl Into<Node>,
        anchor_offset: usize,
        focus: impl Into<Node>,
        focus_offset: usize,
    ) -> Result<(), Error> {
        let (anchor, focus) = (anchor.into(), focus.into());
        for node in [&anchor, &focus] {
            if !std::rc::Rc::ptr_eq(&node.document().inner, &self.document.inner) {
                return Err(Error::InvalidArgument("the node is in another document"));
            }
        }
        let point = |node: &Node, offset| PagePoint {
            node: node.handle(),
            offset,
        };
        let (anchor, focus) = (point(&anchor, anchor_offset), point(&focus, focus_offset));
        self.document
            .with_engine_mut(|engine| engine.set_page_selection(anchor, focus).map(|_| ()))?;
        let host = self.document.with_engine(Engine::editing_host_to_focus)?;
        match host {
            Some(host)
                if self
                    .document
                    .with_engine(|engine| engine.can_focus(host))?? =>
            {
                self.document.change_focus(Some(host), FocusOrigin::Script)
            }
            _ => Ok(()),
        }
    }

    /// Put the selection at a place, without text (`collapse`).
    pub fn collapse(&self, node: impl Into<Node>, offset: usize) -> Result<(), Error> {
        let node = node.into();
        self.set_base_and_extent(&node, offset, &node, offset)
    }

    /// Move the focus and keep the anchor (`extend`).
    pub fn extend(&self, node: impl Into<Node>, offset: usize) -> Result<(), Error> {
        let Some(anchor) = self.anchor()? else {
            return Err(Error::InvalidArgument("there is no selection to extend"));
        };
        self.set_base_and_extent(anchor.node, anchor.offset, node, offset)
    }

    /// Select what is in an element (`selectAllChildren`).
    pub fn select_all_children(&self, element: &Element) -> Result<(), Error> {
        let children = Node::from(element).child_nodes()?.len();
        self.set_base_and_extent(element, 0, element, children)
    }

    /// Select nothing (`removeAllRanges`).
    pub fn clear(&self) -> Result<(), Error> {
        self.document.with_engine_mut(|engine| {
            engine.clear_page_selection();
            Ok(())
        })
    }
}
