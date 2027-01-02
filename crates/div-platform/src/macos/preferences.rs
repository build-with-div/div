//! The appearance settings of macOS.

use crate::{SystemColors, SystemPreferences, SystemScrollBars};
use block2::{RcBlock, StackBlock};
use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSColor, NSColorSpace,
    NSPreferredScrollerStyleDidChangeNotification, NSScroller, NSScrollerStyle,
    NSSystemColorsDidChangeNotification, NSWorkspace,
    NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification,
};
use objc2_foundation::{ns_string, NSNotification, NSNotificationCenter, NSUserDefaults};
use std::cell::Cell;
use std::ptr::NonNull;

pub(crate) fn read() -> SystemPreferences {
    let workspace = NSWorkspace::sharedWorkspace();
    SystemPreferences {
        dark: dark(),
        reduced_motion: workspace.accessibilityDisplayShouldReduceMotion(),
        more_contrast: workspace.accessibilityDisplayShouldIncreaseContrast(),
        reduced_transparency: workspace.accessibilityDisplayShouldReduceTransparency(),
        contrast_theme: None,
        colors: Some(colors()),
        scroll_bars: Some(scroll_bars()),
    }
}

fn scroll_bars() -> SystemScrollBars {
    // The system reports its settings on the main thread, and an app reads
    // them there before it starts.
    let overlay = MainThreadMarker::new()
        .is_some_and(|main| NSScroller::preferredScrollerStyle(main) == NSScrollerStyle::Overlay);
    SystemScrollBars {
        overlay,
        track_jumps: NSUserDefaults::standardUserDefaults()
            .boolForKey(ns_string!("AppleScrollerPagingBehavior")),
    }
}

/// What `NSColor.controlAccentColor` is for the accent "Blue", and for
/// "Multicolor" in an app that has no colour of its own, in both appearances.
const BLUE: [u8; 3] = [0, 122, 255];

fn colors() -> SystemColors {
    let accent = in_both(&NSColor::controlAccentColor());
    SystemColors {
        accent: accent.filter(|pair| *pair != [BLUE; 2]),
        selected_text: in_both(&NSColor::selectedTextBackgroundColor()),
    }
}

/// What `color` is in the light and the dark appearance, in the sRGB color
/// space.
fn in_both(color: &NSColor) -> Option<[[u8; 3]; 2]> {
    // SAFETY: AppKit defines the names for the life of the process.
    let names = unsafe { [NSAppearanceNameAqua, NSAppearanceNameDarkAqua] };
    let [light, dark] = names.map(|name| {
        let appearance = NSAppearance::appearanceNamed(name)?;
        let found = Cell::new(None);
        appearance.performAsCurrentDrawingAppearance(&StackBlock::new(|| {
            found.set(color.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace()));
        }));
        let found = found.into_inner()?;
        let channels = [
            found.redComponent(),
            found.greenComponent(),
            found.blueComponent(),
        ];
        Some(channels.map(|value| (value.clamp(0.0, 1.0) * 255.0).round() as u8))
    });
    Some([light?, dark?])
}

/// The user default `AppleInterfaceStyle`, which is `Dark` while the dark
/// appearance is on and missing otherwise. It can be read before there is
/// an application object, unlike the application's effective appearance.
fn dark() -> bool {
    NSUserDefaults::standardUserDefaults()
        .stringForKey(ns_string!("AppleInterfaceStyle"))
        .is_some_and(|style| style.to_string().eq_ignore_ascii_case("dark"))
}

/// Watches the accessibility settings, the system's colours and the kind of
/// scroll bars until it is dropped. winit reports a change of the appearance itself.
pub(crate) struct Watch {
    watched: [(
        Retained<NSNotificationCenter>,
        Retained<ProtocolObject<dyn NSObjectProtocol>>,
    ); 3],
}

impl Watch {
    /// Call `notify` after the user changed "Reduce motion" or another
    /// display setting of the accessibility settings, the accent colour, the
    /// highlight colour or the kind of scroll bars.
    pub(crate) fn start(notify: impl Fn() + 'static) -> Self {
        let block = RcBlock::new(move |_: NonNull<NSNotification>| notify());
        // SAFETY: AppKit defines the notifications' names for the life of the
        // process.
        let sources = unsafe {
            [
                (
                    NSWorkspace::sharedWorkspace().notificationCenter(),
                    NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification,
                ),
                (
                    NSNotificationCenter::defaultCenter(),
                    NSSystemColorsDidChangeNotification,
                ),
                (
                    NSNotificationCenter::defaultCenter(),
                    NSPreferredScrollerStyleDidChangeNotification,
                ),
            ]
        };
        let watched = sources.map(|(center, name)| {
            // SAFETY: both are posted on the main thread, where `notify` is
            // from, and without a queue the block runs where they are posted.
            let observer = unsafe {
                center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block)
            };
            (center, observer)
        });
        Self { watched }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        for (center, observer) in &self.watched {
            // SAFETY: `observer` is what this center returned for the block.
            unsafe { center.removeObserver((**observer).as_ref()) };
        }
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
