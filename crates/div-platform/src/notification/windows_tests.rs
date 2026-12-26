//! What can be checked without showing a toast or touching the user's
//! registry: the toast object, the settings' meaning, and the registration in
//! a registry file of the test's own.

use super::*;
use std::sync::mpsc;
use windows::core::{Error, Interface};
use windows_sys::Win32::System::Registry::{RegLoadAppKeyW, KEY_ALL_ACCESS};

fn app(name: &str) -> NotificationApp {
    NotificationApp {
        id: "dev.example.notifications-test".into(),
        name: name.into(),
        icon: None,
    }
}

/// A registry file that only this process sees.
struct PrivateRegistry {
    key: HKEY,
    folder: PathBuf,
}

impl PrivateRegistry {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("div-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = wide(&folder.join("registry").to_string_lossy());
        let mut key: HKEY = std::ptr::null_mut();
        // SAFETY: the path is null-terminated and `key` receives the handle.
        let status = unsafe { RegLoadAppKeyW(file.as_ptr(), &mut key, KEY_ALL_ACCESS, 0, 0) };
        assert_eq!(status, ERROR_SUCCESS);
        Self { key, folder }
    }
}

impl Drop for PrivateRegistry {
    fn drop(&mut self) {
        // SAFETY: opened in `new`. Closing the last handle unloads the file.
        unsafe { RegCloseKey(self.key) };
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn an_app_registers_itself_and_keeps_its_entry_up_to_date() {
    let user = PrivateRegistry::new("register-self");
    let roots = [user.key, user.key];
    let read = |value| registered_text(user.key, &app("").id, value);
    assert_eq!(read("DisplayName"), None);

    let icon = PathBuf::from(r"C:\icons\ü 1.png");
    register_unless_installed(roots, &app("Notes"), Some(&icon)).unwrap();
    assert_eq!(read("DisplayName").as_deref(), Some("Notes"));
    assert_eq!(read("IconUri").as_deref(), Some(r"C:\icons\ü 1.png"));

    register_unless_installed(roots, &app("Better Notes"), None).unwrap();
    assert_eq!(read("DisplayName").as_deref(), Some("Better Notes"));
}

#[test]
fn an_installer_s_registration_stays_as_it_is() {
    let user = PrivateRegistry::new("register-user");
    let computer = PrivateRegistry::new("register-computer");
    // An installer's key is one without this module's mark.
    register_unless_installed([computer.key; 2], &app("Installed"), None).unwrap();
    let name = wide(&format!(r"{APPS}\{}", app("").id));
    let mark = wide(WRITTEN_BY);
    // SAFETY: both names are null-terminated and the key is open.
    let status = unsafe {
        windows_sys::Win32::System::Registry::RegDeleteKeyValueW(
            computer.key,
            name.as_ptr(),
            mark.as_ptr(),
        )
    };
    assert_eq!(status, ERROR_SUCCESS);

    register_unless_installed([user.key, computer.key], &app("Notes"), None).unwrap();
    let id = app("").id;
    assert_eq!(registered_text(user.key, &id, "DisplayName"), None);
    assert_eq!(
        registered_text(computer.key, &id, "DisplayName").as_deref(),
        Some("Installed")
    );
}

#[test]
fn settings_mean_a_permission() {
    use NotificationPermission::{Default, Denied, Granted};
    let not_found = || Err(Error::from_hresult(HRESULT::from_win32(ERROR_NOT_FOUND.0)));
    assert_eq!(
        permission_from(Ok(NotificationSetting::Enabled), || false),
        Granted
    );
    for off in [
        NotificationSetting::DisabledForApplication,
        NotificationSetting::DisabledForUser,
        NotificationSetting::DisabledByGroupPolicy,
        NotificationSetting::DisabledByManifest,
    ] {
        assert_eq!(permission_from(Ok(off), || true), Denied);
    }
    assert_eq!(permission_from(not_found(), || true), Granted);
    assert_eq!(permission_from(not_found(), || false), Default);
    let broken = Err(Error::from_hresult(HRESULT(0x8000_4005_u32 as i32)));
    assert_eq!(permission_from(broken, || true), Denied);
}

#[test]
fn only_a_timeout_leaves_the_toast_in_the_notification_centre() {
    assert!(closes(ToastDismissalReason::UserCanceled));
    assert!(closes(ToastDismissalReason::ApplicationHidden));
    assert!(!closes(ToastDismissalReason::TimedOut));
}

#[test]
fn a_tag_has_one_slot_and_other_toasts_have_their_own() {
    // The published FNV-1a value of "a".
    assert_eq!(stable_hash("a"), 0xaf63_dc4c_8601_ec8c);
    assert_eq!(slot(1, 1, "a"), slot(2, 9, "a"));
    assert_ne!(slot(1, 1, "a"), slot(1, 1, "b"));
    assert_ne!(slot(1, 1, ""), slot(1, 2, ""));
    assert_ne!(slot(1, 1, ""), slot(2, 1, ""));
    let (tag, group) = slot(u128::from(u64::MAX), u64::MAX, "");
    assert!(tag.len() <= 64 && group.len() <= 64);
}

/// Builds toasts, which Windows checks, and shows none.
#[test]
fn windows_reads_the_toast() {
    let (commands, _received) = mpsc::channel();
    let system = System::new(app("Notes"), std::env::temp_dir(), commands);
    let request = NotificationRequest {
        title: "Tom & <Ann> \u{1f600}\u{b}".into(),
        body: "1\r\n2".into(),
        tag: "mail".into(),
        require_interaction: true,
        ..NotificationRequest::default()
    };
    let toast = system.toast(3, &request, true).unwrap();
    assert_eq!(toast.key, 3);
    assert_eq!(toast.toast.Tag().unwrap(), toast.tag);
    assert_eq!(toast.toast.Group().unwrap(), toast.group);
    let text = toast
        .toast
        .Content()
        .unwrap()
        .GetElementsByTagName(&HSTRING::from("text"))
        .unwrap();
    let inner = |index| {
        text.Item(index)
            .unwrap()
            .cast::<windows::Data::Xml::Dom::IXmlNodeSerializer>()
            .unwrap()
            .InnerText()
            .unwrap()
            .to_string()
    };
    assert_eq!(inner(0), "Tom & <Ann> \u{1f600}");
    assert_eq!(inner(1), "1\r\n2");
}

/// Asks this computer's Windows, so it runs only by hand. It shows nothing
/// and writes nothing.
#[test]
#[ignore = "asks the notification settings of the computer it runs on"]
fn windows_does_not_know_an_app_that_is_not_registered() {
    let id = "dev.example.never-registered";
    assert_eq!(permission(id), Some(NotificationPermission::Default));
}
