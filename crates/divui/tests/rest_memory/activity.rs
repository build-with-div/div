//! One real CSS hover transition in the startup probe.
use super::hover;
use div::Document;
use std::sync::atomic::{AtomicBool, Ordering};

static SUSPENDED: AtomicBool = AtomicBool::new(false);
static PREPARING: AtomicBool = AtomicBool::new(false);

#[cfg(feature = "startup-timing")]
pub(super) fn observe(label: &str) {
    if label == "preparing" {
        PREPARING.store(true, Ordering::Relaxed);
    }
    if label == "suspended" {
        SUSPENDED.store(true, Ordering::Relaxed);
    }
    super::mark(label);
}

pub(super) struct Activity {
    hover: bool,
    scroll: Option<div::Element>,
    minimize: bool,
    minimized: bool,
    restored: bool,
    animated: bool,
}
impl Activity {
    pub(super) fn new(doc: &Document) -> Self {
        let minimize = std::env::args().any(|a| a == "--minimize");
        if minimize {
            assert!(std::env::args().any(|a| a == "--window"));
            #[cfg(feature = "startup-timing")]
            div_platform::startup::minimize_during_preparation();
        }
        let hover = std::env::args().any(|a| a == "--hover");
        if hover {
            assert!(
                cfg!(feature = "startup-timing"),
                "hover needs the startup observer"
            );
            hover::install(doc);
        }
        let scroll=std::env::args().any(|a|a=="--scroll").then(||{
            let page=div::Element::create(doc,"div").unwrap();
            page.set_attribute("style","position:absolute;top:0;left:0;width:100%;height:100vh;overflow:auto;background:white").unwrap();
            doc.body().append_child(&page).unwrap();
            for i in 0..300 {
                let row=div::Element::create(doc,"div").unwrap();
                row.set_attribute("style","height:56px;border-bottom:1px solid gray").unwrap();
                row.set_text(&format!("Document {i} (click to open)")).unwrap();
                page.append_child(&row).unwrap();
            }
            page
        });
        Self {
            scroll,
            hover,
            minimize,
            minimized: false,
            restored: false,
            animated: false,
        }
    }
    pub(super) fn first(&self, doc: &Document) {
        if self.hover {
            hover::enter(doc);
        }
    }
    pub(super) fn needs_frame(&self, n: u64) -> bool {
        self.hover && n == 1
    }
    pub(super) fn scrolling(&self) -> bool {
        self.scroll.is_some()
    }
    pub(super) fn drawing(&self, n: u64) {
        if let Some(page) = &self.scroll {
            page.scroll_to(0., (n % 1000) as f64 * 12.).unwrap();
        }
        if self.minimize {
            assert!(!self.minimized, "drew while minimized");
        }
    }
    pub(super) fn sample(&mut self, doc: &Document) {
        if self.hover {
            self.animated |= doc.is_animating().unwrap();
        }
    }
    pub(super) fn status(&mut self, minimized: bool) {
        self.restored |= self.minimized && !minimized;
        self.minimized = minimized;
    }
    pub(super) fn check(&self, n: u64, vulkan: bool) {
        if self.minimize {
            assert!(
                SUSPENDED.load(Ordering::Relaxed) && self.restored && vulkan,
                "expected cancellation and Vulkan after restore"
            );
        }
        if self.hover {
            assert!(!vulkan);
            assert!(
                self.animated && n >= 3,
                "the hover transition must actually run"
            );
            assert!(
                !PREPARING.load(Ordering::Relaxed),
                "hover started driver setup"
            );
        }
    }
}
