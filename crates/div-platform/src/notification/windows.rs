//! Toast notifications of an unpackaged Windows app.
//!
//! Windows shows the toasts of an app that it knows by its AppUserModelID. A
//! packaged app has one from its package. Any other app needs a key in the
//! registry, for the user or the computer:
//!
//! ```text
//! HKEY_CURRENT_USER\Software\Classes\AppUserModelId\<id>
//!     DisplayName  REG_SZ  the name on the toast and in the settings
//!     IconUri      REG_SZ  the path of its icon
//! ```
//!
//! An installer writes it. Where none has, asking for permission does.

use super::toast_xml::toast_xml;
use super::{
    file_uri, icon_file, Command, Desktop, NotificationApp, NotificationEvent,
    NotificationPermission, NotificationRequest,
};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::{IInspectable, HRESULT, HSTRING};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::Win32::Foundation::ERROR_NOT_FOUND;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::UI::Notifications::{
    NotificationSetting, ToastDismissalReason, ToastDismissedEventArgs, ToastFailedEventArgs,
    ToastNotification, ToastNotificationManager, ToastNotifier,
};
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyW, RegGetValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    HKEY_LOCAL_MACHINE, REG_SZ, RRF_RT_REG_SZ,
};

/// Where Windows looks for the names of unpackaged apps, in either root.
const APPS: &str = r"Software\Classes\AppUserModelId";
/// Marks a key that this module wrote, and so may write again.
const WRITTEN_BY: &str = "RegisteredBy";
const US: &str = "Div";

/// COM on this thread for as long as it lives.
struct Com(bool);

impl Com {
    fn start() -> Self {
        // SAFETY: balanced by `CoUninitialize` in `drop` when it succeeds.
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: `start` initialized COM on this thread.
            unsafe { CoUninitialize() };
        }
    }
}

pub(super) struct System {
    app: NotificationApp,
    icons: PathBuf,
    /// Tells this run's untagged toasts from those of another run.
    run: u128,
    commands: Sender<Command<Self>>,
    /// Last, so that it outlives every COM object above.
    _com: Com,
}

pub(super) struct Toast {
    key: u64,
    toast: ToastNotification,
    tag: HSTRING,
    group: HSTRING,
}

impl System {
    pub(super) fn new(
        app: NotificationApp,
        icons: PathBuf,
        commands: Sender<Command<Self>>,
    ) -> Self {
        Self {
            app,
            icons,
            run: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |time| time.as_millis()),
            commands,
            _com: Com::start(),
        }
    }

    fn notifier(&self) -> windows::core::Result<ToastNotifier> {
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(&self.app.id))
    }

    /// The toast for `request`, with its events going to the worker.
    fn toast(
        &self,
        key: u64,
        request: &NotificationRequest,
        quiet: bool,
    ) -> windows::core::Result<Toast> {
        // As on the web, an icon that cannot be had is left out.
        let icon = request
            .icon
            .as_ref()
            .and_then(|icon| icon_file(&self.icons, icon).ok())
            .map(|path| file_uri(&path));
        let document = XmlDocument::new()?;
        document.LoadXml(&HSTRING::from(toast_xml(request, icon.as_deref(), quiet)))?;
        let toast = ToastNotification::CreateToastNotification(&document)?;
        let (tag, group) = slot(self.run, key, &request.tag);
        let (tag, group) = (HSTRING::from(tag), HSTRING::from(group));
        toast.SetTag(&tag)?;
        toast.SetGroup(&group)?;

        let commands = self.commands.clone();
        toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
            move |_, _| {
                // Windows takes a clicked toast away and says no more of it.
                let _ = commands.send(Command::Happened(key, NotificationEvent::Clicked));
                let _ = commands.send(Command::Happened(key, NotificationEvent::Closed));
                Ok(())
            },
        ))?;
        let commands = self.commands.clone();
        toast.Dismissed(&TypedEventHandler::<
            ToastNotification,
            ToastDismissedEventArgs,
        >::new(move |_, dismissed| {
            if closes(dismissed.ok()?.Reason()?) {
                let _ = commands.send(Command::Happened(key, NotificationEvent::Closed));
            }
            Ok(())
        }))?;
        let commands = self.commands.clone();
        toast.Failed(
            &TypedEventHandler::<ToastNotification, ToastFailedEventArgs>::new(move |_, failed| {
                let code = failed.ok()?.ErrorCode()?;
                let reason = format!("Windows did not show the notification: {}", code.message());
                let _ = commands.send(Command::Happened(key, NotificationEvent::Failed(reason)));
                Ok(())
            }),
        )?;
        Ok(Toast {
            key,
            toast,
            tag,
            group,
        })
    }
}

impl Desktop for System {
    type Id = u64;
    type Shown = Toast;

    fn request_permission(&mut self) -> NotificationPermission {
        let icon = self
            .app
            .icon
            .as_ref()
            .and_then(|icon| icon_file(&self.icons, icon).ok());
        if register_unless_installed(
            [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE],
            &self.app,
            icon.as_deref(),
        )
        .is_err()
        {
            return NotificationPermission::Denied;
        }
        permission_of(&self.app.id)
    }

    fn show(
        &mut self,
        key: u64,
        request: &NotificationRequest,
        replaced: Option<&Toast>,
    ) -> Result<Toast, String> {
        match permission_of(&self.app.id) {
            NotificationPermission::Granted => {}
            NotificationPermission::Default => {
                return Err("permission for notifications has not been requested".into())
            }
            NotificationPermission::Denied => {
                return Err("Windows does not allow this app to show notifications".into())
            }
        }
        // The same tag and group replace the old toast. Without `renotify`
        // that happens without a sound.
        let quiet = request.silent || (replaced.is_some() && !request.renotify);
        let shown = self
            .toast(key, request, quiet)
            .and_then(|shown| {
                self.notifier()?.Show(&shown.toast)?;
                Ok(shown)
            })
            .map_err(|error| error.to_string())?;
        Ok(shown)
    }

    fn close(&mut self, shown: Toast) {
        // `Hide` takes it off the screen, the history out of the
        // notification centre. It may be in neither by now.
        if let Ok(notifier) = self.notifier() {
            let _ = notifier.Hide(&shown.toast);
        }
        if let Ok(history) = ToastNotificationManager::History() {
            let _ = history.RemoveGroupedTagWithId(
                &shown.tag,
                &shown.group,
                &HSTRING::from(&self.app.id),
            );
        }
    }

    fn id(shown: &Toast) -> u64 {
        shown.key
    }
}

/// Whether a dismissed toast is gone. One that only left the screen after its
/// time is still in the notification centre, where the user can click it.
fn closes(reason: ToastDismissalReason) -> bool {
    reason != ToastDismissalReason::TimedOut
}

/// The tag and group of a toast, at most 64 characters each. Toasts with a
/// web tag share a slot, also with those an earlier run of the app left; any
/// other has its own.
fn slot(run: u128, key: u64, tag: &str) -> (String, &'static str) {
    if tag.is_empty() {
        (format!("{run:x}-{key:x}"), "untagged")
    } else {
        (format!("{:016x}", stable_hash(tag)), "tagged")
    }
}

/// FNV-1a, 64 bits. Rust's own hasher may change between two builds.
fn stable_hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// What Windows says about the app `id` now.
///
/// The question goes to another process. From a thread with a window that
/// could run the window's callbacks in the middle of the caller, so it is
/// asked on a thread of its own.
pub(super) fn permission(id: &str) -> Option<NotificationPermission> {
    let id = id.to_owned();
    let asked = std::thread::Builder::new()
        .name("div-notification-permission".into())
        .spawn(move || {
            let _com = Com::start();
            permission_of(&id)
        });
    Some(
        asked
            .ok()
            .and_then(|thread| thread.join().ok())
            .unwrap_or(NotificationPermission::Denied),
    )
}

fn permission_of(id: &str) -> NotificationPermission {
    let setting = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(id))
        .and_then(|notifier| notifier.Setting());
    permission_from(setting, || {
        [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
            .into_iter()
            .any(|root| registered_text(root, id, "DisplayName").is_some())
    })
}

/// The web's word for a setting. Windows has no setting for an app before
/// its first notification: "element not found", whether the app is registered
/// or not. The user has forbidden nothing then.
fn permission_from(
    setting: windows::core::Result<NotificationSetting>,
    registered: impl FnOnce() -> bool,
) -> NotificationPermission {
    match setting {
        Ok(NotificationSetting::Enabled) => NotificationPermission::Granted,
        Ok(_) => NotificationPermission::Denied,
        Err(error) if error.code() == HRESULT::from_win32(ERROR_NOT_FOUND.0) => {
            if registered() {
                NotificationPermission::Granted
            } else {
                NotificationPermission::Default
            }
        }
        Err(_) => NotificationPermission::Denied,
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The text `value` of the app `id`'s key under `root`.
fn registered_text(root: HKEY, id: &str, value: &str) -> Option<String> {
    let key = wide(&format!(r"{APPS}\{id}"));
    let value = wide(value);
    let mut size = 0u32;
    // SAFETY: the names are null-terminated; without a buffer the call only
    // writes the size, in bytes.
    let status = unsafe {
        RegGetValueW(
            root,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let mut text = vec![0u16; (size as usize).div_ceil(2)];
    // SAFETY: as above, and `text` holds `size` bytes.
    let status = unsafe {
        RegGetValueW(
            root,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            text.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let end = text
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(text.len());
    Some(String::from_utf16_lossy(&text[..end]))
}

/// Register the app under the first of `roots`, unless something else has
/// registered it under one of them. A key from an earlier run gets the app's
/// present name and icon.
fn register_unless_installed(
    roots: [HKEY; 2],
    app: &NotificationApp,
    icon: Option<&Path>,
) -> Result<(), String> {
    let installed = roots.into_iter().any(|root| {
        registered_text(root, &app.id, "DisplayName").is_some()
            && registered_text(root, &app.id, WRITTEN_BY).as_deref() != Some(US)
    });
    if installed {
        return Ok(());
    }
    let name = wide(&format!(r"{APPS}\{}", app.id));
    let mut key: HKEY = std::ptr::null_mut();
    // SAFETY: the name is null-terminated and `key` receives the handle,
    // which is closed below.
    let status = unsafe { RegCreateKeyW(roots[0], name.as_ptr(), &mut key) };
    if status != ERROR_SUCCESS {
        return Err(format!("the app could not be registered (error {status})"));
    }
    let set = |value: &str, text: &str| {
        let (value, text) = (wide(value), wide(text));
        // SAFETY: `key` is open, the name is null-terminated, and the data is
        // `text` with its terminating null, whose length in bytes is given.
        let status = unsafe {
            RegSetValueExW(
                key,
                value.as_ptr(),
                0,
                REG_SZ,
                text.as_ptr().cast(),
                std::mem::size_of_val(text.as_slice()) as u32,
            )
        };
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(format!("the app could not be registered (error {status})"))
        }
    };
    // The mark goes first: a key without it counts as an installer's.
    let result = set(WRITTEN_BY, US)
        .and_then(|()| match icon {
            Some(icon) => set("IconUri", &icon.to_string_lossy()),
            None => Ok(()),
        })
        .and_then(|()| set("DisplayName", &app.name));
    // SAFETY: opened above, and not used after this.
    unsafe { RegCloseKey(key) };
    result
}

#[cfg(test)]
#[path = "windows_tests.rs"]
mod tests;
