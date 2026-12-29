use super::*;
use std::{sync::mpsc, thread, time::Duration};

#[test]
fn one_callback_dialog_per_run_off_the_window_thread() {
    let document = crate::Document::new(100, 100).unwrap();
    document.set_panic_policy(crate::PanicPolicy::Report);
    let ui = thread::current().id();
    for _ in 0..2 {
        let (notify, messages) = mpsc::channel::<(thread::ThreadId, String)>();
        let (dismiss, wait) = mpsc::channel();
        let result: Result<(), _> = with_dialogs(
            || {
                document.report_error("ordinary document error");
                document.with_engine_mut(|_| {
                    crate::context::run_callback(&document, || "frame".into(), || panic!("first"));
                    Ok(())
                })?;
                let (worker, text) = messages.recv_timeout(Duration::from_secs(5)).unwrap();
                assert_ne!(worker, ui);
                assert!(text.contains("frame") && text.contains("first"), "{text}");
                // Work can continue while the dialog is still open.
                crate::context::run_callback(&document, || "timer".into(), || panic!("second"));
                dismiss.send(()).unwrap();
                assert_eq!(
                    messages.recv_timeout(Duration::from_secs(5)),
                    Err(mpsc::RecvTimeoutError::Disconnected)
                );
                assert!(DIALOGS.get());
                crate::context::run_callback(&document, || "scroll".into(), || panic!("third"));
                Err(crate::Error::Platform("loop ended".into()))
            },
            move |reason| {
                notify
                    .send((thread::current().id(), reason.to_owned()))
                    .unwrap();
                if thread::current().id() != ui {
                    wait.recv_timeout(Duration::from_secs(5)).unwrap();
                }
            },
        );
        assert!(matches!(result, Err(crate::Error::Platform(_))));
        assert!(!DIALOGS.get());
    }
}
