//! Signals, memos, effects and scopes belong to the scope that created them
//! and are freed with it (RFC 0003, "Reactive ownership and re-entrancy").

use std::cell::Cell;
use std::rc::Rc;

use div::prelude::*;

#[test]
fn a_stale_scope_handle_does_not_dispose_a_later_scope() {
    let first = create_scope(|| ());
    dispose_scope(first);
    let cleaned = Rc::new(Cell::new(false));
    let flag = cleaned.clone();
    let second = create_scope(|| on_cleanup(move || flag.set(true)));
    dispose_scope(first);
    assert!(!cleaned.get());
    dispose_scope(second);
    assert!(cleaned.get());
}
