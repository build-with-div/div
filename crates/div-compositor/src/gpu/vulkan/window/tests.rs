use super::*;

#[cfg(all(feature = "vulkan-comparison", target_os = "linux", target_env = "gnu"))]
mod memory;

#[cfg(all(windows, feature = "vulkan-win32-test"))]
pub(super) mod private_desktop;

#[test]
fn prefer_integrated_unless_performance_requested_and_reject_software() {
    use vk::PhysicalDeviceType as Kind;
    let low = Selection::Hardware(GpuPreference::LowPower);
    let fast = Selection::Hardware(GpuPreference::HighPerformance);
    let integrated = |choice: &Selection| choice.rank(Kind::INTEGRATED_GPU, "integrated").unwrap();
    let discrete = |choice: &Selection| choice.rank(Kind::DISCRETE_GPU, "discrete").unwrap();
    assert!(integrated(&low) < discrete(&low));
    assert!(integrated(&fast) > discrete(&fast));
    for choice in [low, fast] {
        assert!(choice.rank(Kind::CPU, "CPU").is_none());
        assert!(choice.rank(Kind::VIRTUAL_GPU, "virtual").is_none());
        for name in [
            "llvmpipe (LLVM)",
            "lavapipe",
            "Microsoft Basic Render Driver",
            "SwiftShader",
            "VMware",
            "Microsoft WARP",
            "Microsoft Basic Display Adapter",
            "Virtio-GPU",
        ] {
            assert!(choice.rank(Kind::INTEGRATED_GPU, name).is_none());
        }
    }
}

#[cfg(all(feature = "vulkan-comparison", any(target_os = "linux", windows)))]
#[test]
fn headless_swapchains_share_and_resize() {
    use crate::gpu::tests::{scene, Sample};
    use ash::ext::headless_surface;
    use div_style::Color;

    fn open() -> VulkanWindow {
        let instance = instance(headless_surface::NAME).expect("VK_EXT_headless_surface");
        let api = headless_surface::Instance::new(&instance.entry, &instance.raw);
        // SAFETY: this extension creates only a headless presentation sink.
        let handle = unsafe {
            api.create_headless_surface(&vk::HeadlessSurfaceCreateInfoEXT::default(), None)
        }
        .unwrap();
        let surface = NativeSurface {
            #[cfg(windows)]
            display: None,
            handle,
            api: khr::surface::Instance::new(&instance.entry, &instance.raw),
            instance,
            _owner: Box::new(()),
        };
        let filter = std::env::var("DIV_TEST_VULKAN_DEVICE").unwrap_or_default();
        VulkanWindow::open(surface, Selection::Diagnostic(filter)).unwrap()
    }
    #[cfg(windows)]
    {
        let probe = Instance::new(&[]).unwrap();
        // SAFETY: the loader stays live throughout this global query.
        let supported =
            unsafe { probe.entry.enumerate_instance_extension_properties(None) }.unwrap();
        if !supported.iter().any(|extension| {
            extension.extension_name_as_c_str().ok() == Some(headless_surface::NAME)
        }) {
            eprintln!(
                "Windows headless presentation not run: driver has no VK_EXT_headless_surface"
            );
            return;
        }
    }
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    memory::measure_release(open);
    let mut a = open();
    let mut b = open();
    eprintln!("Vulkan headless swapchains on {}", a.device_name());
    let shared = Rc::downgrade(&a.0.device.context);
    assert!(Rc::ptr_eq(&a.0.device.context, &b.0.device.context));
    let red = scene(Sample::Box(Color::RED), 320.0, 200.0, 1.0);
    let blue = scene(Sample::Box(Color::BLUE), 320.0, 200.0, 1.0);
    let resized = scene(Sample::Controls, 600.0, 151.0, 1.5);
    assert_eq!(a.render(&red, (0, 0)).unwrap(), WindowFrame::Suspended);
    assert_eq!(a.render(&red, (321, 200)).unwrap(), WindowFrame::Retry);
    assert!(a.0.device.chain.is_none());
    for i in 0..12 {
        let sample = if i % 2 == 0 { &red } else { &blue };
        assert_eq!(
            a.render(sample, (320, 200)).unwrap(),
            WindowFrame::Presented
        );
        assert_eq!(
            b.render(&resized, (900, 227)).unwrap(),
            WindowFrame::Presented
        );
    }
    assert_eq!(
        a.render(&resized, (900, 227)).unwrap(),
        WindowFrame::Presented
    );
    // Simulate moving to another display at the same scale and extent.
    // This must redo selection, but can still reuse the original device.
    a.0.device.reselect = true;
    a.0.device.rebuild = true;
    assert_eq!(
        a.render(&resized, (900, 227)).unwrap(),
        WindowFrame::Presented
    );
    assert!(!a.0.device.reselect);
    assert!(Rc::ptr_eq(&a.0.device.context, &b.0.device.context));

    // Check channel order and top-left orientation on our own headless
    // image only. Leave a pending clear and simulate an interrupted paint.
    let device = &mut a.0.device;
    device.resize(Target::for_scene(&red).unwrap()).unwrap();
    let frame = device.begin_frame().unwrap();
    red.picture
        .replay_gpu_content(frame, &[skia_safe::IRect::from_wh(320, 200)])
        .unwrap();
    let info = skia_safe::ImageInfo::new(
        (1, 1),
        skia_safe::ColorType::RGBA8888,
        skia_safe::AlphaType::Premul,
        skia_safe::ColorSpace::new_srgb(),
    );
    let mut pixel = [0; 4];
    assert!(frame.read_pixels(&info, &mut pixel, 4, (10, 10)));
    assert_eq!(pixel, [255, 0, 0, 255]);
    assert!(frame.read_pixels(&info, &mut pixel, 4, (10, 190)));
    assert_eq!(pixel, [255; 4]);
    let overlay = crate::WindowOverlay::new((10, 10), (1, 1), &[0, 0, 255, 255]).unwrap();
    overlay.draw(frame);
    assert!(frame.read_pixels(&info, &mut pixel, 4, (10, 10)));
    assert_eq!(pixel, [0, 0, 255, 255]);
    frame.canvas().clear(skia_safe::Color::BLUE);
    drop(a);
    assert_eq!(b.render(&blue, (320, 200)).unwrap(), WindowFrame::Presented);

    let mut c = open();
    let device = &mut b.0.device;
    failure(
        &device.context,
        &mut device.retry,
        "present",
        vk::Result::ERROR_OUT_OF_DATE_KHR,
    );
    assert!(device.retry && !device.lost());
    failure(
        &device.context,
        &mut device.retry,
        "present",
        vk::Result::ERROR_DEVICE_LOST,
    );
    assert!(!device.retry && device.lost());
    for window in [&mut b, &mut c] {
        assert!(window
            .render(&red, (320, 200))
            .unwrap_err()
            .contains("device lost"));
    }
    let mut replacement = open();
    assert!(!Rc::ptr_eq(
        &replacement.0.device.context,
        &b.0.device.context
    ));
    assert_eq!(
        replacement.render(&red, (320, 200)).unwrap(),
        WindowFrame::Presented
    );
    drop(b);
    drop(c);
    assert!(shared.upgrade().is_none());
}
