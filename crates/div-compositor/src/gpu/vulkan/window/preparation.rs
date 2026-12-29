//! No native handles or active Skia objects cross threads. Only the worker
//! creates drivers for a cold start. The UI retains exclusive ownership of
//! the presentation surface and makes the final adapter choice.
use super::*;
use skia_safe::{gpu, ConditionallySend, Sendable};
use std::sync::mpsc::{self, Receiver, TryRecvError};

type Wake = Arc<dyn Fn() + Send + Sync>;
type Job<T> = Receiver<Result<T, String>>;
type Prepared = Context<Option<Sendable<gpu::DirectContext>>>;

fn spawn<T: Send + 'static>(
    wake: Wake,
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<Job<T>, String> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("div-vulkan".into())
        .spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(task))
                .unwrap_or_else(|_| Err("Vulkan worker panicked".into()));
            // If the window closed, drop the unused device here.
            if tx.send(result).is_ok() {
                wake();
            }
        })
        .map_err(|e| format!("Vulkan worker: {e}"))?;
    Ok(rx)
}

fn poll<T>(job: &Job<T>) -> Option<Result<T, String>> {
    match job.try_recv() {
        Ok(result) => Some(result),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(Err("Vulkan worker stopped".into())),
    }
}

impl<S> Context<S> {
    fn map_skia<T>(self, convert: impl FnOnce(S) -> T) -> Context<T> {
        Context {
            skia: convert(self.skia),
            device: self.device,
            adapter: self.adapter,
            family: self.family,
            queue: self.queue,
            name: self.name,
            lost: self.lost,
        }
    }
}

fn prepare_device(
    instance: Arc<Instance>,
    adapter: vk::PhysicalDevice,
    family: u32,
    name: &str,
    live: std::sync::Weak<()>,
    #[cfg(windows)] recording: Option<SceneSnapshot>,
) -> Result<Prepared, String> {
    live.upgrade().ok_or("window suspended")?;
    let context = Context::create(instance, adapter, family, name, &[khr::swapchain::NAME])?;
    live.upgrade().ok_or("window suspended")?;
    #[cfg(windows)]
    let context = swapchain::prepare_presentation(context, recording.as_ref(), live)?;
    // rust-skia permits moving an exclusively owned context. If Ganesh
    // holds other references, release it on this thread before handoff.
    Ok(context.map_skia(|skia| skia.wrap_send().ok()))
}

impl Prepared {
    fn finish(mut self) -> Result<Context, String> {
        if let Some(skia) = self.skia.take() {
            return Ok(self.map_skia(|_| skia.into_inner()));
        }
        Context::attach(
            self.device,
            self.adapter,
            self.family,
            &self.name,
            &[khr::swapchain::NAME],
        )
    }
}

pub(super) fn share(context: Context) -> Shared {
    let device = Rc::new(RefCell::new(context));
    DEVICES.with_borrow_mut(|devices| devices.push(Rc::downgrade(&device)));
    device
}

type Candidate = (vk::PhysicalDevice, u32, String);
pub(super) struct Candidates {
    ranked: std::vec::IntoIter<Candidate>,
    pub(super) rejected: Vec<String>,
    several: bool,
}

impl Candidates {
    pub(super) fn new(
        ranked: Vec<((u8, u8), vk::PhysicalDevice, u32, String)>,
        rejected: Vec<String>,
        several: bool,
    ) -> Self {
        Self {
            ranked: ranked
                .into_iter()
                .map(|(_, a, f, n)| (a, f, n))
                .collect::<Vec<_>>()
                .into_iter(),
            rejected,
            several,
        }
    }

    pub(super) fn next(&mut self, surface: &NativeSurface) -> Option<Candidate> {
        for (adapter, family, name) in &mut self.ranked {
            if self.several {
                if let Err(error) = swapchain::check_surface(surface, adapter) {
                    self.rejected
                        .push(format!("{name}: incompatible surface ({error})"));
                    continue;
                }
            }
            return Some((adapter, family, name));
        }
        None
    }
}

enum Stage {
    Loader(Job<Arc<Instance>>),
    Device {
        surface: NativeSurface,
        choices: Candidates,
        job: Job<Prepared>,
    },
    Done,
}

/// Pending window setup. Poll only on the window thread after a wake.
/// Dropping cancels handoff without waiting for a driver call.
pub struct VulkanPreparation {
    selection: Selection,
    stage: Stage,
    live: Arc<()>,
    #[cfg(windows)]
    recording: Option<SceneSnapshot>,
    wake: Wake,
}

impl VulkanPreparation {
    /// Start loading the driver without giving the worker a window handle.
    pub fn start(
        window: &impl HasWindowHandle,
        preference: GpuPreference,
        wake: Wake,
    ) -> Result<Self, String> {
        let extension = match window.window_handle().map_err(|e| e.to_string())?.as_raw() {
            RawWindowHandle::Win32(_) => khr::win32_surface::NAME,
            RawWindowHandle::Xlib(_) => khr::xlib_surface::NAME,
            RawWindowHandle::Xcb(_) => khr::xcb_surface::NAME,
            _ => return Err("unsupported Vulkan window".into()),
        };
        let shared = shared_instance(extension);
        let live = Arc::new(());
        let pending = Arc::downgrade(&live);
        let job = spawn(wake.clone(), move || {
            pending.upgrade().ok_or("window suspended")?;
            if let Some(instance) = shared {
                return Ok(instance);
            }
            let instance = Instance::new(&[khr::surface::NAME, extension])?;
            pending.upgrade().ok_or("window suspended")?;
            // Some loaders defer driver startup to first enumeration.
            // SAFETY: this worker exclusively owns the instance.
            unsafe { instance.raw.enumerate_physical_devices() }
                .map_err(|e| format!("Vulkan enumeration: {e}"))?;
            Ok(Arc::new(instance))
        })?;
        Ok(Self {
            selection: Selection::Hardware(preference),
            stage: Stage::Loader(job),
            #[cfg(windows)]
            recording: None,
            live,
            wake,
        })
    }

    /// Prime the worker with the recording behind a presented software frame.
    #[cfg(windows)]
    pub fn with_recording(mut self, recording: Option<SceneSnapshot>) -> Self {
        self.recording = recording;
        self
    }

    /// Advance one stage without waiting. A completed window has no
    /// swapchain until its first draw.
    ///
    /// # Safety
    /// Pass the same live window on its owning thread each time. Its native
    /// handles must stay valid until the preparation and renderer drop.
    pub unsafe fn poll<W: HasDisplayHandle + HasWindowHandle + 'static>(
        &mut self,
        owner: Arc<W>,
    ) -> Result<Option<VulkanWindow>, String> {
        let (surface, mut choices) = match &self.stage {
            Stage::Loader(job) => {
                let Some(result) = poll(job) else {
                    return Ok(None);
                };
                let instance = result?;
                let surface = NativeSurface::with_instance(owner, |ext| {
                    if instance.extensions.contains(&ext) {
                        Ok(instance)
                    } else {
                        Err("window type changed".into())
                    }
                })?;
                let choices = surface.candidates(&self.selection)?;
                (surface, choices)
            }
            Stage::Device { job, .. } => {
                let Some(result) = poll(job) else {
                    return Ok(None);
                };
                let Stage::Device {
                    surface,
                    mut choices,
                    ..
                } = std::mem::replace(&mut self.stage, Stage::Done)
                else {
                    unreachable!()
                };
                match result.and_then(Prepared::finish) {
                    Ok(context) => {
                        let device = surface
                            .shared(context.adapter, context.family)
                            .unwrap_or_else(|| share(context));
                        return Ok(Some(self.ready(surface, device)));
                    }
                    Err(e) => choices.rejected.push(e),
                }
                (surface, choices)
            }
            Stage::Done => return Err("Vulkan setup already completed".into()),
        };
        let Some((adapter, family, name)) = choices.next(&surface) else {
            return Err(adapters::no_adapter(&choices.rejected));
        };
        if let Some(device) = surface.shared(adapter, family) {
            return Ok(Some(self.ready(surface, device)));
        }
        let instance = surface.instance.clone();
        let live = Arc::downgrade(&self.live);
        #[cfg(windows)]
        let recording = self.recording.take();
        let job = spawn(self.wake.clone(), move || {
            prepare_device(
                instance,
                adapter,
                family,
                &name,
                live,
                #[cfg(windows)]
                recording,
            )
        })?;
        self.stage = Stage::Device {
            surface,
            choices,
            job,
        };
        Ok(None)
    }

    fn ready(&mut self, surface: NativeSurface, context: Shared) -> VulkanWindow {
        self.stage = Stage::Done;
        let selection = std::mem::replace(
            &mut self.selection,
            Selection::Hardware(GpuPreference::LowPower),
        );
        VulkanWindow::from_context(surface, selection, context)
    }
}
