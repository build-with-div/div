//! Copy, cut, paste and drop: the events, their data, and what they do by
//! themselves in a field, in an editing host and on the page.
//!
//! The order of the events, their targets and what the clipboard holds after
//! them is recorded from Chromium 147 in
//! `tests/fidelity/fixtures/rich-clipboard-v1`.

use crate::clipboard::ClipboardContent;
use crate::document::Document;
use crate::drag_drop::DataTransfer;
use crate::element::Element;
use crate::events::{Event, InputType, Modifiers};
use crate::style::Error;
use div_engine::{
    arrange_for_paste, parse_clean_html, Engine, EngineError, HtmlNode, NodeHandle, PagePoint,
    TextEntry,
};
use std::cell::Cell;

impl Document {
    /// The clipboard's text: the system's while the app runs in a window,
    /// else this document's own.
    pub fn clipboard_text(&self) -> Result<String, Error> {
        if crate::clipboard::is_native() {
            return crate::clipboard::read_text();
        }
        Ok(self.clipboard_content()?.text.unwrap_or_default())
    }

    /// Replace the clipboard that [`Self::clipboard_text`] reads with text
    /// alone. Fails if another program keeps using the system's clipboard.
    pub fn set_clipboard_text(&self, text: impl Into<String>) -> Result<(), Error> {
        self.set_clipboard_content(ClipboardContent::from_text(text))
    }

    /// Everything on the clipboard that [`Self::clipboard_text`] reads.
    pub fn clipboard_content(&self) -> Result<ClipboardContent, Error> {
        if crate::clipboard::is_native() {
            return crate::clipboard::read();
        }
        let content = self.inner.clipboard.try_borrow();
        Ok(content.map_err(|_| Error::ReentrantMutation)?.clone())
    }

    /// Replace everything on the clipboard that [`Self::clipboard_text`]
    /// reads. Fails if another program keeps using the system's clipboard.
    pub fn set_clipboard_content(&self, content: ClipboardContent) -> Result<(), Error> {
        if crate::clipboard::is_native() {
            return crate::clipboard::write(content);
        }
        let stored = self.inner.clipboard.try_borrow_mut();
        *stored.map_err(|_| Error::ReentrantMutation)? = content;
        Ok(())
    }

    /// The element a clipboard event goes to: the focused field, the element
    /// the page's selection starts in, the focused element, or the body.
    fn clipboard_target(&self) -> Result<NodeHandle, Error> {
        if let Some(field) = self.focused_text_control()? {
            return Ok(field);
        }
        let selected = self.with_engine(Engine::selection_event_target)?;
        let focused = self.with_engine(Engine::focused)?;
        Ok(selected.or(focused).unwrap_or(self.body().handle))
    }

    /// Whether the event's default action goes on.
    fn dispatch_clipboard_event(&self, kind: &str, transfer: &DataTransfer) -> Result<bool, Error> {
        let mut event = Event::keyboard(kind, 0, None, Modifiers::NONE);
        event.set_data_transfer(transfer.clone());
        self.dispatch_to(self.clipboard_target()?, &event)?;
        Ok(!event.default_prevented())
    }

    /// Copy the selection of the focused control or of the page, and with
    /// `cut` delete it where it can be edited. With only a caret the clipboard
    /// stays as it is and nothing is deleted. Text that the clipboard did not
    /// take stays too. A password field gives nothing, not even the event.
    pub(crate) fn copy_selection(&self, cut: bool) -> Result<(), Error> {
        if let Some(field) = self.focused_text_control()? {
            let password = self.with_engine(|engine| {
                let state = engine.control_state(field)?;
                Ok::<_, EngineError>(state.is_some_and(|state| state.password))
            })??;
            if password {
                return Ok(());
            }
        }
        let transfer = DataTransfer::clipboard(None);
        if !self.dispatch_clipboard_event(if cut { "cut" } else { "copy" }, &transfer)? {
            // A listener that sets no data leaves the clipboard alone.
            let content = transfer.clipboard_content();
            return if content.is_empty() {
                Ok(())
            } else {
                self.set_clipboard_content(content)
            };
        }
        if let Some(host) = self.focused_editing_host()? {
            let selected =
                self.with_engine_mut(|engine| engine.editing_host_selection_text(host, true))?;
            if selected.is_none() {
                return Ok(());
            }
            let content = self.selected_content()?;
            if !cut {
                return self.set_clipboard_content(content);
            }
            let mut stored = Ok(());
            self.edit_host(host, InputType::DeleteByCut, None, |engine| {
                stored = self.set_clipboard_content(content);
                if stored.is_err() {
                    return Ok(false);
                }
                engine.cut_editing_host(host)
            })?;
            return stored;
        }
        let Some(target) = self.focused_text_control()? else {
            return if cut { Ok(()) } else { self.copy_page_text() };
        };
        let Some(selection) = self.selected_text(target)? else {
            return Ok(());
        };
        if cut && self.editing_target()? != Some(target) {
            return Ok(());
        }
        self.set_clipboard_text(selection)?;
        if !cut || !self.before_edit(target, InputType::DeleteByCut, None, false)? {
            return Ok(());
        }
        if self
            .mutate_control(target, false, |engine| engine.cut_text(target))?
            .edited
        {
            self.after_edit(target, InputType::DeleteByCut, None, false)?;
        }
        Ok(())
    }

    pub(crate) fn paste_clipboard(&self) -> Result<(), Error> {
        self.paste_content(self.clipboard_content())
    }

    pub(crate) fn paste_content(&self, read: Result<ClipboardContent, Error>) -> Result<(), Error> {
        // While another program uses it, the clipboard has nothing to paste.
        let in_use = read.is_err();
        let mut content = read.unwrap_or_default();
        if self.focused_editing_host()?.is_some() {
            let lines = |text: String| text.replace("\r\n", "\n").replace('\r', "\n");
            content.text = content.text.map(lines);
        }
        let transfer = DataTransfer::clipboard(Some(&content));
        if !self.dispatch_clipboard_event("paste", &transfer)? || in_use {
            return Ok(());
        }
        if let Some(host) = self.focused_editing_host()? {
            return self.insert_in_host(host, InputType::InsertFromPaste, &transfer);
        }
        if self.editing_target()?.is_none() {
            return Ok(());
        }
        self.enter_text(&content.text.unwrap_or_default(), TextEntry::Pasted)
    }

    /// Put pasted or dropped data in a host: its HTML, cleaned, where the host
    /// takes formatting, and otherwise its text.
    fn insert_in_host(
        &self,
        host: NodeHandle,
        input_type: InputType,
        transfer: &DataTransfer,
    ) -> Result<(), Error> {
        let plaintext = self.with_engine(|engine| engine.editing_host_is_plaintext(host))??;
        let content = transfer.clipboard_content();
        let text = content.text.unwrap_or_default();
        let html = content.html.filter(|_| !plaintext).unwrap_or_default();
        let pasted = arrange_for_paste(parse_clean_html(&html));
        if text.is_empty() && pasted.nodes.is_empty() {
            return Ok(());
        }
        let nodes = self.build_html(&pasted.nodes)?;
        let inserted = Cell::new(false);
        let result = self.edit_host_with_transfer(
            host,
            input_type,
            plaintext.then_some(text.as_str()),
            (!plaintext).then_some(transfer),
            |engine| {
                let select = input_type == InputType::InsertFromDrop;
                inserted.set(engine.insert_in_editing_host(
                    host,
                    &nodes,
                    pasted.ends_line,
                    select,
                )?);
                if inserted.get() {
                    return Ok(true);
                }
                engine.paste_in_editing_host(host, &text)
            },
        );
        if !inserted.get() {
            self.with_engine_mut(|engine| nodes.iter().try_for_each(|node| engine.remove(*node)))?;
        }
        result
    }

    /// Drop data on an editing host at `(x, y)`: the host takes the focus, and
    /// the data goes in as `insertFromDrop`.
    pub(crate) fn drop_in_host(
        &self,
        host: NodeHandle,
        (x, y): (f32, f32),
        transfer: &DataTransfer,
    ) -> Result<(), Error> {
        self.focus_element(host)?;
        if self.focused_editing_host()? != Some(host) {
            return Ok(());
        }
        let point = self.with_engine_mut(|engine| engine.caret_position_from_point(x, y))?;
        if let Some((node, offset)) = point {
            let point = PagePoint { node, offset };
            self.with_engine_mut(|engine| {
                if engine.editing_host_of(node)? == Some(host) {
                    engine.set_page_selection(point, point)?;
                }
                Ok(())
            })?;
        }
        self.insert_in_host(host, InputType::InsertFromDrop, transfer)
    }

    /// Make elements and texts that are in no tree yet.
    fn build_html(&self, nodes: &[HtmlNode]) -> Result<Vec<NodeHandle>, Error> {
        let mut built = Vec::with_capacity(nodes.len());
        for node in nodes {
            let HtmlNode::Element {
                name,
                attributes,
                children,
            } = node
            else {
                let text = node.text_content();
                built.push(self.with_engine_mut(|engine| engine.create_text(text))?);
                continue;
            };
            // An element Div doesn't know shows its text all the same.
            let element = Element::create(self, name).or_else(|_| Element::create(self, "span"))?;
            for (name, value) in attributes {
                // A value Div doesn't take is as good as none.
                let _ = element.set_attribute(name, value);
            }
            let handle = element.handle;
            for child in self.build_html(children)? {
                self.with_engine_mut(|engine| engine.append_child(handle, child))?;
            }
            built.push(handle);
        }
        Ok(built)
    }
}
