//! The appearance settings of macOS.

use crate::SystemPreferences;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2_app_kit::{NSWorkspace, NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification};
use objc2_foundation::{ns_string, NSNotification, NSNotificationCenter, NSUserDefaults};
use std::ptr::NonNull;

pub(crate) fn read() -> SystemPreferences {
    let workspace = NSWorkspace::sharedWorkspace();
    SystemPreferences {
        dark: dark(),
        reduced_motion: workspace.accessibilityDisplayShouldReduceMotion(),
        more_contrast: workspace.accessibilityDisplayShouldIncreaseContrast(),
        reduced_transparency: workspace.accessibilityDisplayShouldReduceTransparency(),
        contrast_theme: None,
    }
}

/// The user default `AppleInterfaceStyle`, which is `Dark` while the dark
/// appearance is on and missing otherwise. It can be read before there is
/// an application object, unlike the application's effective appearance.
fn dark() -> bool {
    NSUserDefaults::standardUserDefaults()
        .stringForKey(ns_string!("AppleInterfaceStyle"))
        .is_some_and(|style| style.to_string().eq_ignore_ascii_case("dark"))
}

/// Watches the accessibility settings until it is dropped. winit reports a
/// change of the appearance itself.
pub(crate) struct Watch {
    center: Retained<NSNotificationCenter>,
    observer: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

impl Watch {
    /// Call `notify` after the user changed "Reduce motion" or another
    /// display setting of the accessibility settings.
    pub(crate) fn start(notify: impl Fn() + 'static) -> Self {
        let center = NSWorkspace::sharedWorkspace().notificationCenter();
        let block = RcBlock::new(move |_: NonNull<NSNotification>| notify());
        // SAFETY: AppKit defines the notification's name for the life of the
        // process. It is posted on the main thread, where `notify` is from,
        // and without a queue the block runs where it is posted.
        let observer = unsafe {
            center.addObserverForName_object_queue_usingBlock(
                Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification),
                None,
                None,
                &block,
            )
        };
        Self { center, observer }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: `observer` is what this center returned for the block.
        unsafe { self.center.removeObserver((*self.observer).as_ref()) };
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_system_is_read_without_failing() {
        // The values depend on the machine; two readings agree.
        assert_eq!(super::read(), super::read());
    }
}
