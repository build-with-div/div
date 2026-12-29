//! Dropping preparation is the native part of suspending a software window.
//! Exercise the worker, including a result queued before suspension, without
//! mapping the test window or attaching to another desktop.
use super::*;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(30);

fn start(hwnd: &Hidden, picture: &SceneSnapshot) -> (VulkanPreparation, Receiver<()>) {
    let (send, receive) = mpsc::channel();
    let wake = Arc::new(move || {
        let _ = send.send(());
    });
    let preparation = VulkanPreparation::start(hwnd, GpuPreference::LowPower, wake)
        .unwrap()
        .with_recording(Some(picture.clone()));
    (preparation, receive)
}

#[test]
fn hidden_cancel_and_restart_on_the_same_window() {
    let hwnd = Hidden::new();
    let picture = scene(Sample::Text, 320., 200., 1.);
    let mut previous_jobs = Vec::new();
    for stage in 0..3 {
        let (mut pending, wake) = start(&hwnd, &picture);
        if stage >= 1 {
            // Advance past loading to surface ownership and device setup.
            wake.recv_timeout(TIMEOUT).unwrap();
            // SAFETY: this thread owns the same live HWND throughout.
            assert!(unsafe { pending.poll(hwnd.clone()) }.unwrap().is_none());
            assert_eq!(Arc::strong_count(&hwnd), 2);
        }
        if stage == 2 {
            // The result is ready, but the UI has not accepted it yet.
            wake.recv_timeout(TIMEOUT).unwrap();
        }
        drop(pending);
        assert_eq!(Arc::strong_count(&hwnd), 1);
        previous_jobs.push(wake);
    }

    // Resume without waiting for any canceled driver call to finish.
    let (mut pending, wake) = start(&hwnd, &picture);
    let mut window = loop {
        wake.recv_timeout(TIMEOUT).unwrap();
        // SAFETY: the owner outlives both pending setup and presentation.
        if let Some(window) = unsafe { pending.poll(hwnd.clone()) }.unwrap() {
            break window;
        }
    };
    assert_eq!(
        window.render(&picture, (320, 200)).unwrap(),
        WindowFrame::Presented
    );
    drop(window);
    drop(pending);
    assert_eq!(Arc::strong_count(&hwnd), 1);
    // A completion notification may already have been queued. The worker
    // must release its last wake handle even on cancellation.
    for job in previous_jobs.into_iter().chain([wake]) {
        let mut result = job.recv_timeout(TIMEOUT);
        if result.is_ok() {
            result = job.recv_timeout(TIMEOUT);
        }
        assert_eq!(result, Err(RecvTimeoutError::Disconnected));
    }
    // SAFETY: query the visibility flag only, while the HWND is live.
    assert_eq!(unsafe { IsWindowVisible(hwnd.hwnd) }, 0);
}
