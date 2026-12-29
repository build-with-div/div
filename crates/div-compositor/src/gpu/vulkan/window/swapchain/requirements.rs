//! A graphics queue with surface support can still be unsuitable for Div.
//! Check format and usage before picking between adapters. Query again
//! when creating a chain because the monitor or the size may have changed.
use super::{format, gpu, vk, ColorType, NativeSurface, Result};

pub(super) struct Support {
    pub(super) caps: vk::SurfaceCapabilitiesKHR,
    pub(super) formats: (vk::Format, gpu::vk::Format, ColorType),
    pub(super) usage: vk::ImageUsageFlags,
    pub(super) alpha: vk::CompositeAlphaFlagsKHR,
}

pub(in crate::gpu::vulkan::window) fn check_surface(
    surface: &NativeSurface,
    adapter: vk::PhysicalDevice,
) -> Result<()> {
    query(surface, adapter).map(|_| ())
}

pub(super) fn query(surface: &NativeSurface, adapter: vk::PhysicalDevice) -> Result<Support> {
    // SAFETY: adapter belongs to the surface's live instance and has a
    // graphics queue with presentation support for this surface.
    let (caps, formats) = unsafe {
        (
            surface
                .api
                .get_physical_device_surface_capabilities(adapter, surface.handle)?,
            surface
                .api
                .get_physical_device_surface_formats(adapter, surface.handle)?,
        )
    };
    support(caps, &formats)
}

fn support(caps: vk::SurfaceCapabilitiesKHR, formats: &[vk::SurfaceFormatKHR]) -> Result<Support> {
    let formats = format(formats)?;
    let usage = vk::ImageUsageFlags::COLOR_ATTACHMENT
        | vk::ImageUsageFlags::TRANSFER_SRC
        | vk::ImageUsageFlags::TRANSFER_DST;
    if !caps.supported_usage_flags.contains(usage)
        || !caps
            .supported_transforms
            .contains(vk::SurfaceTransformFlagsKHR::IDENTITY)
    {
        return Err(vk::Result::ERROR_FORMAT_NOT_SUPPORTED);
    }
    let alpha = [
        vk::CompositeAlphaFlagsKHR::OPAQUE,
        vk::CompositeAlphaFlagsKHR::INHERIT,
        vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED,
        vk::CompositeAlphaFlagsKHR::POST_MULTIPLIED,
    ]
    .into_iter()
    .find(|a| caps.supported_composite_alpha.contains(*a))
    .ok_or(vk::Result::ERROR_FORMAT_NOT_SUPPORTED)?;
    Ok(Support {
        caps,
        formats,
        usage,
        alpha,
    })
}

#[test]
fn a_presenting_adapter_must_also_support_the_required_image() {
    let mut caps = vk::SurfaceCapabilitiesKHR::default();
    caps.supported_usage_flags = vk::ImageUsageFlags::COLOR_ATTACHMENT;
    caps.supported_transforms = vk::SurfaceTransformFlagsKHR::IDENTITY;
    caps.supported_composite_alpha = vk::CompositeAlphaFlagsKHR::OPAQUE;
    let formats = [vk::SurfaceFormatKHR::default()
        .format(vk::Format::B8G8R8A8_UNORM)
        .color_space(vk::ColorSpaceKHR::SRGB_NONLINEAR)];
    assert!(support(caps, &formats).is_err());
    caps.supported_usage_flags |=
        vk::ImageUsageFlags::TRANSFER_SRC | vk::ImageUsageFlags::TRANSFER_DST;
    assert!(support(caps, &[]).is_err());
    assert!(support(caps, &formats).is_ok());
}
