//! A window's way into and out of fullscreen. macOS animates it for about a
//! second and does nothing with what an app asks of the window meanwhile, so
//! the runtime keeps those changes until the window has arrived.

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2_app_kit::{
    NSWindow, NSWindowDidEnterFullScreenNotification, NSWindowDidExitFullScreenNotification,
    NSWindowWillEnterFullScreenNotification, NSWindowWillExitFullScreenNotification,
};
use objc2_foundation::{NSNotification, NSNotificationCenter};
use std::cell::Cell;
use std::ptr::NonNull;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// When macOS gives up on the way it tells only the window's delegate, which
/// is winit's. By then the window has long arrived or never will.
const AT_MOST: Duration = Duration::from_secs(5);

/// Watches one window until it is dropped.
pub(crate) struct Transition {
    /// When the window set off, while it is on its way.
    since: Rc<Cell<Option<Instant>>>,
    center: Retained<NSNotificationCenter>,
    observers: Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
}

impl Transition {
    /// Call `arrived` whenever `window` has got into or out of fullscreen.
    pub(crate) fn watch(window: &NSWindow, arrived: impl Fn() + 'static) -> Self {
        let since = Rc::new(Cell::new(None));
        let center = NSNotificationCenter::defaultCenter();
        let leaves = RcBlock::new({
            let since = since.clone();
            move |_: NonNull<NSNotification>| since.set(Some(Instant::now()))
        });
        let arrives = RcBlock::new({
            let since = since.clone();
            move |_: NonNull<NSNotification>| {
                since.set(None);
                arrived();
            }
        });
        // SAFETY: AppKit defines the names for the life of the process. It
        // posts the notifications on the main thread, where `arrived` is
        // from, and without a queue the blocks run where they are posted.
        let observers = unsafe {
            [
                (NSWindowWillEnterFullScreenNotification, &leaves),
                (NSWindowWillExitFullScreenNotification, &leaves),
                (NSWindowDidEnterFullScreenNotification, &arrives),
                (NSWindowDidExitFullScreenNotification, &arrives),
            ]
            .map(|(name, block)| {
                center.addObserverForName_object_queue_usingBlock(
                    Some(name),
                    Some(window),
                    None,
                    block,
                )
            })
            .into()
        };
        Self {
            since,
            center,
            observers,
        }
    }

    /// The app has just asked for the way, which macOS may begin later.
    pub(crate) fn begin(&self) {
        self.since.set(Some(Instant::now()));
    }

    pub(crate) fn is_under_way(&self) -> bool {
        self.since
            .get()
            .is_some_and(|since| since.elapsed() < AT_MOST)
    }
}

impl Drop for Transition {
    fn drop(&mut self) {
        for observer in &self.observers {
            // SAFETY: `observer` is what this center returned for a block.
            unsafe { self.center.removeObserver((**observer).as_ref()) };
        }
    }
}
