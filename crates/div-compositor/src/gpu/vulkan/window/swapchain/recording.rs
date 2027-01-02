//! The driver builds pipelines lazily during the first flush. Use the
//! actual immutable picture on the worker while software continues to
//! present. The window might have changed by handoff, so only cached GPU
//! resources survive. No mutable surface crosses threads.
use crate::{
    gpu::{vulkan::Context, Target},
    SceneSnapshot,
};
use skia_safe::{gpu::SyncCpu, IRect};

pub(super) fn prime(context: &mut Context, scene: &SceneSnapshot) -> Result<(), String> {
    let target = Target::for_scene(scene)?;
    let mut surface = context.surface(target)?;
    scene.picture.replay_gpu_content(
        &mut surface,
        &[IRect::from_wh(target.size.0, target.size.1)],
    )?;
    context
        .skia
        .flush_and_submit_surface(&mut surface, SyncCpu::Yes);
    Ok(())
}
