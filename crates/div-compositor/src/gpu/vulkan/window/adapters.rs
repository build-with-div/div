//! Preference applies only after the adapter passes the hardware, version,
//! presentation and swapchain checks.
use super::{vk, GpuPreference, NativeSurface, Selection, VulkanWindow, WindowDevice};

pub(super) fn no_adapter(rejected: &[String]) -> String {
    if rejected.is_empty() {
        return "Vulkan reported no physical devices".into();
    }
    format!("no Vulkan presentation device ({})", rejected.join(", "))
}

impl NativeSurface {
    // A failed query on one adapter should not prevent trying another.
    pub(super) fn presentation_queue(&self, adapter: vk::PhysicalDevice) -> Result<u32, String> {
        // SAFETY: query only queue indices reported by this adapter and
        // test against this window, even when a shared device exists.
        let queues = unsafe {
            self.instance
                .raw
                .get_physical_device_queue_family_properties(adapter)
        };
        for (index, queue) in queues.iter().enumerate() {
            if queue.queue_count == 0 || !queue.queue_flags.contains(vk::QueueFlags::GRAPHICS) {
                continue;
            }
            // SAFETY: adapter, queue family and surface belong to this instance.
            let supported = unsafe {
                self.api
                    .get_physical_device_surface_support(adapter, index as u32, self.handle)
            }
            .map_err(|e| format!("Vulkan presentation support: {e}"))?;
            if supported {
                return Ok(index as u32);
            }
        }
        Err("no graphics queue for this surface".into())
    }

    #[cfg(windows)]
    pub(super) fn display_adapter(&self) -> Option<[u8; 8]> {
        self.display.as_ref()?.adapter()
    }

    #[cfg(not(windows))]
    pub(super) fn display_adapter(&self) -> Option<[u8; 8]> {
        None
    }

    pub(super) fn drives(&self, adapter: vk::PhysicalDevice, display: Option<[u8; 8]>) -> bool {
        let Some(display) = display else { return false };
        let mut id = vk::PhysicalDeviceIDProperties::default();
        let mut properties = vk::PhysicalDeviceProperties2::default().push_next(&mut id);
        // SAFETY: the candidate supports Vulkan 1.1 and belongs to this
        // live instance. The chained ID record lives through the query.
        unsafe {
            self.instance
                .raw
                .get_physical_device_properties2(adapter, &mut properties)
        };
        id.device_luid_valid == vk::TRUE && id.device_luid == display
    }
}

impl Selection {
    pub(super) fn priority(&self, rank: u8, drives: bool) -> (u8, u8) {
        let remote = u8::from(!drives);
        match self {
            Self::Hardware(GpuPreference::LowPower) => (remote, rank),
            _ => (rank, remote),
        }
    }
}

impl VulkanWindow {
    /// Called when a window moves. Only crossing displays requires a
    /// redraw. Defer any driver work to the next nonzero frame.
    #[cfg(windows)]
    pub fn monitor_changed(&mut self) -> bool {
        let device = &mut self.0.device;
        if device.surface.display.as_mut().is_some_and(|d| d.changed()) {
            device.reselect = true;
            device.rebuild = true;
            return true;
        }
        false
    }
}

impl WindowDevice {
    /// The old chain and document have already dropped. The old context
    /// stays available for reuse if the same queue can still present.
    pub(super) fn refresh_adapter(&mut self) -> Result<(), String> {
        if self.reselect {
            let next = self.surface.context(&self.selection)?;
            self.name = next.borrow().name.clone();
            self.context = next;
            self.reselect = false;
        }
        Ok(())
    }
}

#[test]
fn absence_of_adapters_is_distinct_from_rejection() {
    assert!(no_adapter(&[]).contains("no physical devices"));
    let reasons = [
        "A: presentation failed".into(),
        "B: incompatible surface".into(),
    ];
    let message = no_adapter(&reasons);
    assert!(reasons.iter().all(|reason| message.contains(reason)));
}

#[test]
fn display_owner_breaks_ties_and_performance_can_override_it() {
    use vk::PhysicalDeviceType as Kind;
    for preference in [GpuPreference::LowPower, GpuPreference::HighPerformance] {
        let choice = Selection::Hardware(preference);
        let integrated = choice.rank(Kind::INTEGRATED_GPU, "iGPU").unwrap();
        let discrete = choice.rank(Kind::DISCRETE_GPU, "dGPU").unwrap();
        let local = |rank| choice.priority(rank, true);
        let other = |rank| choice.priority(rank, false);
        assert!(local(integrated) < other(integrated));
        assert!(local(discrete) < other(discrete));
        assert!(local(discrete) < other(integrated));
        let low = preference == GpuPreference::LowPower;
        assert_eq!(local(integrated) < other(discrete), low);
        assert_eq!(other(integrated) < other(discrete), low);
    }
}
