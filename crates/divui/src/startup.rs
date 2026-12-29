//! Failure reporting for a windowed program.

/// Run the app, including any fallible work before the first window.
///
/// On Windows, a program without a console or redirected standard error
/// shows the error or panic in a message box. The result or panic still
/// reaches the caller. Headless PNG renders never show a dialog.
///
/// App construction and the window loop already do this. Wrap earlier
/// setup too if it can fail, for example while opening a file.
pub fn run_main<T>(start: impl FnOnce() -> Result<T, crate::Error>) -> Result<T, crate::Error> {
    #[cfg(all(windows, feature = "windows", not(test)))]
    if !DIALOGS.get()
        && needs_dialog(
            std::env::var_os(crate::app::RENDER_PNG_ENV).is_some(),
            div_platform::windows_diagnostics::connect_stderr(),
        )
    {
        return with_dialogs(start, show);
    }
    start()
}

#[cfg(any(test, all(windows, feature = "windows")))]
fn needs_dialog(headless: bool, has_stderr: bool) -> bool {
    !headless && !has_stderr
}

#[cfg(any(test, all(windows, feature = "windows")))]
fn dialog_text(reason: &str) -> String {
    let reason = reason.replace('\0', "�");
    format!("{reason}\n\nSend this message to the app’s developer.")
}

#[cfg(any(test, all(windows, feature = "windows")))]
thread_local! {
    // Only the outermost call reports a failure, even when startup calls
    // build and then run, or the app opens several windows.
    static DIALOGS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(any(test, all(windows, feature = "windows")))]
fn with_dialogs<T>(
    start: impl FnOnce() -> Result<T, crate::Error>,
    notify: impl FnOnce(&str),
) -> Result<T, crate::Error> {
    DIALOGS.set(true);
    let result = crate::panics::catch(start);
    DIALOGS.set(false);
    match result {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => {
            notify(&error.to_string());
            Err(error)
        }
        Err(payload) => {
            notify(&crate::panics::message_of(&*payload));
            std::panic::resume_unwind(payload)
        }
    }
}

#[cfg(all(windows, feature = "windows", not(test)))]
fn show(reason: &str) {
    if let Err(error) = div_platform::windows_diagnostics::show_error(&dialog_text(reason)) {
        crate::reported_error::write_stderr(&format_args!("{reason} (dialog failed: {error})"));
    }
}

pub(crate) fn report(error: &crate::ReportedError) {
    #[cfg(all(windows, feature = "windows", not(test)))]
    if error.context.is_some() && DIALOGS.get() {
        show(&error.to_string());
        return;
    }
    crate::reported_error::write_stderr(error);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reporting_preserves_the_error_or_panic_and_restores_the_scope() {
        let mut messages = Vec::new();
        let result: Result<(), _> = with_dialogs(
            || run_main(|| Err(crate::Error::Platform("no window".into()))),
            |text| messages.push(text.to_owned()),
        );
        assert!(matches!(result, Err(crate::Error::Platform(_))));
        assert!(!DIALOGS.get());
        let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            with_dialogs::<()>(|| panic!("bad view"), |text| messages.push(text.to_owned()))
        }))
        .unwrap_err();
        assert_eq!(panic.downcast_ref::<&str>(), Some(&"bad view"));
        assert!(!DIALOGS.get());
        assert_eq!(messages, ["no window", "bad view"]);
    }

    #[test]
    fn only_a_windowed_app_without_standard_error_needs_a_dialog() {
        assert!(!needs_dialog(false, true));
        assert!(!needs_dialog(true, true));
        assert!(!needs_dialog(true, false));
        assert!(needs_dialog(false, false));
    }

    #[test]
    fn errors_and_panics_keep_the_reason_and_give_one_next_step() {
        let error = crate::Error::Platform("Cannot open notes.txt".into());
        let panic = crate::panics::catch(|| panic!("bad data\0at café")).unwrap_err();
        let panic = crate::panics::describe(panic, "the app");
        for (failure, reason) in [
            (error.to_string(), "Cannot open notes.txt"),
            (panic.to_string(), "bad data�at café"),
        ] {
            let text = dialog_text(&failure);
            assert!(text.contains(reason), "{text}");
            assert!(text.ends_with("\n\nSend this message to the app’s developer."));
        }
    }
}
