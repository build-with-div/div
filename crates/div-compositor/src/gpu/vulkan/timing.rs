use super::*;

impl VulkanOffscreen {
    /// Start an independent comparison while keeping the driver and Skia
    /// caches warm. Separate fixtures have no shared damage history.
    pub fn render_fresh_rgba(&mut self, scene: &SceneSnapshot) -> Result<Vec<u8>, String> {
        self.0.content = None;
        self.render_rgba(scene)
    }

    /// Count physical document pixels covered by the actual replay clip.
    /// The final copy into the acquired frame remains full-size.
    pub fn render_damage_rgba(&mut self, scene: &SceneSnapshot) -> Result<(u64, Vec<u8>), String> {
        let area = self
            .0
            .draw(scene)?
            .map_or(0, |r| r.width() as u64 * r.height() as u64);
        Ok((area, self.read_rgba()?))
    }

    /// Measure completed offscreen work without paying for a readback.
    pub fn draw_and_wait(&mut self, scene: &SceneSnapshot) -> Result<(), String> {
        self.0.draw(scene)?;
        let ctx = &mut self.0.device.context;
        // SAFETY: this diagnostic owns its queue, and draw submitted the work.
        unsafe { ctx.device.raw.queue_wait_idle(ctx.queue) }
            .map_err(|e| format!("waiting for offscreen drawing: {e}"))?;
        ctx.skia.check_async_work_completion();
        Ok(())
    }
}

#[cfg(test)]
impl VulkanOffscreen {
    // Keep an independent measurement of Ganesh's native fill rule.
    pub(in crate::gpu) fn direct_control_sample(
        &mut self,
        scene: &SceneSnapshot,
    ) -> Result<Vec<u8>, String> {
        let surface = self.0.device.frame.as_mut().ok_or("missing frame")?;
        let full = skia_safe::IRect::from_wh(surface.width(), surface.height());
        scene.picture.replay_gpu_content(surface, &[full])?;
        scene.picture.replay_gpu_controls(surface)?;
        self.0.device.present()?;
        self.read_rgba()
    }
}
