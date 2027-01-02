//! A worker loads the driver and builds the first pipelines while the window
//! keeps its software frames. It never gets the window or its layer.

use super::window::{share, shared, Shared};
use super::{is_virtual, Context, Handle, MetalWindow};
use crate::SceneSnapshot;
use raw_window_handle::HasWindowHandle;
use skia_safe::{gpu, ConditionallySend, Sendable};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Weak};

type Prepared = Context<Option<Sendable<gpu::DirectContext>>>;

enum Stage {
    Ready(Shared),
    Device(Receiver<Result<Prepared, String>>),
    Done,
}

/// Pending window setup. Poll only on the window's thread after a wake.
/// Dropping it cancels the handoff without waiting for the driver.
pub struct MetalPreparation {
    stage: Stage,
    _live: Arc<()>,
}

fn prepare(live: &Weak<()>, recording: Option<SceneSnapshot>) -> Result<Prepared, String> {
    live.upgrade().ok_or("window suspended")?;
    let mut context = Context::new()?;
    if is_virtual(&context.name) {
        return Err(format!("{} is a virtual graphics card", context.name));
    }
    live.upgrade().ok_or("window suspended")?;
    if let Some(scene) = recording {
        // Only the cached pipelines matter. The window's own frame reports
        // what cannot be drawn.
        let _ = context.prime(&scene);
    }
    if context.lost() || context.skia.oomed() {
        return Err(format!("Metal initialization failed on {}", context.name));
    }
    let Context {
        skia,
        queue,
        device,
        name,
    } = context;
    // An exclusively owned context can move to another thread. If Ganesh
    // holds other references, it is released here and made again there.
    Ok(Context {
        skia: skia.wrap_send().ok(),
        queue,
        device,
        name,
    })
}

impl Prepared {
    fn finish(self) -> Result<Context, String> {
        let Self {
            skia,
            queue,
            device,
            name,
        } = self;
        match skia {
            Some(skia) => Ok(Context {
                skia: skia.into_inner(),
                queue,
                device,
                name,
            }),
            None => Context::attach(Handle(device.0), Handle(queue.0), name),
        }
    }
}

impl MetalPreparation {
    /// Start loading the driver. `recording` is the picture behind a software
    /// frame that was shown, and `wake` runs once there is something to poll.
    pub fn start(
        recording: Option<SceneSnapshot>,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Self, String> {
        let live = Arc::new(());
        if let Some(context) = shared() {
            wake();
            return Ok(Self {
                stage: Stage::Ready(context),
                _live: live,
            });
        }
        let pending = Arc::downgrade(&live);
        let (sender, job) = mpsc::channel();
        std::thread::Builder::new()
            .name("div-metal".into())
            .spawn(move || {
                let task = std::panic::AssertUnwindSafe(|| {
                    objc2::rc::autoreleasepool(|_| prepare(&pending, recording))
                });
                let result = std::panic::catch_unwind(task)
                    .unwrap_or_else(|_| Err("Metal worker panicked".into()));
                // If the window closed, drop the unused device here.
                if sender.send(result).is_ok() {
                    wake();
                }
            })
            .map_err(|error| format!("Metal worker: {error}"))?;
        Ok(Self {
            stage: Stage::Device(job),
            _live: live,
        })
    }

    /// The window's renderer, once the worker is done with the driver.
    ///
    /// # Safety
    /// Pass a live window on the main thread. Its view must stay valid until
    /// the renderer drops.
    pub unsafe fn poll<W: HasWindowHandle + 'static>(
        &mut self,
        window: Arc<W>,
    ) -> Result<Option<MetalWindow>, String> {
        let context = match std::mem::replace(&mut self.stage, Stage::Done) {
            Stage::Ready(context) => context,
            Stage::Device(job) => match job.try_recv() {
                Ok(result) => {
                    let context = result?.finish()?;
                    // Another window may have got its own in the meantime.
                    shared().unwrap_or_else(|| share(context))
                }
                Err(TryRecvError::Empty) => {
                    self.stage = Stage::Device(job);
                    return Ok(None);
                }
                Err(TryRecvError::Disconnected) => return Err("Metal worker stopped".into()),
            },
            Stage::Done => return Err("Metal setup already completed".into()),
        };
        // SAFETY: the caller passes a live window on the main thread.
        unsafe { MetalWindow::with_context(window, context) }.map(Some)
    }
}
