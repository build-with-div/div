//! The outermost run owns one notification, shared by all its windows.

use std::cell::Cell;

type Notify = Box<dyn FnOnce(&str) + Send>;

thread_local! {
    // Stay active after the notification is spent, so a nested run_main
    // cannot install a second one.
    pub(super) static DIALOGS: Cell<bool> = const { Cell::new(false) };
    static NOTIFY: Cell<Option<Notify>> = const { Cell::new(None) };
}

pub(super) fn with_dialogs<T>(
    start: impl FnOnce() -> Result<T, crate::Error>,
    notify: impl FnOnce(&str) + Send + 'static,
) -> Result<T, crate::Error> {
    DIALOGS.set(true);
    NOTIFY.set(Some(Box::new(notify)));
    let result = crate::panics::catch(start);
    let remaining = NOTIFY.take();
    DIALOGS.set(false);

    // The loop has returned or startup failed. Keep the process alive
    // for the message if no callback has already used it.
    let finish = |reason: &str| match remaining {
        Some(notify) => notify(reason),
        None => crate::reported_error::write_stderr(&reason),
    };
    match result {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => {
            finish(&error.to_string());
            Err(error)
        }
        Err(payload) => {
            finish(&crate::panics::message_of(&*payload));
            std::panic::resume_unwind(payload)
        }
    }
}

pub(super) fn report_callback(error: &crate::ReportedError) -> bool {
    let Some(notify) = NOTIFY.take() else {
        return false;
    };
    // MessageBoxW pumps messages on its calling thread. A callback may
    // still hold a document borrow. Give the ownerless box its own thread
    // and let the app process input and close without waiting for it.
    let reason = error.to_string();
    if let Err(failure) = std::thread::Builder::new().spawn(move || notify(&reason)) {
        crate::reported_error::write_stderr(&format_args!("{error} (dialog thread: {failure})"));
    }
    true
}
