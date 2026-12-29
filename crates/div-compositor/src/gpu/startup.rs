//! Window probe only. Buffer the first frame timestamps until present.
use std::cell::RefCell;
use std::time::Instant;

thread_local! {
    static CLOCK:RefCell<Option<(Instant,Vec<(&'static str,u128)>)>>=RefCell::new(Some((Instant::now(),Vec::with_capacity(10))));
}

pub(super) fn mark(stage: &'static str) {
    CLOCK.with_borrow_mut(|clock| {
        let Some((then, items)) = clock else { return };
        let now = Instant::now();
        if stage != "start" {
            items.push((stage, (now - *then).as_micros()));
        }
        *then = now;
        if stage == "present" {
            eprintln!("gpu phases us={items:?}");
            *clock = None;
        }
    })
}
