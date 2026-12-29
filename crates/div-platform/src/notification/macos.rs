//! Div shows no notifications on macOS yet. The permission is denied, and a
//! notification that an app makes all the same fails with a reason.

use super::{Command, Desktop, NotificationApp, NotificationPermission, NotificationRequest};
use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::mpsc::Sender;

pub(super) struct System;

impl System {
    pub(super) fn new(_: NotificationApp, _: PathBuf, _: Sender<Command<Self>>) -> Self {
        Self
    }
}

impl Desktop for System {
    type Id = ();
    type Shown = Infallible;

    fn request_permission(&mut self) -> NotificationPermission {
        NotificationPermission::Denied
    }

    fn show(
        &mut self,
        _key: u64,
        _request: &NotificationRequest,
        _replaced: Option<&Infallible>,
    ) -> Result<Infallible, String> {
        Err("Div shows no notifications on macOS yet".into())
    }

    fn close(&mut self, shown: Infallible) {
        match shown {}
    }

    fn id(shown: &Infallible) {
        match *shown {}
    }
}

pub(super) fn permission(_id: &str) -> Option<NotificationPermission> {
    Some(NotificationPermission::Denied)
}
