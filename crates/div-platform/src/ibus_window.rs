//! Winit owns input until this editor's IBus portal context is ready.
use super::super::{ibus_focus, window_recovery, WindowState};
use super::{
    keysym,
    worker::{Client, Update},
    Batch, Ime, LIMIT,
};
use crate::TextInputArea;
use raw_window_handle::HasWindowHandle;
use std::sync::Arc;
use std::time::Instant;
use winit::event::{ElementState, KeyEvent};
use winit::platform::scancode::PhysicalKeyExtScancode;
use x11rb::protocol::xproto::ConnectionExt;

#[derive(Default)]
pub(in super::super) struct Input {
    focus: ibus_focus::Focus,
    client: Option<Client>,
    active: bool,
    locks: Option<u16>,
}

impl Input {
    pub(in super::super) fn active(&self) -> bool {
        self.active
    }
}

fn trace(route: &str) {
    if std::env::var_os("DIV_TRACE_IME").is_some() {
        eprintln!("Div input context: {route}");
    }
}

impl WindowState {
    fn stop_ibus(&mut self, area: Option<TextInputArea>) {
        self.ibus.client = None;
        self.ibus.locks = None;
        if std::mem::take(&mut self.ibus.active) {
            self.ime.enabled = false;
            // The application already ends composition when focus moves.
            self.ime.composing = false;
            self.window
                .set_ime_allowed(area.is_some_and(|a| !a.password));
        }
    }

    fn fallback(&mut self, area: Option<TextInputArea>) {
        trace("winit");
        self.ibus.focus.failed(Instant::now());
        if self.ibus.active() && self.ime.deliver(Ime::Disabled, self.application.as_mut()) {
            self.request_redraw();
        }
        self.stop_ibus(area);
    }

    pub(in super::super) fn update_ibus(&mut self, area: Option<TextInputArea>) -> bool {
        let field = area.filter(|a| self.ime.focused && !a.password);
        let owner = field.and_then(|_| self.application.text_input_id());
        if owner != self.ibus.focus.owner {
            self.stop_ibus(area);
            if self.ibus.focus.change(owner, Instant::now())
                && std::env::var("XMODIFIERS").as_deref() == Ok("@im=ibus")
            {
                self.ibus.client = Client::start(Arc::downgrade(&self.window));
                if self.ibus.client.is_none() {
                    self.fallback(area);
                }
            }
        }
        self.ibus_pending();
        if let (Some(area), Some(client)) = (
            field,
            self.ibus.client.as_mut().filter(|_| self.ibus.active),
        ) {
            if let Ok(origin) = self.window.inner_position() {
                let pixels = |n: f32| (f64::from(n) * self.window.scale_factor()).round() as i32;
                let spot = (
                    origin.x + pixels(area.x),
                    origin.y + pixels(area.y),
                    pixels(area.width).max(1),
                    pixels(area.height).max(1),
                );
                if client.locate(spot).is_err() {
                    self.fallback(Some(area));
                }
            }
        }
        self.ibus.active()
    }

    fn owns_input(&self) -> bool {
        self.ime.focused && self.ibus.focus.owner == self.application.text_input_id()
    }

    fn apply_input(&mut self, batch: Batch) {
        for event in batch.events {
            // An event handler can itself change focus or close a popup.
            if !self.owns_input() {
                return;
            }
            if self.ime.deliver(event, self.application.as_mut()) {
                self.request_redraw();
            }
        }
        if batch.hidden && self.ime.composing && self.owns_input() {
            self.ime
                .deliver(Ime::Commit(String::new()), self.application.as_mut());
            self.request_redraw();
        }
    }

    pub(in super::super) fn ibus_pending(&mut self) {
        while let Some(client) = self.ibus.client.as_ref() {
            if !self.owns_input() {
                self.stop_ibus(self.text_input);
                self.ibus.focus.change(None, Instant::now());
                self.request_redraw();
                return;
            }
            // Do not split a preview that XIM has already started.
            if !self.ibus.active && self.ime.composing {
                return;
            }
            match client.poll() {
                Ok(None) => return,
                Ok(Some(Update::Ready(route))) if client.focus().is_ok() => {
                    self.window.set_ime_allowed(false);
                    self.ibus.active = true;
                    self.ime.enabled = true;
                    trace(route);
                    self.request_redraw();
                }
                Ok(Some(Update::Edit(batch))) => self.apply_input(batch),
                _ => {
                    self.fallback(self.text_input);
                    return;
                }
            }
        }
    }

    fn x11_locks(&self) -> Option<u16> {
        let handle = self.window.window_handle().ok()?;
        let id = crate::NativeWindow::from_raw(handle.as_raw()).x11()?;
        crate::x11::CONNECTION.with(|connection| {
            let reply = connection
                .as_ref()?
                .query_pointer(id.try_into().ok()?)
                .ok()?
                .reply()
                .ok()?;
            Some(reply.mask.into())
        })
    }

    pub(in super::super) fn ibus_key(&mut self, key: &KeyEvent) -> bool {
        if !self.ime.focused || self.ibus.client.is_none() {
            return false;
        }
        let Some(area) = window_recovery::call(self.application.as_mut(), "IME target", |app| {
            app.text_input_area()
        }) else {
            return false;
        };
        if !self.update_ibus(area) {
            return false;
        }
        let Some(name) = crate::key_names::event_key_text(key, self.modifiers.shift) else {
            return false;
        };
        if matches!(name.as_str(), "CapsLock" | "NumLock") {
            self.ibus.locks = None;
        }
        let Some(sym) = keysym(&name) else {
            return false;
        };
        if self.ibus.locks.is_none() {
            self.ibus.locks = self.x11_locks();
        }
        let code = key.physical_key.to_scancode().unwrap_or(0);
        let state = ibus_focus::mask(
            self.modifiers,
            self.ibus.locks.unwrap_or(0),
            key.state == ElementState::Released,
        );
        let Some((batch, consumed)) = Client::key(&mut self.ibus.client, (sym, code, state), LIMIT)
        else {
            self.fallback(area);
            // The caller dispatches this original winit event exactly once.
            return false;
        };
        if std::env::var_os("DIV_TRACE_IME").is_some() {
            eprintln!(
                "IBus key consumed={consumed} edits={} hidden={} forward={}",
                batch.events.len(),
                batch.hidden,
                batch.forwarded
            );
        }
        self.apply_input(batch);
        consumed
    }
}
