//! Check before doing I/O too. A writable socket must not renew an
//! already expired close timeout when the task is scheduled late.
use async_io::Timer;
use std::{future::Future, pin::Pin, task::Context};

pub(super) fn expired(limit: &mut Option<Timer>, cx: &mut Context<'_>) -> bool {
    limit
        .as_mut()
        .is_some_and(|timer| Pin::new(timer).poll(cx).is_ready())
}
